#!/usr/bin/env python3
"""Border break/place click test for the Cascade playable slice.

Wave 3, implementer I2 (docs/waves/wave-03-spec.md section I2). This is a
self-contained python3 harness (stdlib only, plus the `xdotool`, `wmctrl`,
`xwininfo` and ImageMagick `import` CLIs) that:

  1. launches the release `cascade` binary itself (direct child process,
     `CASCADE_STREAM_BUDGET=1 CASCADE_FPS_LOG=1 CASCADE_STREAM_JOBS=1`,
     no `CASCADE_STREAM_WALK`),
  2. resolves *its own* window strictly by elimination: windows present
     before launch are snapshotted and never touched; the harness window
     is the Cascade window whose pid (per `wmctrl -l -p`) equals the
     child pid it spawned. A pre-existing user Cascade window is ignored
     throughout (never activated, clicked, or killed),
  3. activates only that window (runbook section 4.2 recipe), clicks to
     capture the mouse, and waits for the spawn `cascade-stream-settled`
     probe line,
  4. CONTROL at spawn: pitch down, break (LMB) and place-back attempts
     (RMB, grass block slot 5), asserting on probe `vertices~` deltas in
     `cascade-fps` windows,
  5. BORDER: toggle fly, rise, then strafe east (still facing south,
     yaw 0 -- see geometry note below) into the chunk-edge column
     `x & 15 == 15`, pitch down, break there, then place back. Each
     attempt is verified only by probe evidence (`vertices~` delta,
     pending queues back at 0 in `cascade-stream` windows) plus
     centre-region screenshot diffs, all saved under the output dir.

Geometry note (why east-by-strafe, facing south): at spawn the player
faces south (yaw 0, look_dir = +z) and the code's left vector at yaw 0
is +x, so holding A strafes east with no yaw change at all. A steep
downward ray then hits the surface block in the player's own x column.
So the border column is reached by timed strafe holds, and the ray's
x is `floor(pos.x)` regardless of pitch -- only z advances slightly
south, staying in an interior z column so that *only* the x-border
triggers the neighbour reprepare. This exercises exactly the
`reprepare_block` border path (`play.rs` x&15==15 -> chunk (x+1, z))
that spec I2(b) targets, while staying inside the spawn chunk so the
prepared-chunk set (and therefore the `vertices~` baseline) is
unchanged. `--edge south` is the symmetric variant (z&15==15 via W).

Honesty rules (spec I2 + wave instructions):
  * The harness proves the *effect* (vertices delta + screenshot diff).
    Neighbour-chunk attribution of the reprepare is structural
    (`reprepare_block` targets, play.rs) -- the tool says so in every
    verdict line. It never claims chunk attribution from the probe.
  * Player position is NOT probe-observable (no position probe line;
    the HUD text is the only in-game display of it and this tool does
    not OCR). Timed-move positions printed by the tool are nominal
    estimates (11 blocks/s fly speed). The authoritative position
    evidence is the HUD (`pos:` line) visible in the saved full-window
    screenshots, which a human operator reads after the run. Border
    PASS from the tool therefore always carries that caveat, and the
    operator must confirm `pos x in [15,16)` (east) in the aim/break
    screenshot before reporting border success.
  * Exhausted retries produce an honest LIMIT verdict, which is a
    valid spec outcome (closes the item as automation-limit with the
    harness kept for manual reuse), never a PASS.

Verdicts (printed as `VERDICT: ...`, also in summary.json):
  PASS-border-exercised  control break+place effected, AND a border
                         break (estimated edge column) effected with
                         a following place effect, pending back to 0.
  LIMIT-CAPTURE          capture click did not take (overlay stayed).
  LIMIT-WINDOW           own window could not be resolved by pid.
  LIMIT-CONTROL          spawn control break never effected.
  LIMIT-REACH            border column not (provably) reached/effected
                         within the attempt budget (evidence saved).
  LIMIT-PLACE            border break effected, place-back not detected.
  LIMIT-TIMEOUT          global --timeout deadline hit mid-run.
  LIMIT-INTERFERENCE     spawn settle not at loaded=49: another agent /
                         user moved the player in OUR window before our
                         control phase (concurrent-harness steering).
                         Screenshots show the wandered HUD state.
  ERROR-*                harness/launch failure (see log).

Exit codes: 0 = PASS-*, 2 = LIMIT-* (valid outcome), 1 = ERROR-*.

Mouse calibration: synthetic `xdotool mousemove_relative` bursts on
this host deliver ~2x the sent pixels to egui `pointer.motion()`
(Wave-2 T2 p2b evidence: 300 px sent -> HUD pitch 79.1 deg =
2 * 300 * 0.0023 rad; see spec I3 for the game-side investigation).
`--mouse-factor` (default 2.0) encodes that measurement for pitch
targets; returning pitch to 0 by re-sending the negated pixel total
is factor-independent. I3 may change the game-side sensitivity --
re-measure and pass the new factor if the HUD pitch in screenshots
disagrees with the estimates logged here.

Examples:
  python3 tools/border_click_test.py --help
  python3 tools/border_click_test.py                 # live run, 180 s cap
  python3 tools/border_click_test.py --label t2rerun --timeout 240
  python3 tools/border_click_test.py --edge south    # z-border variant

Outputs (default): /tmp/opencode/w3border/<label>/
  game.err / game.out   raw child stderr/stdout
  steps.txt             timestamped step log (also stdout)
  summary.json          machine-readable verdict + all evidence refs
  *.png                 full-window screenshots per step (HUD readable)
"""

import argparse
import hashlib
import json
import math
import os
import re
import shutil
import subprocess
import sys
import threading
import time
import zlib
from datetime import datetime, timezone
from pathlib import Path

