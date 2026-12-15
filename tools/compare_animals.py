#!/usr/bin/env python3
"""Screenshot-compare arbiter (Wave 6 spec §11.3a, I8): coarse
silhouette-aspect + texture-palette checks of pose-shot PNGs
(tools/pose_shot.py output) against frozen memory values. Never a
pixel-diff vs Mojang (spec D-c: no Mojang binaries, F1).

Method (frozen thresholds, spec §11.3):
- Mask: centre ROI (x 20%..80%, y 15%..85% of the frame); scene
  backgrounds are the median RGB of the ROI top-3 rows (sky) and
  bottom-3 rows (ground) — Wave-7 §8 I5 scene-aware replacement
  for the W6 corner-median, which pooled sky/grass/HUD corners
  (W6-T2: mask covered 94–100% of the ROI, 15/15 FAIL artefact).
  A pixel is foreground when its RGB distance from BOTH scene
  backgrounds exceeds 24. Aspect = mask bbox width/height.
- Aspect tripwire: measured aspect within +/-15% of the frozen
  memory table (front = yaw0 shot, side = yaw90 shot):
  pig .71/1.14, sheep .48/.95, cow .50/.69, mooshroom .50/.69,
  chicken .43/.50, rabbit .55/.9, horse-family .45/1.5,
  wolf .5/1.1, ocelot .45/1.0, squid .9/.8, bat .8/.7.
  RECALL-LOW: a tripwire, not ground truth (spec R-7).
- Palette: the species' top-5 opaque colours from its runtime
  texture (driver-read from the assets tree), each scaled by the
  renderer face shading {1.0, 0.8, 0.6, 0.51} (+Y/-Y/+/-Z/+/-X);
  a mask pixel matches when some scaled colour is within +/-12
  per channel. PASS needs >= 0.50 of mask pixels matching.
- Per-kind verdict: PASS (every evaluated check passes and both
  aspects + palette were evaluated), FAIL (any evaluated check
  fails), LIMIT (some checks could not be evaluated — missing
  shot/texture, empty silhouette — and none failed).

Output: markdown report (default docs/waves/wave-06-pose-report.md,
spec §11.3) plus the same table on stdout. The §11.3b Rust-extent
tests (I5/I6 Batch C2) are the fine arbiter; this tool
corroborates binding/palette from screenshots.

PNG reading prefers Pillow when importable and falls back to a
stdlib zlib decoder (8-bit RGB/RGBA/gray, non-interlaced). The
self-test writes synthetic PNGs with a stdlib writer and reads
them back through the stdlib decoder explicitly.

Exit codes: 0 = report written, no FAIL verdicts; 1 = at least
one FAIL verdict; 2 = ERROR (shots dir missing); 3 = usage error.
`--self-test` exits 0 on pass, 1 on failure.
"""

import argparse
import os
import struct
import sys
import tempfile
import zlib
from collections import Counter
from pathlib import Path

# Kind tokens: identical spelling to tools/pose_shot.py KINDS.
KIND_ORDER = [
    "bat", "pig", "sheep", "cow", "chicken", "squid", "wolf",
    "mooshroom", "ocelot", "horse", "donkey", "mule",
    "skeleton_horse", "zombie_horse", "rabbit",
]

# Spec §11.3 frozen memory table: (front yaw0, side yaw90) aspect
# w/h, RECALL-LOW tripwire. Horse-family kinds share one row.
ASPECT_TABLE = {
    "pig": (0.71, 1.14),
    "sheep": (0.48, 0.95),
    "cow": (0.50, 0.69),
    "mooshroom": (0.50, 0.69),
    "chicken": (0.43, 0.50),
    "rabbit": (0.55, 0.90),
    "horse": (0.45, 1.5),
    "donkey": (0.45, 1.5),
    "mule": (0.45, 1.5),
    "skeleton_horse": (0.45, 1.5),
    "zombie_horse": (0.45, 1.5),
    "wolf": (0.5, 1.1),
    "ocelot": (0.45, 1.0),
    "squid": (0.9, 0.8),
    "bat": (0.8, 0.7),
}
ASPECT_TOL = 0.15

