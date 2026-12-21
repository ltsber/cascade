#!/usr/bin/env python3
"""Pixel-diff two screenshots (same client size) with per-region stats.

Usage:
    python3 tools/screenshot_diff.py A.png B.png [--json out.json]
        [--grid 16] [--align] [--self-test]

Outputs: mean abs diff (0..255), share of pixels differing by >8 on any
channel, and per-region (grid x grid blocks) means. `--align` searches
+-4 px shifts of B for the best match. Pure stdlib (PNG via zlib).
"""

import json
import sys
import zlib


def read_png(path):
    """Minimal PNG reader: 8-bit RGB/RGBA, no interlace."""
    import struct

    with open(path, "rb") as f:
        data = f.read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    pos, w, h, idat, bitdepth, ctype = 8, 0, 0, b"", 0, 0
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos : pos + 4])
        ctag = data[pos + 4 : pos + 8]
        body = data[pos + 8 : pos + 8 + length]
        if ctag == b"IHDR":
            w, h, bitdepth, ctype = struct.unpack(">IIBB", body[:10])
        elif ctag == b"IDAT":
            idat += body
        elif ctag == b"IEND":
            break
        pos += 12 + length
    if bitdepth != 8 or ctype not in (2, 6):
        raise ValueError(f"{path}: need 8-bit RGB/RGBA (got depth {bitdepth} type {ctype})")
    nch = 3 if ctype == 2 else 4
    raw = zlib.decompress(idat)
    stride = w * nch
    out = bytearray(w * h * nch)
    prev = bytearray(stride)
    ip = 0
    for y in range(h):
        ft = raw[ip]
        ip += 1
        line = bytearray(raw[ip : ip + stride])
        ip += stride
        if ft == 1:  # Sub
            for i in range(nch, stride):
                line[i] = (line[i] + line[i - nch]) & 0xFF
        elif ft == 2:  # Up
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 0xFF
        elif ft == 3:  # Average
            for i in range(stride):
                a = line[i - nch] if i >= nch else 0
                line[i] = (line[i] + ((a + prev[i]) >> 1)) & 0xFF
        elif ft == 4:  # Paeth
            for i in range(stride):
                a = line[i - nch] if i >= nch else 0
                b = prev[i]
                c = prev[i - nch] if i >= nch else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 0xFF
        out[y * stride : (y + 1) * stride] = line
        prev = line
    return w, h, nch, out


def diff(a, b, dx=0, dy=0):
    """Stats comparing image a against image b shifted by (dx, dy)."""
    wa, ha, ca, pa = a
    wb, hb, cb, pb = b
    w, h = min(wa, wb), min(ha, hb)
    total = 0
    sum_abs = 0
    over8 = 0
    for y in range(max(0, dy), min(h, h + dy)):
        for x in range(max(0, dx), min(w, w + dx)):
            ia = (y * wa + x) * ca
            ib = ((y - dy) * wb + (x - dx)) * cb
            d = 0
            for c in range(3):
                d = max(d, abs(pa[ia + c] - pb[ib + c]))
            sum_abs += d
            if d > 8:
                over8 += 1
            total += 1
    return {
        "pixels": total,
        "mean_abs": round(sum_abs / max(1, total), 3),
        "frac_over8": round(over8 / max(1, total), 5),
    }


def region_means(a, b, grid):
    wa, ha, ca, pa = a
    wb, hb, cb, pb = b
    w, h = min(wa, wb), min(ha, hb)
    out = []
    for gy in range(grid):
        row = []
        for gx in range(grid):
            x0, x1 = gx * w // grid, (gx + 1) * w // grid
            y0, y1 = gy * h // grid, (gy + 1) * h // grid
            s, n = 0, 0
            for y in range(y0, y1, 2):
                for x in range(x0, x1, 2):
                    ia = (y * wa + x) * ca
                    ib = (y * wb + x) * cb
                    s += max(abs(pa[ia + c] - pb[ib + c]) for c in range(3))
                    n += 1
            row.append(round(s / max(1, n), 1))
        out.append(row)
    return out


def synthetic(width, height, nch, pattern):
    buf = bytearray(width * height * nch)
    for y in range(height):
        for x in range(width):
            i = (y * width + x) * nch
            r, g, bl = pattern(x, y)
            buf[i], buf[i + 1], buf[i + 2] = r, g, bl
    return width, height, nch, buf


def self_test():
    base = synthetic(32, 24, 4, lambda x, y: ((x * 7) % 256, (y * 11) % 256, (x + y) % 256))
    # Shifted copy by (3, 2): pixel (x, y) of shifted holds base (x-3, y-2),
    # so diffing with offset (3, 2) must align back to ~0.
    w, h, nch, src = base
    buf = bytearray(w * h * nch)
    for y in range(h):
        for x in range(w):
            if x >= 3 and y >= 2:
                si = ((y - 2) * w + (x - 3)) * nch
                di = (y * w + x) * nch
                buf[di : di + nch] = src[si : si + nch]
    shifted = (w, h, nch, buf)
    d0 = diff(base, shifted)
    # shifted(x, y) == base(x - 3, y - 2) => compare with b at (x - dx)
    # so dx = -3, dy = -2 aligns them.
    d3 = diff(base, shifted, -3, -2)
    assert d0["frac_over8"] > 0.3, d0
    assert d3["frac_over8"] < 0.02, d3
    assert d3["mean_abs"] < 1.0, d3
    # Identity is exact.
    ident = diff(base, base)
    assert ident["mean_abs"] == 0.0 and ident["frac_over8"] == 0.0
    print("self-test: PASS (shift align, identity)")


def main(argv):
    if "--self-test" in argv:
        self_test()
        return 0
    args = [a for a in argv[1:] if not a.startswith("--")]
    flags = [a for a in argv[1:] if a.startswith("--")]
    if len(args) < 2:
        print(
            "usage: screenshot_diff.py A.png B.png [--json out.json] [--grid N] [--align]",
            file=sys.stderr,
        )
        return 2
    a, b = read_png(args[0]), read_png(args[1])
    result = {"a": args[0], "b": args[1], "same_size": (a[0], a[1]) == (b[0], b[1]), "diff": diff(a, b)}
    if "--align" in flags:
        best = None
        for dy in range(-4, 5):
            for dx in range(-4, 5):
                d = diff(a, b, dx, dy)
                key = (d["frac_over8"], d["mean_abs"])
                if best is None or key < best[0]:
                    best = (key, {"dx": dx, "dy": dy, **d})
        result["best_align"] = best[1]
    grid = 16
    if "--grid" in argv:
        grid = int(argv[argv.index("--grid") + 1])
    result["region_means"] = region_means(a, b, grid)
    text = json.dumps(result, indent=1)
    if "--json" in argv:
        out = argv[argv.index("--json") + 1]
        with open(out, "w") as f:
            f.write(text)
    print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