TITLE_SUBSTR = "Cascade"
SENS_RAD_PER_PX = 0.0023  # play.rs: yaw/pitch += motion_px * 0.0023
SPAWN_AXIS = 8.5          # spawn pos is [8.5, height+1, 8.5] (play.rs)
FPS_RE = re.compile(
    r"cascade-fps: frames=(\d+) avg_ms=([\d.]+) fps=([\d.]+) "
    r"loaded_chunks=(\d+) prepared_chunks=(\d+) vertices~(\d+)"
)
STREAM_RE = re.compile(
    r"cascade-stream: frames=(\d+) max_ms=([\d.]+) hitches>50ms=(\d+) "
    r"jobs=(\d+) stream_ms=([\d.]+) pending_gen=(\d+) pending_prep=(\d+) "
    r"pending_reprep=(\d+) loaded=(\d+) prepared=(\d+)"
)
SETTLED_RE = re.compile(
    r"cascade-stream-settled: at_frame=(\d+) loaded=(\d+) prepared=(\d+) "
    r"vertices_desired=(\d+) jobs_total=(\d+) stream_ms_total=([\d.]+)"
)
WMCTRL_RE = re.compile(r"^(0x[0-9a-fA-F]+)\s+(-?\d+)\s+(\d+)\s+\S+\s+(.*)$")


# ---------------------------------------------------------------------------
# Minimal PNG decoder (stdlib zlib) for screenshot centre-region diffs.
# Supports 8-bit non-interlaced gray/RGB/palette/RGBA as emitted by
# ImageMagick `import -window`. Returns (width, height, rgb_bytes).
# ---------------------------------------------------------------------------