# Runtime texture per kind (relative to <assets>/minecraft/textures/,
# without .png); driver-read for the palette check.
TEXTURES = {
    "pig": "entity/pig/pig",
    "sheep": "entity/sheep/sheep",
    "cow": "entity/cow/cow",
    "mooshroom": "entity/cow/mooshroom",
    "chicken": "entity/chicken",
    "rabbit": "entity/rabbit/brown",
    # F1 (Wave-7 §8 I5): runtime pose specimen is variant 0
    # (play.rs spawn_with_variant(..., 0, 0) -> horse_coat_model
    # (state.variant)); coat 0 = horse_black
    # (model_horse_wolf_ocelot.rs HORSE_COAT_TEXTURES[0]), not brown.
    "horse": "entity/horse/horse_black",
    "donkey": "entity/horse/donkey",
    "mule": "entity/horse/mule",
    "skeleton_horse": "entity/horse/horse_skeleton",
    "zombie_horse": "entity/horse/horse_zombie",
    "wolf": "entity/wolf/wolf",
    "ocelot": "entity/cat/ocelot",
    "squid": "entity/squid",
    "bat": "entity/bat",
}

MASK_DIST = 24            # RGB euclidean distance from both scene bgs
ROI_X = (0.20, 0.80)      # centre-ROI fractions
ROI_Y = (0.15, 0.85)
MIN_MASK_PX = 20          # below this the silhouette is LIMIT, not measured
PALETTE_TOPN = 5
PALETTE_FACTORS = (1.0, 0.8, 0.6, 0.51)   # +Y, +/-Z, +/-X, -Y shading
PALETTE_TOL = 12          # per-channel tolerance
PALETTE_PASS_FRAC = 0.50


# ---------------------------------------------------------------- PNG I/O

def read_png_stdlib(path):
    """Minimal stdlib PNG decoder: 8-bit, non-interlaced, colour
    types 0 (gray), 2 (RGB), 6 (RGBA). Returns (w, h, rows) with
    rows[y] a bytes object of RGBA quads."""
    data = Path(path).read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"not a PNG: {path}")
    pos = 8
    idat = bytearray()
    meta = {}
    plte = None
    while pos + 8 <= len(data):
        length, ctype = struct.unpack(">I4s", data[pos:pos + 8])
        chunk = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if ctype == b"IHDR":
            (meta["w"], meta["h"], meta["depth"], meta["color"],
             meta["comp"], meta["filt"], meta["interlace"]) = \
                struct.unpack(">IIBBBBB", chunk)
        elif ctype == b"PLTE":
            plte = chunk
        elif ctype == b"IDAT":
            idat += chunk
        elif ctype == b"IEND":
            break
    if meta.get("depth") != 8:
        raise ValueError(f"unsupported PNG bit depth {meta.get('depth')}: {path}")
    if meta.get("interlace") != 0:
        raise ValueError(f"interlaced PNG unsupported: {path}")
    color = meta["color"]
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}.get(color)
    if channels is None:
        raise ValueError(f"unsupported PNG colour type {color}: {path}")
    w, h = meta["w"], meta["h"]
    stride = w * channels
    raw = zlib.decompress(bytes(idat))
    expected = h * (stride + 1)
    if len(raw) < expected:
        raise ValueError(f"truncated PNG stream: {path} "
                         f"({len(raw)} < {expected} bytes)")
    rows = []
    prev = bytearray(stride)
    off = 0
    for _y in range(h):
        ftype = raw[off]
        line = bytearray(raw[off + 1:off + 1 + stride])
        off += stride + 1
        if ftype == 1:      # Sub
            for i in range(channels, stride):
                line[i] = (line[i] + line[i - channels]) & 0xFF
        elif ftype == 2:    # Up
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 0xFF
        elif ftype == 3:    # Average
            for i in range(stride):
                left = line[i - channels] if i >= channels else 0
                line[i] = (line[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif ftype == 4:    # Paeth
            for i in range(stride):
                a = line[i - channels] if i >= channels else 0
                b = prev[i]
                c = prev[i - channels] if i >= channels else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 0xFF
        elif ftype != 0:
            raise ValueError(f"bad PNG filter {ftype}: {path}")
        prev = line
        rows.append(_to_rgba(line, color, plte))
    return w, h, rows


def _to_rgba(line, color, plte):
    if color == 6:  # RGBA passthrough
        return bytes(line)
    out = bytearray()
    if color == 2:  # RGB
        for i in range(0, len(line), 3):
            out += line[i:i + 3]
            out.append(255)
    elif color == 0:  # gray
        for g in line:
            out += bytes((g, g, g, 255))
    elif color == 4:  # gray+alpha
        for i in range(0, len(line), 2):
            g = line[i]
            out += bytes((g, g, g, line[i + 1]))
    elif color == 3:  # palette
        if plte is None:
            raise ValueError("palette PNG without PLTE chunk")
        for idx in line:
            out += plte[idx * 3:idx * 3 + 3]
            out.append(255)
    return bytes(out)


def read_png(path):
    """Read a PNG as (w, h, RGBA rows): Pillow if available,
    else the stdlib decoder."""
    try:
        from PIL import Image
    except ImportError:
        return read_png_stdlib(path)
    with Image.open(path) as im:
        rgba = im.convert("RGBA")
        w, h = rgba.size
        raw = rgba.tobytes()
    stride = w * 4
    return w, h, [raw[y * stride:(y + 1) * stride] for y in range(h)]


def write_png_stdlib(path, w, h, rgb_rows):
    """Write an 8-bit RGB PNG (filter 0 rows) via stdlib zlib.
    rgb_rows[y] is bytes of length w*3."""
    def chunk(ctype, payload):
        body = ctype + payload
        return (struct.pack(">I", len(payload)) + body
                + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF))
    raw = bytearray()
    for row in rgb_rows:
        if len(row) != w * 3:
            raise ValueError("row width mismatch")
        raw.append(0)
        raw += row
    png = (b"\x89PNG\r\n\x1a\n"
           + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
           + chunk(b"IDAT", zlib.compress(bytes(raw), 6))
           + chunk(b"IEND", b""))
    Path(path).write_bytes(png)


# ---------------------------------------------------------------- metrics

def _median(values):
    s = sorted(values)
    n = len(s)
    return s[n // 2] if n % 2 else (s[n // 2 - 1] + s[n // 2]) // 2


def scene_backgrounds(rows, w, h):
    """Scene-aware backgrounds (Wave-7 §8 I5): (top, bottom) median
    RGB of the centre ROI's top-3 rows and bottom-3 rows — in a
    3D pose scene these sample sky (above the skyline) and
    ground (below the subject) instead of pooling all four frame
    corners (sky + grass + HUD) into one median."""
    x0, x1, y0, y1 = roi_bounds(w, h)

    def _median_rows(ys):
        samples = ([], [], [])
        for y in ys:
            row = rows[min(max(y, 0), h - 1)]
            for x in range(x0, x1):
                i = x * 4
                for ch in range(3):
                    samples[ch].append(row[i + ch])
        return tuple(_median(s) for s in samples)

    top = _median_rows(range(y0, min(y0 + 3, y1)))
    bottom = _median_rows(range(max(y1 - 3, y0), y1))
    return (top, bottom)


def is_foreground(r, g, b, bgs):
    """Foreground iff RGB distance from BOTH scene backgrounds
    exceeds MASK_DIST (shared by silhouette + palette_match_frac)."""
    thresh2 = MASK_DIST * MASK_DIST
    for (br, bgc, bb) in bgs:
        dr, dg, db = r - br, g - bgc, b - bb
        if dr * dr + dg * dg + db * db <= thresh2:
            return False
    return True


def roi_bounds(w, h):
    return (int(w * ROI_X[0]), int(w * ROI_X[1]),
            int(h * ROI_Y[0]), int(h * ROI_Y[1]))


def silhouette(rows, w, h):
    """Centre-ROI mask vs both scene backgrounds (euclidean
    dist > 24 from each; Wave-7 §8 I5). Returns dict(bgs,
    mask_px, bbox, aspect) or the mask count with aspect None
    when empty."""
    bgs = scene_backgrounds(rows, w, h)
    x0, x1, y0, y1 = roi_bounds(w, h)
    minx = miny = None
    maxx = maxy = -1
    count = 0
    for y in range(y0, y1):
        row = rows[y]
        for x in range(x0, x1):
            i = x * 4
            if is_foreground(row[i], row[i + 1], row[i + 2], bgs):
                count += 1
                if minx is None or x < minx:
                    minx = x
                if maxx < x:
                    maxx = x
                if miny is None or y < miny:
                    miny = y
                if maxy < y:
                    maxy = y
    bbox = None
    aspect = None
    if count:
        bw = maxx - minx + 1
        bh = maxy - miny + 1
        bbox = (minx, miny, maxx, maxy)
        aspect = bw / bh if bh else None
    return {"bgs": bgs, "mask_px": count, "bbox": bbox, "aspect": aspect}


def palette_match_frac(rows, w, h, sil, palette):
    """Fraction of mask pixels matching some palette colour under
    some shading factor within +/-12 per channel."""
    if not sil["mask_px"] or not palette:
        return None
    x0, x1, y0, y1 = roi_bounds(w, h)
    bgs = sil["bgs"]
    scaled = []
    for (r, g, b) in palette:
        for f in PALETTE_FACTORS:
            scaled.append((r * f, g * f, b * f))
    tol = PALETTE_TOL
    matched = 0
    for y in range(y0, y1):
        row = rows[y]
        for x in range(x0, x1):
            i = x * 4
            if not is_foreground(row[i], row[i + 1], row[i + 2], bgs):
                continue
            r, g, b = row[i], row[i + 1], row[i + 2]
            for (sr, sg, sb) in scaled:
                if abs(r - sr) <= tol and abs(g - sg) <= tol \
                        and abs(b - sb) <= tol:
                    matched += 1
                    break
    return matched / sil["mask_px"]


def texture_palette(path, topn=PALETTE_TOPN):
    """Top-`topn` opaque RGB colours of a texture PNG, by count
    (ties broken by colour for determinism)."""
    w, h, rows = read_png(path)
    counts = Counter()
    for row in rows:
        for i in range(0, w * 4, 4):
            if row[i + 3] > 0:
                counts[(row[i], row[i + 1], row[i + 2])] += 1
    ranked = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))
    return [colour for colour, _n in ranked[:topn]]