def read_png_rgb(path):
    data = Path(path).read_bytes()
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError("not a PNG")
    pos = 8
    idat = bytearray()
    palette = []
    width = height = bitdepth = colortype = interlace = None
    while pos + 8 <= len(data):
        length = int.from_bytes(data[pos:pos + 4], "big")
        ctype = data[pos + 4:pos + 8]
        chunk = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if ctype == b"IHDR":
            width = int.from_bytes(chunk[0:4], "big")
            height = int.from_bytes(chunk[4:8], "big")
            bitdepth = chunk[8]
            colortype = chunk[9]
            interlace = chunk[12]
        elif ctype == b"PLTE":
            palette = [tuple(chunk[i:i + 3]) for i in range(0, len(chunk), 3)]
        elif ctype == b"IDAT":
            idat.extend(chunk)
        elif ctype == b"IEND":
            break
    if interlace != 0 or bitdepth != 8 or colortype not in (0, 2, 3, 4, 6):
        raise ValueError(f"unsupported PNG (ct={colortype} bd={bitdepth} i={interlace})")
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[colortype]
    stride = width * channels
    raw = zlib.decompress(bytes(idat))
    out = bytearray()
    prev = bytearray(stride)
    p = 0
    for _y in range(height):
        filt = raw[p]
        p += 1
        row = bytearray(raw[p:p + stride])
        p += stride
        if filt == 1:
            for i in range(channels, stride):
                row[i] = (row[i] + row[i - channels]) & 0xFF
        elif filt == 2:
            for i in range(stride):
                row[i] = (row[i] + prev[i]) & 0xFF
        elif filt == 3:
            for i in range(stride):
                left = row[i - channels] if i >= channels else 0
                row[i] = (row[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif filt == 4:
            for i in range(stride):
                a = row[i - channels] if i >= channels else 0
                b = prev[i]
                c = prev[i - channels] if i >= channels else 0
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                pred = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                row[i] = (row[i] + pred) & 0xFF
        elif filt != 0:
            raise ValueError(f"bad PNG filter {filt}")
        out.extend(row)
        prev = row
    if colortype == 2:
        return width, height, bytes(out)
    rgb = bytearray(width * height * 3)
    for i in range(width * height):
        if colortype == 0:
            g = out[i]
            rgb[3 * i:3 * i + 3] = bytes((g, g, g))
        elif colortype == 3:
            r, g, b = palette[out[i]]
            rgb[3 * i:3 * i + 3] = bytes((r, g, b))
        elif colortype == 4:
            g = out[2 * i]
            rgb[3 * i:3 * i + 3] = bytes((g, g, g))
        else:  # 6 RGBA
            rgb[3 * i:3 * i + 3] = out[4 * i:4 * i + 3]
    return width, height, bytes(rgb)


def crosshair_bright_frac(path):
    """Fraction of bright pixels on the centre crosshair arms, or None.

    Captured frames draw a white crosshair at the exact centre
    (play.rs HUD); uncaptured frames show the dark overlay box there
    instead. Measured on Wave-2 + Wave-3 screenshots: uncaptured
    <=0.10, captured >=0.43. This is the robust capture detector --
    centre-region diff alone false-positives when another process
    walks the player (scene changes, overlay stays)."""
    try:
        w, h, rgb = read_png_rgb(path)
    except Exception:
        return None
    cx, cy = w // 2, h // 2
    pts = []
    for k in range(-7, 8):
        for (x, y) in [(cx + k, cy), (cx, cy + k)]:
            i = (y * w + x) * 3
            pts.append((rgb[i] + rgb[i + 1] + rgb[i + 2]) // 3)
    bright = sum(1 for v in pts if v > 170)
    return bright / len(pts) if pts else None


def centre_diff_frac(path_a, path_b):
    """Fraction of differing pixels in the centre box, or None.

    The centre box covers the capture overlay / crosshair / aim point.
    A static scene with capture state unchanged diffs ~0 (the fps HUD
    digits live top-left, outside the box)."""
    try:
        wa, ha, pa = read_png_rgb(path_a)
        wb, hb, pb = read_png_rgb(path_b)
    except Exception:
        return None
    if (wa, ha) != (wb, hb):
        return None
    x0, x1 = int(wa * 0.36), int(wa * 0.64)
    y0, y1 = int(ha * 0.40), int(ha * 0.60)
    diff = total = 0
    for y in range(y0, y1):
        base = y * wa * 3
        for x in range(x0, x1):
            i = base + x * 3
            total += 1
            if abs(pa[i] - pb[i]) > 8 or abs(pa[i + 1] - pb[i + 1]) > 8 \
                    or abs(pa[i + 2] - pb[i + 2]) > 8:
                diff += 1
    return diff / total if total else None


# ---------------------------------------------------------------------------
# Small helpers
# ---------------------------------------------------------------------------

def run_cmd(args, timeout=15):
    try:
        return subprocess.run(args, capture_output=True, text=True,
                              timeout=timeout)
    except Exception as exc:  # missing binary, timeout, ...
        class R:  # minimal CompletedProcess stand-in
            returncode = -1
            stdout = ""
            stderr = str(exc)
        return R()


def loadavg_label():
    try:
        vals = Path("/proc/loadavg").read_text().split()[:3]
        return " ".join(vals)
    except OSError:
        return "unavailable"


def list_windows():
    """[(winid, desktop, pid, title)] from wmctrl -l -p ([] on failure)."""
    out = []
    r = run_cmd(["wmctrl", "-l", "-p"])
    if r.returncode != 0:
        return out
    for line in r.stdout.splitlines():
        m = WMCTRL_RE.match(line.strip())
        if m:
            out.append((m.group(1), int(m.group(2)), int(m.group(3)), m.group(4)))
    return out


def window_geometry(winid):
    """(width, height) from xwininfo -id, or (None, None)."""
    r = run_cmd(["xwininfo", "-id", winid])
    w = h = None
    for line in r.stdout.splitlines():
        m = re.match(r"\s*Width:\s*(\d+)", line)
        if m:
            w = int(m.group(1))
        m = re.match(r"\s*Height:\s*(\d+)", line)
        if m:
            h = int(m.group(1))
    return w, h


class Limit(Exception):
    """Raised with a LIMIT verdict string to abort the run cleanly."""


# ---------------------------------------------------------------------------
# Probe reader thread state
# ---------------------------------------------------------------------------

class Probe:
    def __init__(self):
        self.lock = threading.Lock()
        self.atlas_seen = False
        self.fps = []       # dicts: t, loaded, prepared, verts
        self.stream = []    # dicts: t, pending sum, loaded, prepared
        self.settled = []   # dicts: t, loaded, prepared, verts_desired
        self.raw_lines = 0

    def feed(self, line, now):
        with self.lock:
            self.raw_lines += 1
            if "atlas built" in line:
                self.atlas_seen = True
            m = FPS_RE.search(line)
            if m:
                self.fps.append({
                    "t": now, "loaded": int(m.group(4)),
                    "prepared": int(m.group(5)), "verts": int(m.group(6)),
                    "fps": float(m.group(3)),
                })
                return
            m = SETTLED_RE.search(line)
            if m:
                self.settled.append({
                    "t": now, "loaded": int(m.group(2)),
                    "prepared": int(m.group(3)),
                    "verts_desired": int(m.group(4)),
                    "jobs_total": int(m.group(5)),
                })
                return
            m = STREAM_RE.search(line)
            if m:
                self.stream.append({
                    "t": now,
                    "pending": int(m.group(6)) + int(m.group(7)) + int(m.group(8)),
                    "loaded": int(m.group(9)), "prepared": int(m.group(10)),
                })

    def latest_verts(self):
        with self.lock:
            return self.fps[-1]["verts"] if self.fps else None

    def latest_loaded(self):
        with self.lock:
            if self.settled:
                return self.settled[-1]["loaded"]
            return self.fps[-1]["loaded"] if self.fps else None

    def latest_pending(self):
        with self.lock:
            return self.stream[-1]["pending"] if self.stream else None

    def settled_count(self):
        with self.lock:
            return len(self.settled)


# ---------------------------------------------------------------------------
# Harness
# ---------------------------------------------------------------------------

class BorderClickTest:
    def __init__(self, args, repo_root, outdir):
        self.args = args
        self.repo_root = repo_root
        self.outdir = outdir
        self.start = time.monotonic()
        self.deadline = self.start + args.timeout
        # Phases stop at action_deadline; the remaining reserve bounds
        # cleanup (Escape, final screenshot, child termination) so the
        # whole run stays within --timeout plus a few cleanup seconds
        # under load (screenshots slow down when contended).
        self.action_deadline = self.deadline - 12.0 \
            if args.timeout > 30 else self.deadline
        self.verdict_info = {}
        self.probe = Probe()
        self.proc = None
        self.winid = None
        self.win_w = self.win_h = None
        self.held_keys = set()
        self.pitch_px = 0            # cumulative dy pixels sent (captured)
        self.est_x = SPAWN_AXIS      # nominal timed-move estimates only
        self.est_z = SPAWN_AXIS
        self.screenshots = []
        self.events = []
        self.steps_fh = open(outdir / "steps.txt", "a", buffering=1)
        self.control = {"break": None, "place_attempts": []}
        self.border_attempts = []
        self.before_windows = []
        self.captured = False
        self.verdict = None
        self.spawn_loaded = None
        self.spawn_verts_desired = None

    # -- logging ------------------------------------------------------------
    def log(self, msg):
        ts = datetime.now(timezone.utc).strftime("%H:%M:%S")
        elapsed = time.monotonic() - self.start
        line = f"[{ts} +{elapsed:6.1f}s] {msg}"
        print(line, flush=True)
        try:
            self.steps_fh.write(line + "\n")
        except (ValueError, OSError):
            pass  # steps file already closed during cleanup; stdout keeps it

    def event(self, kind, **kw):
        rec = {"t": round(time.monotonic() - self.start, 2), "kind": kind}
        rec.update(kw)
        self.events.append(rec)

    def remaining(self):
        return self.deadline - time.monotonic()

    def check_deadline(self):
        if time.monotonic() > self.action_deadline:
            raise Limit("LIMIT-TIMEOUT")

    # -- probe waits ---------------------------------------------------------
    def wait_for(self, pred, timeout, what):
        end = min(time.monotonic() + timeout, self.action_deadline)
        while time.monotonic() < end:
            if pred():
                return True
            time.sleep(0.15)
        return pred()

    def wait_verts_change(self, prev_verts, timeout=7.0):
        """Return new verts != prev_verts within timeout, else None."""
        if prev_verts is None:
            return None
        found = []

        def pred():
            v = self.probe.latest_verts()
            if v is not None and v != prev_verts:
                found.append(v)
                return True
            return False

        if self.wait_for(pred, timeout, "verts change"):
            return found[0]
        return None

    def wait_stable_verts(self, timeout=30.0):
        """Latest verts once two consecutive fps windows agree."""
        ok = self.wait_for(lambda: len(self.probe.fps) >= 2, timeout, "fps")
        if not ok:
            return self.probe.latest_verts()
        # poll until last two fps windows agree (or deadline)
        def stable():
            with self.probe.lock:
                f = self.probe.fps
                return len(f) >= 2 and f[-1]["verts"] == f[-2]["verts"]
        self.wait_for(stable, timeout, "stable verts")
        return self.probe.latest_verts()

    def pending_zero_recently(self, since_t):
        with self.probe.lock:
            return any(s["pending"] == 0 and s["t"] >= since_t
                       for s in self.probe.stream)

    # -- X11 actions (only ever addressed to self.winid) ---------------------
    def xdotool(self, *a):
        r = run_cmd(["xdotool", *a], timeout=20)
        if r.returncode != 0:
            self.log(f"WARN xdotool {' '.join(a)} rc={r.returncode} "
                     f"{(r.stderr or '').strip()[:160]}")
        return r

    def activate_ours(self):
        wid = self.winid
        run_cmd(["wmctrl", "-i", "-a", wid])
        self.xdotool("windowactivate", "--sync", wid)
        self.xdotool("windowfocus", "--sync", wid)
        self.xdotool("windowraise", wid)
        time.sleep(0.4)
        active = run_cmd(["xdotool", "getactivewindow"]).stdout.strip()
        # xdotool prints decimal; compare numerically when possible.
        try:
            ok = int(active, 10) == int(wid, 16)
        except ValueError:
            ok = active.lower() == wid.lower().lstrip("0x")
        self.log(f"activate ours winid={wid} active={active} match={ok}")
        return ok

    def ensure_active(self):
        r = run_cmd(["xdotool", "getactivewindow"])
        active = r.stdout.strip()
        try:
            ok = int(active, 10) == int(self.winid, 16)
        except ValueError:
            ok = False
        if not ok:
            self.log(f"WARN active window {active} != ours {self.winid}; "
                     "re-activating ours only")
            self.activate_ours()
        return ok

    def screenshot(self, name):
        path = self.outdir / name
        r = run_cmd(["import", "-window", self.winid, str(path)], timeout=20)
        if r.returncode != 0 or not path.exists():
            self.log(f"WARN screenshot {name} failed rc={r.returncode} "
                     f"{(r.stderr or '').strip()[:160]}")
            return None
        self.screenshots.append(name)
        self.log(f"screenshot {name} bytes={path.stat().st_size}")
        return path

    def rel_move(self, dx, dy):
        """Relative mouse move in <=25px bursts (p2-proven stride)."""
        steps = max(1, math.ceil(max(abs(dx), abs(dy)) / 25))
        for _ in range(steps):
            sx = int(round(dx / steps))
            sy = int(round(dy / steps))
            self.xdotool("mousemove_relative", "--sync", "--", str(sx), str(sy))
            self.pitch_px += sy
            time.sleep(0.05)
        self.check_deadline()

    def pitch_est_deg(self):
        return self.pitch_px * self.args.mouse_factor * SENS_RAD_PER_PX \
            * 180.0 / math.pi

    def pitch_to(self, target_deg):
        cur = self.pitch_est_deg()
        dy = int(round(math.radians(target_deg - cur)
                       / (SENS_RAD_PER_PX * self.args.mouse_factor)))
        if dy:
            self.log(f"pitch -> ~{target_deg}deg est (dy={dy}px, "
                     f"cum_px={self.pitch_px}, est={cur:.1f}deg)")
            self.rel_move(0, dy)
            time.sleep(0.3)

    def key_tap(self, key, hold=0.25):
        self.xdotool("keydown", "--window", self.winid, key)
        self.held_keys.add(key)
        time.sleep(hold)
        self.xdotool("keyup", "--window", self.winid, key)
        self.held_keys.discard(key)

    def key_hold(self, key, secs):
        self.ensure_active()
        self.xdotool("keydown", "--window", self.winid, key)
        self.held_keys.add(key)
        try:
            time.sleep(secs)
        finally:
            self.xdotool("keyup", "--window", self.winid, key)
            self.held_keys.discard(key)
        if key == "a":
            self.est_x += self.args.fly_speed * secs
        elif key == "d":
            self.est_x -= self.args.fly_speed * secs
        elif key == "w":
            self.est_z += self.args.fly_speed * secs
        elif key == "s":
            self.est_z -= self.args.fly_speed * secs
        self.log(f"held {key} {secs:.2f}s -> est pos x={self.est_x:.1f} "
                 f"z={self.est_z:.1f} (nominal)")

    def click(self, button):
        self.ensure_active()
        # Pointer is captured/confined to our window by the game, but
        # raise ours anyway so no concurrent window sits over the
        # centre if capture was lost. Pure `click` (pointer-targeted)
        # is the Wave-2-proven break/place path once captured.
        self.xdotool("windowraise", self.winid)
        self.xdotool("click", str(button))
        time.sleep(0.3)

    def select_grass(self):
        # Slot 5 = Grass Block (play.rs HOTBAR) so a place-back into the
        # original hole restores the original mesh exactly if it lands.
        self.key_tap("5", hold=0.2)
        self.log("selected slot 5 (Grass Block) for place-backs")

    # -- launch / window resolution ------------------------------------------
    def launch(self):
        binary = Path(self.args.binary)
        if not binary.is_absolute():
            binary = self.repo_root / binary
        if not binary.exists():
            raise RuntimeError(f"binary not found: {binary}")
        env = dict(os.environ)
        env["DISPLAY"] = env.get("DISPLAY") or ":0"
        env["CASCADE_STREAM_BUDGET"] = "1"
        env["CASCADE_FPS_LOG"] = "1"
        env["CASCADE_STREAM_JOBS"] = "1"
        env.pop("CASCADE_STREAM_WALK", None)
        self.log(f"launch {binary} DISPLAY={env['DISPLAY']} "
                 f"CASCADE_STREAM_BUDGET=1 CASCADE_FPS_LOG=1 "
                 f"CASCADE_STREAM_JOBS=1 (no walk) load={loadavg_label()}")
        self.proc = subprocess.Popen(
            [str(binary)], cwd=str(self.repo_root), env=env,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            bufsize=1,
        )
        self.log(f"child pid={self.proc.pid} (only this pid will ever "
                 "be signalled)")
        err_fh = open(self.outdir / "game.err", "w", buffering=1)
        out_fh = open(self.outdir / "game.out", "w", buffering=1)

        def reader(stream, fh, is_err):
            try:
                for line in stream:
                    fh.write(line)
                    fh.flush()
                    if is_err:
                        self.probe.feed(line.rstrip("\n"),
                                        time.monotonic() - self.start)
            except (OSError, ValueError):
                pass
            finally:
                try:
                    fh.close()
                except Exception:
                    pass

        threading.Thread(target=reader, args=(self.proc.stderr, err_fh, True),
                         daemon=True).start()
        threading.Thread(target=reader, args=(self.proc.stdout, out_fh, False),
                         daemon=True).start()
        if not self.wait_for(lambda: self.probe.atlas_seen, 60.0, "atlas"):
            raise Limit("LIMIT-WINDOW")  # launched but never initialised
        self.log("atlas built line seen")

    def resolve_window(self):
        before_ids = {w[0].lower() for w in self.before_windows}
        before_pids = {w[2] for w in self.before_windows}
        if self.proc.pid in before_pids:
            raise RuntimeError("child pid collides with pre-existing window "
                               "pid; refusing to touch any window")
        deadline = time.monotonic() + 30.0
        while time.monotonic() < deadline:
            wins = list_windows()
            mine = [w for w in wins if w[2] == self.proc.pid
                    and TITLE_SUBSTR in w[3]]
            if mine:
                self.winid = mine[0][0]
                self.win_w, self.win_h = window_geometry(self.winid)
                self.log(f"resolved OUR window winid={self.winid} "
                         f"pid={mine[0][2]} size={self.win_w}x{self.win_h} "
                         f"(pre-existing Cascade windows untouched: "
                         f"{[w for w in wins if TITLE_SUBSTR in w[3] and w[2] != self.proc.pid]})")
                return
            time.sleep(0.5)
        raise Limit("LIMIT-WINDOW")

    # -- phases ----------------------------------------------------------------
    def capture(self):
        if not self.win_w:
            self.win_w, self.win_h = window_geometry(self.winid)
        cx = (self.win_w or 1280) // 2
        cy = (self.win_h or 720) // 2
        self.activate_ours()
        time.sleep(0.5)
        pre = self.screenshot("00_precapture.png")
        pre_cross = crosshair_bright_frac(pre) if pre else None
        self.log(f"precapture crosshair bright frac={pre_cross} "
                 "(>=0.30 would mean already captured before our click)")
        for attempt in (1, 2, 3):
            # Re-activate immediately before clicking: with other
            # Cascade windows live (concurrent agents), a screenshot
            # delay is enough for another window to be raised over
            # ours and swallow the centre click meant for the overlay.
            self.activate_ours()
            if attempt < 3:
                # Wave-2-proven combined XTEST form.
                self.xdotool("mousemove", "--window", self.winid,
                             str(cx), str(cy), "click", "1")
            else:
                self.xdotool("mousemove", "--window", self.winid,
                             str(cx), str(cy))
                self.xdotool("click", "--window", self.winid, "1")
            time.sleep(2.5)
            post = self.screenshot(f"01_captured_a{attempt}.png")
            diff = centre_diff_frac(pre, post) if pre and post else None
            cross = crosshair_bright_frac(post) if post else None
            self.log(f"capture attempt {attempt}: centre diff vs "
                     f"precapture = {diff} crosshair bright={cross}")
            self.event("capture_attempt", attempt=attempt, centre_diff=diff,
                       crosshair_bright=cross)
            # Primary detector: white crosshair arms present (captured).
            # Centre-diff alone false-positives if another process walks
            # the player while the overlay stays. Fall back to diff only
            # when the PNG decoder cannot score the screenshot.
            accepted = (cross >= 0.30) if cross is not None else \
                (diff is None or diff > 0.02)
            if accepted:
                self.captured = True
                self.log("capture accepted (crosshair present; confirm "
                         "no overlay in screenshot)")
                # canonical name for operators
                if post and post.name != "01_captured.png":
                    shutil.copyfile(post, self.outdir / "01_captured.png")
                    self.screenshots.append("01_captured.png")
                return
            self.activate_ours()
        raise Limit("LIMIT-CAPTURE")

    def wait_settled(self):
        ok = self.wait_for(lambda: self.probe.settled_count() >= 1, 45.0,
                           "settled")
        if not ok:
            v = self.wait_stable_verts(timeout=15.0)
            self.log(f"WARN no cascade-stream-settled line within budget; "
                     f"proceeding on stable fps verts={v}")
            self.spawn_loaded = self.probe.latest_loaded()
            return v
        with self.probe.lock:
            s = self.probe.settled[0]  # FIRST settle = spawn settle
        self.spawn_loaded = s["loaded"]
        self.spawn_verts_desired = s["verts_desired"]
        self.log(f"first settled: loaded={s['loaded']} "
                 f"prepared={s['prepared']} "
                 f"vertices_desired={s['verts_desired']}")
        v = self.wait_stable_verts(timeout=15.0)
        self.log(f"spawn baseline vertices~={v} (settled "
                 f"vertices_desired={s['verts_desired']}) "
                 f"latest_loaded={self.probe.latest_loaded()}")
        self.screenshot("02_settled.png")
        # Interference guard: a clean spawn settle is loaded=49 around
        # chunk (0,0) with the player still at spawn. Anything else at
        # or before baseline means the player was moved in OUR window by
        # someone else (concurrent harness resolving windows by name,
        # or a user at the machine) -- timed-move choreography from
        # spawn would be meaningless. Abort honestly with evidence.
        if s["loaded"] != 49 or self.probe.latest_loaded() != 49:
            self.log("INTERFERENCE: spawn settle/baseline loaded != 49; "
                     "player was moved externally before control phase "
                     "(see HUD pos/yaw in screenshots)")
            self.event("interference", first_settled_loaded=s["loaded"],
                       latest_loaded=self.probe.latest_loaded())
            raise Limit("LIMIT-INTERFERENCE")
        return v

    def do_break(self, label):
        """One LMB break; returns dict with verts delta evidence."""
        before = self.probe.latest_verts()
        aim_shot = self.screenshots[-1] if self.screenshots else None
        t_click = time.monotonic() - self.start
        self.click(1)
        self.log(f"[{label}] LMB break clicked (verts_before={before})")
        after = self.wait_verts_change(before, timeout=7.0)
        time.sleep(0.4)
        shot = self.screenshot(f"{label}_postbreak.png")
        diff = None
        if aim_shot and shot:
            diff = centre_diff_frac(self.outdir / aim_shot, shot)
        rec = {"verts_before": before, "verts_after": after,
               "delta": (after - before) if (after is not None and before is not None) else None,
               "effect": after is not None and after != before,
               "centre_diff_vs_aim": diff, "screenshot": shot.name if shot else None,
               "aim_screenshot": aim_shot, "t": round(t_click, 2)}
        pend = self.probe.latest_pending()
        rec["pending_after"] = pend
        self.event("break", label=label, **{k: rec[k] for k in
                                            ("verts_before", "verts_after", "delta", "effect")})
        self.log(f"[{label}] break verts {before} -> {after} "
                 f"effect={rec['effect']} centre_diff={diff} "
                 f"pending_latest={pend}")
        return rec

    def do_place_attempts(self, label, break_rec, max_attempts, up_step_px):
        """RMB place sweep; stops at first verts change."""
        attempts = []
        baseline = break_rec["verts_before"]
        for j in range(max_attempts):
            self.check_deadline()
            before = self.probe.latest_verts()
            prev_shot = break_rec["screenshot"] if j == 0 else \
                (attempts[-1]["screenshot"] if attempts else None)
            self.click(3)
            self.log(f"[{label}] RMB place attempt {j + 1} clicked "
                     f"(verts_before={before})")
            after = self.wait_verts_change(before, timeout=6.0)
            time.sleep(0.4)
            shot = self.screenshot(f"{label}_postplace{j + 1}.png")
            diff = None
            if prev_shot and shot:
                diff = centre_diff_frac(self.outdir / prev_shot, shot)
            rec = {"verts_before": before, "verts_after": after,
                   "delta": (after - before) if (after is not None and before is not None) else None,
                   "effect": after is not None and after != before,
                   "exact_restore": after is not None and after == baseline,
                   "centre_diff": diff,
                   "screenshot": shot.name if shot else None}
            attempts.append(rec)
            self.event("place", label=label, attempt=j + 1,
                       verts_before=before, verts_after=after,
                       exact_restore=rec["exact_restore"])
            self.log(f"[{label}] place{j + 1} verts {before} -> {after} "
                     f"effect={rec['effect']} exact_restore={rec['exact_restore']} "
                     f"centre_diff={diff}")
            if rec["effect"]:
                return attempts
            if j + 1 < max_attempts:
                self.rel_move(0, -up_step_px)
                self.log(f"[{label}] aimed up {-up_step_px}px "
                         f"(pitch est {self.pitch_est_deg():.1f}deg)")
                time.sleep(0.3)
        return attempts

    def phase_control(self, v0):
        self.log("--- CONTROL at spawn (break + place, probe verts) ---")
        self.select_grass()
        self.pitch_to(79.0)  # proven Wave-2 recipe: 300px @f=2 -> 79.1deg HUD
        self.screenshot("03_control_aim.png")
        time.sleep(0.5)
        base = self.wait_stable_verts(timeout=10.0)
        if base is not None:
            v0 = base
        self.log(f"control baseline verts={v0}")
        rec = self.do_break("control")
        self.control["break"] = rec
        self.control["baseline_verts"] = v0
        if not rec["effect"]:
            self.log("CONTROL break not effected; place phase skipped "
                     "(border phase still attempted)")
            return
        attempts = self.do_place_attempts("control", rec, max_attempts=4,
                                          up_step_px=70)
        self.control["place_attempts"] = attempts
        # level the pitch again for the border phase (pixel-symmetric)
        self.pitch_to(0.0)
        self.screenshot("04_control_done.png")

    def phase_border(self, v_spawn):
        edge = self.args.edge
        axis_key = "a" if edge == "east" else "w"
        axis_name = "x" if edge == "east" else "z"
        self.log(f"--- BORDER ({edge} edge, local {axis_name}=15) ---")
        self.log("level pitch, toggle fly (F), rise, timed axis move")
        self.pitch_to(0.0)
        self.key_tap("f", hold=0.3)
        time.sleep(0.5)
        self.key_hold("space", 0.30)  # fly-up, clears surface bumps
        self.screenshot("05_border_fly.png")
        # Initial timed move toward the edge column, staying in spawn chunk:
        # spawn axis 8.5 -> ~14.0, then ~1-block taps between attempts.
        self.key_hold(axis_key, self.args.axis_initial_hold)
        self.screenshot("06_border_positioned.png")
        self.pitch_to(78.0)
        self.screenshot("b0_aim.png")
        time.sleep(0.5)

        max_attempts = self.args.border_attempts
        for k in range(max_attempts):
            self.check_deadline()
            est_axis = self.est_x if edge == "east" else self.est_z
            loaded = self.probe.latest_loaded()
            if loaded is not None and self.spawn_loaded is not None \
                    and loaded != self.spawn_loaded:
                self.log(f"loaded_chunks changed {self.spawn_loaded} -> "
                         f"{loaded} (player chunk crossed or external "
                         "interference); vertices baseline confounded, "
                         "stopping border attempts")
                break
            if est_axis >= 17.5:
                self.log(f"estimated {axis_name}={est_axis:.1f} well past "
                         "edge column; stopping (see HUD screenshots)")
                break
            label = f"b{k}"
            if k > 0:
                if edge == "south":
                    # W at steep pitch would dive; re-level, tap, re-pitch.
                    self.pitch_to(0.0)
                self.key_hold(axis_key, self.args.axis_tap_hold)
                est_axis = self.est_x if edge == "east" else self.est_z
                if edge == "south":
                    self.pitch_to(78.0)
                self.screenshot(f"{label}_aim.png")
                time.sleep(0.4)
            rec = self.do_break(label)
            att = {"attempt": k, "est_axis": est_axis, "edge": edge,
                   "break": rec, "place_attempts": [],
                   "in_edge_column_est": 15.0 <= est_axis < 16.0}
            if rec["effect"]:
                attempts = self.do_place_attempts(label, rec, max_attempts=3,
                                                  up_step_px=50)
                att["place_attempts"] = attempts
            # Confound check: a genuine single-block edit changes
            # vertices by a small delta (observed <=48) with the
            # prepared set unchanged. A chunk-cross streams a whole
            # new column (~+64k verts, loaded 49->56) during the wait;
            # such an attempt proves nothing about the click. Mark it
            # confounded so it can never become a PASS candidate
            # (run i2live4 b1 was exactly this failure mode).
            loaded_now = self.probe.latest_loaded()
            att["loaded_at_attempt_end"] = loaded_now
            delta = rec.get("delta")
            att["confounded"] = bool(
                (loaded_now is not None and self.spawn_loaded is not None
                 and loaded_now != self.spawn_loaded)
                or (delta is not None and abs(delta) > 1000))
            if att["confounded"]:
                self.log(f"attempt {k} CONFOUNDED (loaded "
                         f"{self.spawn_loaded}->{loaded_now}, break delta "
                         f"{delta}); not countable as border evidence")
            self.border_attempts.append(att)
            if att["in_edge_column_est"] and rec["effect"] \
                    and not att["confounded"]:
                self.log(f"border candidate reached at attempt {k} "
                         f"(est {axis_name}={est_axis:.1f}); stopping taps")
                break
            if att["confounded"]:
                break
            if rec["effect"] and not att["in_edge_column_est"]:
                self.log(f"attempt {k} effected a break at est "
                         f"{axis_name}={est_axis:.1f} (not edge column); "
                         "tapping onward")
            # Restore steep pitch for any next attempt (after the
            # attempt record is safely appended, so a deadline abort
            # here cannot lose it).
            if att["place_attempts"] and any(
                    a["effect"] for a in att["place_attempts"]):
                self.pitch_to(78.0)
        self.screenshot("07_border_done.png")

    # -- verdict ---------------------------------------------------------------
    def compose_verdict(self):
        if self.verdict:
            return self.verdict, self.verdict_info
        ctl_break = bool(self.control.get("break")
                         and self.control["break"]["effect"])
        ctl_place = any(a["effect"]
                        for a in self.control.get("place_attempts", []))
        cand = [a for a in self.border_attempts
                if a["in_edge_column_est"] and a["break"]["effect"]
                and not a.get("confounded")]
        cand_place = [a for a in cand
                      if any(p["effect"] for p in a["place_attempts"])]
        broke_any = [a for a in self.border_attempts if a["break"]["effect"]]
        if not ctl_break:
            self.verdict = "LIMIT-CONTROL"
        elif cand_place:
            self.verdict = "PASS-border-exercised"
        elif cand:
            self.verdict = "LIMIT-PLACE"
        elif broke_any:
            self.verdict = "LIMIT-REACH"
        else:
            self.verdict = "LIMIT-REACH"
        info = {
            "control_break_effect": ctl_break,
            "control_place_effect": ctl_place,
            "border_break_attempts": len(broke_any),
            "border_edge_column_candidates": len(cand),
            "border_edge_column_with_place": len(cand_place),
            "border_confounded_attempts": sum(
                1 for a in self.border_attempts if a.get("confounded")),
        }
        self.verdict_info = info
        return self.verdict, info

    # -- cleanup ---------------------------------------------------------------
    def cleanup(self):
        try:
            for key in sorted(self.held_keys):
                self.xdotool("keyup", "--window", self.winid or "", key)
            self.held_keys.clear()
            if self.proc is not None and self.proc.poll() is None:
                if self.captured and self.winid:
                    self.key_tap("Escape", hold=0.2)
                    time.sleep(0.8)
                    self.screenshot("99_released.png")
                self.log(f"terminating ONLY our child pid={self.proc.pid}")
                self.proc.terminate()
                try:
                    self.proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    self.proc.kill()
                    self.proc.wait(timeout=5)
                self.log(f"child exited rc={self.proc.returncode}")
        except Exception as exc:
            self.log(f"WARN cleanup: {exc!r}")
        finally:
            try:
                self.steps_fh.close()
            except Exception:
                pass

    # -- driver ------------------------------------------------------------------
    def run(self):
        v_spawn = None
        self.load_before = loadavg_label()
        try:
            self.before_windows = list_windows()
            self.log(f"window state BEFORE: {self.before_windows} "
                     f"load={loadavg_label()}")
            self.event("windows_before",
                       windows=[list(w) for w in self.before_windows],
                       load=loadavg_label())
            self.launch()
            self.resolve_window()
            self.capture()
            v_spawn = self.wait_settled()
            self.phase_control(v_spawn)
            self.phase_border(v_spawn)
        except Limit as exc:
            self.verdict = str(exc)
            self.log(f"run aborted: {self.verdict}")
        except Exception as exc:
            self.verdict = f"ERROR-{type(exc).__name__}"
            self.log(f"ERROR {exc!r}")
        finally:
            # compose before cleanup screenshot naming is finalised
            if self.verdict is None:
                verdict, _info = self.compose_verdict()
            else:
                verdict = self.verdict
            after_windows = list_windows()
            self.log(f"window state AFTER: {after_windows} "
                     f"load={loadavg_label()}")
            self.cleanup()
        return verdict, after_windows


# ---------------------------------------------------------------------------
# main
# ---------------------------------------------------------------------------

def main(argv=None):
    p = argparse.ArgumentParser(
        description="Border break/place click test (Wave 3 I2). Launches "
                    "the release cascade binary, captures only its own "
                    "window (pid-resolved, never touching other windows), "
                    "verifies spawn control break/place and a chunk-border "
                    "break/place solely via cascade probe vertices deltas "
                    "plus screenshots. See module docstring for verdicts, "
                    "exit codes, geometry and honesty limits.")
    p.add_argument("--binary", default="target/release/cascade",
                   help="game binary (default: repo target/release/cascade)")
    p.add_argument("--label", default=None,
                   help="output subdir label under /tmp/opencode/w3border/ "
                        "(default: run-<UTC timestamp>)")
    p.add_argument("--out-dir", default=None,
                   help="output dir override (default: "
                        "/tmp/opencode/w3border/<label>)")
    p.add_argument("--timeout", type=float, default=180.0,
                   help="global deadline seconds (default 180)")
    p.add_argument("--edge", choices=["east", "south"], default="east",
                   help="border axis: east = x&15==15 via A-strafe facing "
                        "south (default); south = z&15==15 via W")
    p.add_argument("--mouse-factor", type=float, default=2.0,
                   help="synthetic relative-move delivery factor vs sent "
                        "pixels (host-measured ~2.0, Wave-2 T2 p2b HUD)")
    p.add_argument("--fly-speed", type=float, default=11.0,
                   help="nominal fly speed blocks/s for position estimates "
                        "(0.55 blocks/tick * 20 ticks/s)")
    p.add_argument("--axis-initial-hold", type=float, default=0.50,
                   help="first timed axis-key hold seconds toward the edge")
    p.add_argument("--axis-tap-hold", type=float, default=0.11,
                   help="axis-key tap seconds between border attempts "
                        "(~1 block nominal)")
    p.add_argument("--border-attempts", type=int, default=5,
                   help="max border break attempts (default 5, spec <=6 "
                        "aim attempts/edit)")
    args = p.parse_args(argv)

    repo_root = Path(__file__).resolve().parents[1]
    label = args.label or ("run-" + datetime.now(timezone.utc)
                           .strftime("%Y%m%d-%H%M%S"))
    outdir = Path(args.out_dir) if args.out_dir else \
        Path("/tmp/opencode/w3border") / label
    outdir.mkdir(parents=True, exist_ok=True)

    for tool in ("xdotool", "wmctrl", "xwininfo", "import"):
        if not shutil.which(tool):
            print(f"ERROR required tool missing from PATH: {tool}",
                  file=sys.stderr)
            return 1

    binary = Path(args.binary)
    if not binary.is_absolute():
        binary = repo_root / binary
    bin_info = {}
    if binary.exists():
        st = binary.stat()
        bin_info = {
            "binary": str(binary), "size": st.st_size,
            "mtime": datetime.fromtimestamp(st.st_mtime, timezone.utc).isoformat(),
            "sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        }
        play_rs = repo_root / "crates/mc189-game/src/play.rs"
        if play_rs.exists():
            bin_info["play_rs_mtime"] = datetime.fromtimestamp(
                play_rs.stat().st_mtime, timezone.utc).isoformat()
            bin_info["binary_stale_vs_play_rs"] = \
                st.st_mtime < play_rs.stat().st_mtime

    harness = BorderClickTest(args, repo_root, outdir)
    harness.log(f"border_click_test label={label} out={outdir} "
                f"timeout={args.timeout}s edge={args.edge} "
                f"mouse_factor={args.mouse_factor} "
                f"load={loadavg_label()} binary={bin_info}")
    if bin_info.get("binary_stale_vs_play_rs"):
        harness.log("WARN binary older than play.rs -- rebuild release "
                    "before trusting this run (cargo build -p mc189-game "
                    "--release --offline -j 2, TMPDIR set)")

    verdict, after_windows = harness.run()
    exit_code = 0 if verdict.startswith("PASS-") else \
        (2 if verdict.startswith("LIMIT-") else 1)

    _v, info = harness.compose_verdict() if verdict.startswith("PASS-") \
        or verdict.startswith("LIMIT-") else (verdict, {})
    summary = {
        "verdict": verdict,
        "exit_code": exit_code,
        "label": label,
        "out_dir": str(outdir),
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "duration_s": round(time.monotonic() - harness.start, 1),
        "args": {k: v for k, v in vars(args).items()},
        "binary": bin_info,
        "load_before": getattr(harness, "load_before", None),
        "windows_before": [list(w) for w in harness.before_windows],
        "windows_after": [list(w) for w in after_windows],
        "our_pid": harness.proc.pid if harness.proc else None,
        "our_winid": harness.winid,
        "captured": harness.captured,
        "spawn_loaded": harness.spawn_loaded,
        "spawn_verts_desired": harness.spawn_verts_desired,
        "control": harness.control,
        "border_attempts": harness.border_attempts,
        "border_info": info,
        "events": harness.events,
        "screenshots": harness.screenshots,
        "probe_counts": {
            "fps_windows": len(harness.probe.fps),
            "stream_windows": len(harness.probe.stream),
            "settled_lines": len(harness.probe.settled),
        },
        "settled_lines": list(harness.probe.settled),
        "notes": [
            "Neighbour-chunk attribution is structural (reprepare_block, "
            "play.rs); the probe proves the vertices effect only.",
            "Tool positions are nominal timed-move estimates; the HUD "
            "pos: line in the saved screenshots is the authoritative "
            "position evidence -- confirm pos x in [15,16) (east) at the "
            "border aim/break screenshots before claiming border success.",
            "Pre-existing Cascade windows (windows_before) were never "
            "activated, clicked, or signalled.",
        ],
    }
    (outdir / "summary.json").write_text(json.dumps(summary, indent=2,
                                                    default=str))
    print(f"\nVERDICT: {verdict}")
    print(f"evidence dir: {outdir}")
    print(f"screenshots ({len(harness.screenshots)}): "
          + ", ".join(harness.screenshots))
    if verdict.startswith("PASS-"):
        print("caveat: border attribution by timed-move estimate + HUD "
              "pos in screenshots (operator confirm); neighbour reprepare "
              "is structural per reprepare_block (play.rs).")
    return exit_code


if __name__ == "__main__":
    sys.exit(main())