def aspect_ok(measured, expected):
    if measured is None or expected is None:
        return None
    return abs(measured - expected) / expected <= ASPECT_TOL + 1e-9


# ------------------------------------------------------------------ driver

def shot_path(shots_dir, kind, yaw_tag):
    return Path(shots_dir) / f"{kind}_adult_idle_yaw{yaw_tag}.png"


def evaluate_kind(kind, shots_dir, assets_root):
    """One kind row: aspect (front/side), palette, verdict, notes."""
    expected_front, expected_side = ASPECT_TABLE[kind]
    sils = {}
    notes = []
    for tag, label in (("0", "front"), ("90", "side")):
        path = shot_path(shots_dir, kind, tag)
        if not path.exists():
            sils[label] = None
            notes.append(f"missing {label} shot ({path.name})")
            continue
        try:
            w, h, rows = read_png(path)
        except Exception as exc:  # unreadable capture: LIMIT, not crash
            sils[label] = None
            notes.append(f"{label} shot unreadable: {exc}")
            continue
        sil = silhouette(rows, w, h)
        sil["_rows"] = rows
        sil["_w"] = w
        sil["_h"] = h
        sil["_tag"] = tag
        if sil["mask_px"] < MIN_MASK_PX:
            notes.append(f"{label} silhouette empty/tiny "
                         f"({sil['mask_px']} mask px < {MIN_MASK_PX})")
        sils[label] = sil

    front_ok = side_ok = None
    if sils.get("front") and sils["front"]["mask_px"] >= MIN_MASK_PX:
        front_ok = aspect_ok(sils["front"]["aspect"], expected_front)
    if sils.get("side") and sils["side"]["mask_px"] >= MIN_MASK_PX:
        side_ok = aspect_ok(sils["side"]["aspect"], expected_side)

    palette_frac = None
    palette_ok = None
    tex_rel = TEXTURES.get(kind)
    tex_path = (Path(assets_root) / "assets" / "minecraft" / "textures"
                / (tex_rel + ".png")) if tex_rel else None
    palette = None
    if tex_path is not None and tex_path.exists():
        try:
            palette = texture_palette(tex_path)
        except Exception as exc:
            notes.append(f"texture unreadable ({tex_path.name}): {exc}")
    elif tex_path is not None:
        notes.append(f"texture missing ({tex_rel}.png)")
    if palette:
        fracs = []
        for label in ("front", "side"):
            sil = sils.get(label)
            if sil and sil["mask_px"] >= MIN_MASK_PX:
                frac = palette_match_frac(
                    sil["_rows"], sil["_w"], sil["_h"], sil, palette)
                if frac is not None:
                    fracs.append(frac)
        if fracs:
            palette_frac = min(fracs)
            palette_ok = palette_frac >= PALETTE_PASS_FRAC

    checks = [c for c in (front_ok, side_ok, palette_ok) if c is not None]
    if any(c is False for c in checks):
        verdict = "FAIL"
    elif len(checks) == 3 and all(checks):
        verdict = "PASS"
    else:
        verdict = "LIMIT"
    if verdict == "LIMIT" and not notes:
        notes.append("some checks not evaluable")
    return {
        "kind": kind,
        "front_aspect": sils["front"]["aspect"] if sils.get("front") else None,
        "front_mask": sils["front"]["mask_px"] if sils.get("front") else None,
        "side_aspect": sils["side"]["aspect"] if sils.get("side") else None,
        "side_mask": sils["side"]["mask_px"] if sils.get("side") else None,
        "exp_front": expected_front,
        "exp_side": expected_side,
        "front_ok": front_ok, "side_ok": side_ok,
        "palette_frac": palette_frac, "palette_ok": palette_ok,
        "verdict": verdict,
        "notes": "; ".join(notes),
    }


def fmt_aspect(value, expected, ok):
    if value is None:
        return "—"
    mark = "✓" if ok else ("✗" if ok is False else "?")
    return f"{value:.2f} (exp {expected:g}) {mark}"


def render_report(results, shots_dir, assets_root):
    lines = [
        "# Wave 6 — pose-shot arbiter report (§11.3a)",
        "",
        "Generated by `tools/compare_animals.py` (I8). Coarse by design",
        "(spec D-c): centre-ROI silhouette aspect vs the frozen",
        "RECALL-LOW memory table (±15% tripwire) + runtime-texture",
        "palette match (top-5 colours × shading {1,.8,.6,.51} ±12,",
        "PASS ≥0.50 of mask px). Never a pixel-diff vs Mojang.",
        "Fine arbiter = §11.3b Rust zero-pose extents (I5/I6 Batch C2).",
        "",
        f"- shots dir: `{shots_dir}`",
        f"- assets root: `{assets_root}`",
        f"- mask: dist>24 from BOTH scene backgrounds (median of "
        f"ROI top-3 rows = sky, bottom-3 rows = ground; Wave-7 §8 "
        f"I5), centre ROI "
        f"x{ROI_X[0]:.0%}..{ROI_X[1]:.0%} y{ROI_Y[0]:.0%}..{ROI_Y[1]:.0%}",
        "",
        "| Kind | Front aspect (yaw0) | Side aspect (yaw90) | "
        "Palette match | Verdict | Notes |",
        "|---|---|---|---|---|---|",
    ]
    for r in results:
        pal = ("—" if r["palette_frac"] is None
               else f"{r['palette_frac']:.2f} "
                    f"{'✓' if r['palette_ok'] else '✗'}")
        lines.append(
            f"| {r['kind']} "
            f"| {fmt_aspect(r['front_aspect'], r['exp_front'], r['front_ok'])} "
            f"| {fmt_aspect(r['side_aspect'], r['exp_side'], r['side_ok'])} "
            f"| {pal} | **{r['verdict']}** | {r['notes']} |")
    lines.append("")
    lines.append("Verdicts: PASS = all checks pass; FAIL = any evaluated "
                 "check fails; LIMIT = shot/texture missing or silhouette "
                 "empty (nothing failed). Missing live shots are LIMIT "
                 "(captures via tools/pose_shot.py not yet taken), not "
                 "passes. Wave-6 captures/verdicts: docs/waves/"
                 "wave-06-t2.md.")
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------- self-test

def _solid_rgb(w, h, colour):
    row = bytes(colour) * w
    return [row for _ in range(h)]


def _rect_rgb(w, h, bg, rect, colour):
    x0, y0, x1, y1 = rect
    rows = []
    for y in range(h):
        row = bytearray(bytes(bg) * w)
        if y0 <= y < y1:
            for x in range(x0, x1):
                row[x * 3:x * 3 + 3] = bytes(colour)
        rows.append(bytes(row))
    return rows


def _two_tone_rgb(w, h, sky, ground, skyline, rect, colour):
    """Sky/ground two-tone frame (rows < skyline = sky, else
    ground) with a subject rect straddling the skyline."""
    x0, y0, x1, y1 = rect
    rows = []
    for y in range(h):
        row = bytearray(bytes(sky if y < skyline else ground) * w)
        if y0 <= y < y1:
            for x in range(x0, x1):
                row[x * 3:x * 3 + 3] = bytes(colour)
        rows.append(bytes(row))
    return rows


def run_self_test():
    failures = []

    def check(label, cond, extra=""):
        print(f"{'PASS' if cond else 'FAIL'}  {label}"
              + (f"  ({extra})" if extra and not cond else ""))
        if not cond:
            failures.append(label)

    with tempfile.TemporaryDirectory(prefix="compare-animals-test-") as td:
        root = Path(td)
        shots = root / "shots"
        shots.mkdir()
        assets = root / "assets"
        tex_dir = assets / "assets" / "minecraft" / "textures" / "entity" / "pig"
        tex_dir.mkdir(parents=True)
        # Synthetic pig texture: dominant colour (200,60,60).
        write_png_stdlib(tex_dir / "pig.png", 16, 16,
                         _solid_rgb(16, 16, (200, 60, 60)))
        # stdlib reader round-trip (exercised explicitly).
        w, h, rows = read_png_stdlib(tex_dir / "pig.png")
        check("stdlib PNG writer/reader round-trip",
              (w, h) == (16, 16) and rows[0][:4] == bytes((200, 60, 60, 255)))
        pal = texture_palette(tex_dir / "pig.png")
        check("texture palette top colour", pal[:1] == [(200, 60, 60)],
              f"got {pal!r}")

        bg = (30, 30, 30)
        # Front: 71x100 rect -> aspect .71 (pig front table).
        write_png_stdlib(shots / "pig_adult_idle_yaw0.png", 200, 200,
                         _rect_rgb(200, 200, bg, (65, 50, 136, 150),
                                   (200, 60, 60)))
        # Side: 114x100 rect in the 0.8-shaded colour -> aspect 1.14,
        # palette match via factor 0.8.
        write_png_stdlib(shots / "pig_adult_idle_yaw90.png", 200, 200,
                         _rect_rgb(200, 200, bg, (43, 50, 157, 150),
                                   (160, 48, 48)))
        res = evaluate_kind("pig", shots, assets)
        check("synthetic pig front aspect ≈ .71",
              res["front_aspect"] is not None
              and abs(res["front_aspect"] - 0.71) <= 0.02,
              f"got {res['front_aspect']}")
        check("synthetic pig side aspect ≈ 1.14",
              res["side_aspect"] is not None
              and abs(res["side_aspect"] - 1.14) <= 0.02,
              f"got {res['side_aspect']}")
        check("synthetic pig palette frac == 1.0",
              res["palette_frac"] == 1.0, f"got {res['palette_frac']}")
        check("synthetic pig verdict PASS", res["verdict"] == "PASS",
              f"got {res['verdict']} notes={res['notes']}")

        # Scene-aware bg (Wave-7 §8 I5): two-tone sky/ground frame,
        # subject straddling the skyline. Old corner-median pooled
        # sky+ground and masked ~the whole ROI; scene_backgrounds
        # must recover sky/ground and mask ≈ subject only.
        sky, ground = (110, 160, 220), (80, 140, 60)
        write_png_stdlib(shots / "pig_adult_idle_yaw0.png", 200, 200,
                         _two_tone_rgb(200, 200, sky, ground, 100,
                                       (65, 50, 136, 150), (200, 60, 60)))
        _w, _h, _rows = read_png_stdlib(shots / "pig_adult_idle_yaw0.png")
        check("scene_backgrounds = (sky, ground) medians",
              scene_backgrounds(_rows, _w, _h) == (sky, ground),
              f"got {scene_backgrounds(_rows, _w, _h)}")
        check("is_foreground needs dist>24 from BOTH bgs",
              not is_foreground(*sky, (sky, ground))
              and not is_foreground(*ground, (sky, ground))
              and is_foreground(200, 60, 60, (sky, ground)))
        pig2 = evaluate_kind("pig", shots, assets)
        check("two-tone pig front mask == subject px (71x100)",
              pig2["front_mask"] == 71 * 100,
              f"got {pig2['front_mask']} (ROI is 120x140=16800)")
        check("two-tone pig front aspect within ±15% of .71",
              pig2["front_ok"] is True
              and abs(pig2["front_aspect"] - 0.71) <= 0.02,
              f"got {pig2['front_aspect']}")

        # F1 (Wave-7 §8 I5): horse palette reads coat 0 = horse_black
        # (runtime variant-0 specimen), not the brown coat. Synthetic
        # black-coat horse on a two-tone scene must PASS end-to-end;
        # with the brown mapping the texture would be missing (LIMIT).
        check("F1 horse texture == entity/horse/horse_black (coat 0)",
              TEXTURES["horse"] == "entity/horse/horse_black")
        horse_tex = (assets / "assets" / "minecraft" / "textures"
                     / "entity" / "horse")
        horse_tex.mkdir(parents=True, exist_ok=True)
        write_png_stdlib(horse_tex / "horse_black.png", 16, 16,
                         _solid_rgb(16, 16, (20, 20, 20)))
        write_png_stdlib(shots / "horse_adult_idle_yaw0.png", 400, 200,
                         _two_tone_rgb(400, 200, sky, ground, 100,
                                       (178, 50, 223, 150), (20, 20, 20)))
        write_png_stdlib(shots / "horse_adult_idle_yaw90.png", 400, 200,
                         _two_tone_rgb(400, 200, sky, ground, 100,
                                       (125, 50, 275, 150), (20, 20, 20)))
        horse = evaluate_kind("horse", shots, assets)
        check("synthetic black-coat horse verdict PASS (F1 palette)",
              horse["verdict"] == "PASS" and horse["palette_frac"] == 1.0,
              f"got {horse['verdict']} pal={horse['palette_frac']} "
              f"notes={horse['notes']}")

        # FAIL case: side rect 200x100 -> aspect 2.0 vs exp 1.14.
        write_png_stdlib(shots / "cow_adult_idle_yaw90.png", 220, 200,
                         _rect_rgb(220, 200, bg, (10, 50, 210, 150),
                                   (90, 70, 60)))
        cow = evaluate_kind("cow", shots, assets)
        check("wrong-aspect cow verdict FAIL", cow["verdict"] == "FAIL",
              f"got {cow['verdict']} side={cow['side_aspect']}")
        check("missing-front cow front_ok is None (LIMIT-side)",
              cow["front_ok"] is None)

        # LIMIT case: no shots at all for sheep.
        sheep = evaluate_kind("sheep", shots, assets)
        check("no-shot sheep verdict LIMIT", sheep["verdict"] == "LIMIT",
              f"got {sheep['verdict']}")

        report = render_report([res, cow, sheep], shots, assets)
        check("report renders all three verdicts",
              all(v in report for v in ("PASS", "FAIL", "LIMIT"))
              and "pig" in report and "cow" in report)

    check("aspect tolerance ±15% boundary",
          aspect_ok(1.15, 1.0) is True and aspect_ok(1.16, 1.0) is False
          and aspect_ok(0.85, 1.0) is True and aspect_ok(0.84, 1.0) is False)
    check("memory table covers all 15 kinds",
          set(ASPECT_TABLE) == set(KIND_ORDER)
          and set(TEXTURES) == set(KIND_ORDER))

    print(f"self-test: {'FAIL' if failures else 'PASS'} "
          f"({len(failures)} failure(s))")
    return 1 if failures else 0


def main(argv=None):
    parser = argparse.ArgumentParser(
        description=("Pose-shot arbiter (Wave 6 spec §11.3a): silhouette "
                     "aspect (±15% frozen memory table) + runtime-texture "
                     "palette match on pose-shot PNGs; writes the "
                     "per-kind PASS/FAIL/LIMIT report."))
    parser.add_argument("--shots-dir", default="/tmp/opencode/pose-shots",
                        help="pose_shot.py output dir (default: /tmp/opencode/pose-shots)")
    parser.add_argument("--assets-root", default=None,
                        help="assets root containing assets/minecraft "
                             "(default: $CASCADE_ASSETS or "
                             "<repo>/local-assets/vanilla-1.8.9)")
    parser.add_argument("--out", default=None,
                        help="report path (default: "
                             "<repo>/docs/waves/wave-06-pose-report.md)")
    parser.add_argument("--kind", action="append", default=None,
                        help="limit to this kind token (repeatable; "
                             "default: all 15)")
    parser.add_argument("--self-test", action="store_true",
                        help="run synthetic-image self-tests and exit")
    args = parser.parse_args(argv)

    if args.self_test:
        return run_self_test()

    script_dir = Path(__file__).resolve().parent
    repo_root = script_dir.parent
    if args.assets_root:
        assets_root = Path(args.assets_root)
    elif os.environ.get("CASCADE_ASSETS"):
        assets_root = Path(os.environ["CASCADE_ASSETS"])
    else:
        assets_root = repo_root / "local-assets" / "vanilla-1.8.9"
    if not assets_root.is_absolute():
        assets_root = (Path.cwd() / assets_root).resolve()
    shots_dir = Path(args.shots_dir)
    if not shots_dir.is_absolute():
        shots_dir = (Path.cwd() / shots_dir).resolve()
    out_path = Path(args.out) if args.out else (
        repo_root / "docs" / "waves" / "wave-06-pose-report.md")
    if not out_path.is_absolute():
        out_path = (Path.cwd() / out_path).resolve()

    kinds = KIND_ORDER
    if args.kind:
        bad = [k for k in args.kind if k not in KIND_ORDER]
        if bad:
            print(f"ERROR: unknown kind token(s) {bad}; valid: {KIND_ORDER}",
                  file=sys.stderr)
            return 3
        kinds = [k for k in KIND_ORDER if k in args.kind]

    if not shots_dir.exists():
        print(f"ERROR: shots dir missing: {shots_dir} "
              "(run tools/pose_shot.py first; §3.6 envs landed in "
              "play.rs at W6 I7)",
              file=sys.stderr)
        return 2

    results = [evaluate_kind(k, shots_dir, assets_root) for k in kinds]
    report = render_report(results, shots_dir, assets_root)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(report, encoding="utf-8")
    print(report)
    print(f"report written: {out_path}")
    fails = [r["kind"] for r in results if r["verdict"] == "FAIL"]
    print(f"verdicts: " + ", ".join(
        f"{r['kind']}={r['verdict']}" for r in results))
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
