#!/usr/bin/env python3
"""Pose-shot harness (Wave 6 spec §11.2, I8): per-shot own-process
launches of the release game binary with the §3.6 pose-shot envs,
capturing the game's own window to
/tmp/opencode/pose-shots/<kind>_<age>_<pose>_yaw<deg>.png.

Method (fps_harness precedent, tools/fps_harness.py): each shot is
spawned in its own session/process group; stderr is drained by a
reader thread; the harness waits for the ready line
`cascade-pose-shot: ready kind=.. pose=.. yaw=..` (spec §10.3),
then sleeps `--present-delay` (default 1.6 s; Wave-7 spec §8 I5,
from the Wave-6 T2 measurement: the ready line is printed in
`PlayApp::new()` before the first present, so a ready-matched
capture can race the first frame on a contended display — W6-T2
measured ≥19/55 defective stock captures that a 1.5 s delay
runner fixed to 55/55), resolves the window ONLY by pid match
(window pid == our child pid; foreign windows are never touched,
activated or signalled), captures that one window with ImageMagick
`import -window`, then awaits the game's natural exit
(CASCADE_POSE_SHOT_EXIT_TICKS). Cleanup signals ONLY our child's
process group (pgid == child pid verified before any killpg),
TERM then KILL.

Frozen shot set (spec §11.2): 15 kinds adult/idle/yaw{0,90} (30);
babies pig/sheep/cow/mooshroom/chicken/rabbit/horse idle/yaw90 (7);
walk pig/cow/horse/wolf yaw90 (4); graze sheep/horse/rabbit yaw90
(3); sit wolf/ocelot yaw90 (2); bat hang+fly yaw90 (2); squid swim
yaw90 (1); cow+mooshroom extra adult/idle yaw{45,180,270} (6).
Total 55 (the spec text says "approx 47"; the enumerated list is
normative and sums to 55).

Status note: the §3.6 envs are LANDED in play.rs (I7, Wave-6
Batch C, spec §10.3/§13; `CASCADE_POSE_SHOT`/`CASCADE_POSE`/
`CASCADE_POSE_YAW_DEG`/`CASCADE_POSE_SHOT_EXIT_TICKS` parsed in
`PlayApp::new()`, ready line printed there). Live shots against a
stale (pre-I7) binary fail with NO-READY-LINE. `--self-test`
exercises the full pure surface (shot set, env construction,
filenames, ready-line parsing, present-delay) without a binary
or display.

Kind tokens below are the harness-side spelling of the spec §3.6
"<kind>:<adult|baby>" values (lowercase; multiword kinds in
snake_case: skeleton_horse, zombie_horse). If I7's parser picks a
different spelling for a kind, that shot reports NO-READY-LINE and
the token is a one-line fix in KINDS.

Exit codes: 0 all shots OK; 1 some shot FAIL/BLOCKED/TIMEOUT;
2 BLOCKED (no display, or a required X tool missing — the §11.3b
Rust-extent fallback is then the arbiter path, labelled as such);
3 ERROR (binary missing/not executable, usage errors).
"""

import argparse
import os
import re
import shutil
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path

# 15 lowercase kind tokens (§3.6), spawn-id order of AnimalKind::all()
# (animals.rs) with multiword kinds in snake_case.
KINDS = [
    "bat", "pig", "sheep", "cow", "chicken", "squid", "wolf",
    "mooshroom", "ocelot", "horse", "donkey", "mule",
    "skeleton_horse", "zombie_horse", "rabbit",
]
AGES = ("adult", "baby")
POSES = ("idle", "walk", "graze", "sit", "hang", "fly", "swim")

READY_RE = re.compile(
    r"cascade-pose-shot:\s+ready\s+kind=(\S+)\s+pose=(\S+)\s+yaw=(\S+)")
FILENAME_RE = re.compile(
    r"^(?P<kind>[a-z_]+)_(?P<age>adult|baby)_(?P<pose>[a-z]+)"
    r"_yaw(?P<yaw>[0-9]+(?:\.[0-9]+)?)\.png$")

# Frozen §11.2 set fragments (kind lists per pose/age).
BABY_IDLE_YAW90 = ("pig", "sheep", "cow", "mooshroom", "chicken",
                   "rabbit", "horse")
WALK_YAW90 = ("pig", "cow", "horse", "wolf")
GRAZE_YAW90 = ("sheep", "horse", "rabbit")
SIT_YAW90 = ("wolf", "ocelot")
EXTRA_YAWS = (45.0, 180.0, 270.0)  # cow + mooshroom, adult/idle

REQUIRED_TOOLS = ("xwininfo", "wmctrl", "import")

# Post-ready present delay (Wave-7 spec §8 I5; W6-T2 measured): the
# ready line precedes the first present on a contended display, so
# the harness settles this long after the ready-match before
# resolving/capturing the window.
DEFAULT_PRESENT_DELAY = 1.6


class Shot:
    __slots__ = ("kind", "age", "pose", "yaw")

    def __init__(self, kind, age, pose, yaw):
        self.kind = kind
        self.age = age
        self.pose = pose
        self.yaw = float(yaw)

    def key(self):
        return (self.kind, self.age, self.pose, self.yaw)

    def __repr__(self):
        return f"Shot({self.kind}:{self.age} {self.pose} yaw={self.yaw:g})"


def validate_kind(kind):
    return kind in KINDS


def format_yaw(yaw):
    """Canonical yaw token: integral values without a decimal point."""
    y = float(yaw)
    if y == int(y):
        return str(int(y))
    return "%g" % y


def shot_filename(shot):
    return (f"{shot.kind}_{shot.age}_{shot.pose}"
            f"_yaw{format_yaw(shot.yaw)}.png")


def build_shot_set(only=None):
    """The frozen §11.2 shot set (55 shots), optionally filtered to
    the given kind tokens."""
    shots = []

    def add(kind, age, pose, yaw):
        if only is not None and kind not in only:
            return
        shots.append(Shot(kind, age, pose, yaw))

    for kind in KINDS:  # 15 kinds adult/idle/yaw{0,90}
        for yaw in (0.0, 90.0):
            add(kind, "adult", "idle", yaw)
    for kind in BABY_IDLE_YAW90:
        add(kind, "baby", "idle", 90.0)
    for kind in WALK_YAW90:
        add(kind, "adult", "walk", 90.0)
    for kind in GRAZE_YAW90:
        add(kind, "adult", "graze", 90.0)
    for kind in SIT_YAW90:
        add(kind, "adult", "sit", 90.0)
    for pose in ("hang", "fly"):
        add("bat", "adult", pose, 90.0)
    add("squid", "adult", "swim", 90.0)
    for kind in ("cow", "mooshroom"):
        for yaw in EXTRA_YAWS:
            add(kind, "adult", "idle", yaw)
    return shots


def shot_env(base_env, display, shot, exit_ticks):
    """Child env for one shot: parent env minus any inherited
    CASCADE_POSE* leakage, plus the exact §3.6 envs for this shot."""
    env = dict(base_env)
    for key in list(env):
        if key.startswith("CASCADE_POSE"):
            del env[key]
    env["DISPLAY"] = display
    env["CASCADE_POSE_SHOT"] = f"{shot.kind}:{shot.age}"
    env["CASCADE_POSE"] = shot.pose
    env["CASCADE_POSE_YAW_DEG"] = format_yaw(shot.yaw)
    env["CASCADE_POSE_SHOT_EXIT_TICKS"] = str(int(exit_ticks))
    env.setdefault("TMPDIR", "/home/ltsber/.cache/mc189-tmp")
    return env


def parse_ready_line(text):
    """Parse a `cascade-pose-shot: ready kind=.. pose=.. yaw=..`
    line into (kind, pose, yaw_float), or None."""
    m = READY_RE.search(text or "")
    if not m:
        return None
    try:
        yaw = float(m.group(3))
    except ValueError:
        return None
    return (m.group(1), m.group(2), yaw)


def ready_matches(parsed, shot):
    if parsed is None:
        return False
    kind, pose, yaw = parsed
    return (kind == shot.kind and pose == shot.pose
            and abs(yaw - shot.yaw) < 1e-6)


def run_cmd(cmd, env, timeout_s):
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True,
                              timeout=timeout_s, env=env)
        return {"cmd": " ".join(cmd), "ok": proc.returncode == 0,
                "returncode": proc.returncode,
                "stdout": proc.stdout, "stderr": proc.stderr}
    except subprocess.TimeoutExpired:
        return {"cmd": " ".join(cmd), "ok": False, "returncode": None,
                "stdout": "", "stderr": "timeout"}
    except OSError as exc:
        return {"cmd": " ".join(cmd), "ok": False, "returncode": None,
                "stdout": "", "stderr": str(exc)}


def parse_wmctrl_lp(text):
    wins = []
    for line in (text or "").splitlines():
        parts = line.split(None, 4)
        if len(parts) < 5:
            continue
        try:
            winid = parts[0]
            pid = int(parts[2])
        except (ValueError, IndexError):
            continue
        if not re.match(r"^0x[0-9a-fA-F]+$", winid):
            continue
        wins.append({"winid": winid.lower(), "pid": pid,
                     "title": parts[4].strip()})
    return wins


def resolve_own_winid(env, pid):
    """Our child's window by pid match only. Returns (winid, detail)
    where winid is None when unresolvable/ambiguous."""
    rec = run_cmd(["wmctrl", "-l", "-p"], env, 5.0)
    if not rec["ok"]:
        return None, f"wmctrl -l -p failed rc={rec['returncode']}"
    cands = sorted({w["winid"] for w in parse_wmctrl_lp(rec["stdout"])
                    if w["pid"] == pid})
    if len(cands) == 1:
        return cands[0], "pid-match"
    if len(cands) > 1:
        return None, f"ambiguous: {len(cands)} windows carry child pid {pid}: {cands}"
    return None, f"no window with pid {pid} yet"


def reader_thread(stream, records, lock, t0):
    try:
        for raw in iter(stream.readline, b""):
            text = raw.decode(errors="replace").rstrip("\r\n")
            with lock:
                records.append({"t_rel_s": round(time.monotonic() - t0, 3),
                                "text": text})
    except (OSError, ValueError):
        pass
    finally:
        try:
            stream.close()
        except Exception:
            pass


def terminate_our_group(proc, grace_s):
    result = {"action": None, "exit_code_after": None}
    if proc.poll() is not None:
        result["action"] = "already_exited"
        result["exit_code_after"] = proc.returncode
        return result
    try:
        pgid = os.getpgid(proc.pid)
    except OSError as exc:
        result["action"] = f"getpgid_failed:{exc}"
        return result
    result["pgid"] = pgid
    try:
        if pgid == proc.pid:
            os.killpg(pgid, signal.SIGTERM)
            result["action"] = "sigterm_to_own_pgid"
        else:
            os.kill(proc.pid, signal.SIGTERM)
            result["action"] = "sigterm_to_own_pid_only_pgid_mismatch_refused_killpg"
    except ProcessLookupError:
        result["action"] = "already_gone_at_term"
    try:
        proc.wait(timeout=grace_s)
        result["exit_code_after"] = proc.returncode
        return result
    except subprocess.TimeoutExpired:
        pass
    try:
        if pgid == proc.pid:
            os.killpg(pgid, signal.SIGKILL)
            result["action"] += "+sigkill_to_own_pgid"
        else:
            os.kill(proc.pid, signal.SIGKILL)
            result["action"] += "+sigkill_to_own_pid_only_pgid_mismatch_refused_killpg"
    except ProcessLookupError:
        pass
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        result["action"] += "+wait_timed_out"
    result["exit_code_after"] = proc.returncode
    return result


def present_delay_sleep(proc, delay_s, deadline):
    """Settle sleep after the ready-match (Wave-7 §8 I5): sleep
    `delay_s` in 0.1 s slices, stopping early if the child exits
    or the overall deadline passes. Returns seconds actually
    slept (monotonic). A delay <= 0 is a no-op (returns 0.0)."""
    if delay_s <= 0:
        return 0.0
    start = time.monotonic()
    end = min(start + delay_s, deadline)
    while time.monotonic() < end:
        if proc is not None and proc.poll() is not None:
            break
        time.sleep(min(0.1, end - time.monotonic()))
    return time.monotonic() - start


def take_shot(binary, repo_root, display, shot, out_path, args):
    """One shot: launch own-process, wait ready line, capture own
    window, await exit. Returns a result dict."""
    fname = shot_filename(shot)
    result = {"shot": fname, "kind": shot.kind, "age": shot.age,
              "pose": shot.pose, "yaw": shot.yaw, "status": None,
              "detail": "", "winid": None, "winid_method": None,
              "ready_line": None, "exit": None, "file": str(out_path)}
    env = shot_env(os.environ, display, shot, args.exit_ticks)
    records = []
    lock = threading.Lock()
    t0 = time.monotonic()
    deadline = t0 + args.timeout
    proc = None
    threads = []
    try:
        try:
            proc = subprocess.Popen(
                [str(binary)], stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                cwd=str(repo_root), env=env, start_new_session=True)
        except OSError as exc:
            result["status"] = "ERROR"
            result["detail"] = f"launch failed: {exc}"
            return result
        result["child_pid"] = proc.pid
        for stream in (proc.stderr, proc.stdout):
            th = threading.Thread(target=reader_thread,
                                  args=(stream, records, lock, t0),
                                  daemon=True)
            th.start()
            threads.append(th)

        # Phase 1: wait for the ready line (spec §10.3).
        ready = None
        lines = []
        while time.monotonic() < min(deadline, t0 + args.ready_timeout):
            with lock:
                lines = [r["text"] for r in records]
            for line in lines:
                parsed = parse_ready_line(line)
                if parsed is not None:
                    ready = (parsed, line)
                    break
            if ready is not None or proc.poll() is not None:
                break
            time.sleep(0.1)
        if ready is None:
            result["status"] = ("NO-READY-LINE"
                                if proc.poll() is None else
                                "EXITED-BEFORE-READY")
            result["detail"] = (
                "no cascade-pose-shot ready line within "
                f"{args.ready_timeout:g}s (child exit={proc.poll()}); "
                "§3.6 envs are landed in play.rs since W6 I7 — check "
                "the binary is current and the kind token matches "
                "play.rs POSE_KIND_TOKENS")
            result["tail"] = lines[-5:]
            return result
        parsed, line = ready
        result["ready_line"] = line
        if not ready_matches(parsed, shot):
            result["status"] = "READY-MISMATCH"
            result["detail"] = (f"ready line {line!r} does not match "
                                f"requested {shot!r}")
            return result

        # Phase 1b: present-delay settle (Wave-7 §8 I5) — the ready
        # line precedes the first present on a contended display;
        # sleep before the winid phase so `import -window` sees our
        # child's own presented frame, not whatever was on screen.
        slept = present_delay_sleep(proc, args.present_delay, deadline)
        result["present_delay_requested_s"] = args.present_delay
        result["present_delay_s"] = round(slept, 3)

        # Phase 2: resolve our window by pid only, then capture it.
        winid = None
        method = None
        detail = "child exited before winid resolution"
        win_deadline = min(deadline, time.monotonic() + args.winid_timeout)
        while time.monotonic() < win_deadline and proc.poll() is None:
            winid, detail = resolve_own_winid(env, proc.pid)
            if winid is not None:
                method = "pid-match"
                break
            if "ambiguous" in detail:
                break
            time.sleep(0.4)
        result["winid"] = winid
        result["winid_method"] = method
        if winid is None:
            result["status"] = "BLOCKED-INDISTINGUISHABLE"
            result["detail"] = f"own window not resolvable: {detail}"
            return result
        cap = run_cmd(["import", "-window", winid, str(out_path)],
                      env, 15.0)
        if not cap["ok"]:
            result["status"] = "CAPTURE-FAILED"
            result["detail"] = f"import -window {winid} rc={cap['returncode']} {cap['stderr'][:200]!r}"
            return result
        try:
            magic = out_path.read_bytes()[:8]
        except OSError as exc:
            result["status"] = "CAPTURE-FAILED"
            result["detail"] = f"cannot read capture {out_path}: {exc}"
            return result
        if magic != b"\x89PNG\r\n\x1a\n":
            result["status"] = "CAPTURE-FAILED"
            result["detail"] = f"capture {out_path} is not a PNG (magic={magic!r})"
            return result
        result["status"] = "OK"
        result["detail"] = (f"captured own winid {winid} ({method}); "
                            f"present-delay slept {result['present_delay_s']:g}s "
                            f"of {args.present_delay:g}s requested")

        # Phase 3: await the game's natural exit (EXIT_TICKS).
        while proc.poll() is None and time.monotonic() < deadline:
            time.sleep(0.2)
        if proc.poll() is None:
            result["detail"] += "; still running at timeout, terminating own group"
        result["exit"] = "natural" if proc.poll() is not None else "terminated"
        return result
    finally:
        if proc is not None:
            result["cleanup"] = terminate_our_group(proc, args.kill_grace)
            for th in threads:
                th.join(timeout=5.0)


def run_self_test():
    failures = []

    def check(label, cond, extra=""):
        print(f"{'PASS' if cond else 'FAIL'}  {label}"
              + (f"  ({extra})" if extra and not cond else ""))
        if not cond:
            failures.append(label)

    shots = build_shot_set()
    check("shot set size == 55 (§11.2 enumerated list)", len(shots) == 55,
          f"got {len(shots)}")
    keys = [s.key() for s in shots]
    check("shot set has no duplicates", len(set(keys)) == len(keys))
    check("all 15 kinds present as adult/idle",
          all(any(s.kind == k and s.age == "adult" and s.pose == "idle"
                  for s in shots) for k in KINDS))
    check("kind tokens are the frozen 15", len(KINDS) == 15
          and len(set(KINDS)) == 15)
    for required in ("pig_adult_idle_yaw0.png",
                     "pig_adult_idle_yaw90.png",
                     "mooshroom_baby_idle_yaw90.png",
                     "horse_baby_idle_yaw90.png",
                     "squid_adult_swim_yaw90.png",
                     "bat_adult_fly_yaw90.png",
                     "bat_adult_hang_yaw90.png",
                     "wolf_adult_sit_yaw90.png",
                     "ocelot_adult_sit_yaw90.png",
                     "sheep_adult_graze_yaw90.png",
                     "pig_adult_walk_yaw90.png",
                     "cow_adult_idle_yaw45.png",
                     "cow_adult_idle_yaw180.png",
                     "mooshroom_adult_idle_yaw270.png",
                     "skeleton_horse_adult_idle_yaw90.png",
                     "zombie_horse_adult_idle_yaw90.png"):
        check(f"shot set contains {required}",
              required in {shot_filename(s) for s in shots})
    for s in shots:
        m = FILENAME_RE.match(shot_filename(s))
        if not m or m.group("kind") != s.kind or m.group("age") != s.age \
                or m.group("pose") != s.pose \
                or abs(float(m.group("yaw")) - s.yaw) > 1e-9:
            check(f"filename round-trips for {s!r}", False,
                  shot_filename(s))
            break
    else:
        check("every filename round-trips kind/age/pose/yaw", True)
    only = build_shot_set(only={"pig"})
    check("--only filter keeps pig shots only",
          only and all(s.kind == "pig" for s in only)
          and len(only) == 4,
          f"got {len(only)} pig shots (expect 2 adult idle + baby idle + walk)")
    check("unknown kind rejected", not validate_kind("dragon")
          and not validate_kind("SkeletonHorse")
          and validate_kind("skeleton_horse"))

    env = shot_env({"CASCADE_POSE_SHOT": "stale:stale", "PATH": "/usr/bin"},
                   ":0", Shot("mooshroom", "baby", "idle", 90.0), 400)
    check("env CASCADE_POSE_SHOT exact",
          env.get("CASCADE_POSE_SHOT") == "mooshroom:baby")
    check("env CASCADE_POSE exact", env.get("CASCADE_POSE") == "idle")
    check("env CASCADE_POSE_YAW_DEG exact",
          env.get("CASCADE_POSE_YAW_DEG") == "90")
    check("env CASCADE_POSE_SHOT_EXIT_TICKS exact",
          env.get("CASCADE_POSE_SHOT_EXIT_TICKS") == "400")
    check("env does not leak inherited CASCADE_POSE stale value",
          env.get("CASCADE_POSE_SHOT") != "stale:stale")

    parsed = parse_ready_line(
        "cascade-pose-shot: ready kind=pig pose=idle yaw=90")
    check("ready line parses", parsed == ("pig", "idle", 90.0),
          f"got {parsed!r}")
    check("ready line matches its shot",
          ready_matches(parsed, Shot("pig", "adult", "idle", 90.0)))
    check("ready line mismatch detected",
          not ready_matches(parsed, Shot("cow", "adult", "idle", 90.0))
          and not ready_matches(parsed, Shot("pig", "adult", "walk", 90.0))
          and not ready_matches(parsed, Shot("pig", "adult", "idle", 0.0)))
    check("garbage line is not a ready line",
          parse_ready_line("atlas built in 0.4s") is None
          and parse_ready_line("cascade-pose-shot: ready kind=pig") is None)
    check("yaw formatting integral/fractional",
          format_yaw(90.0) == "90" and format_yaw(45.5) == "45.5"
          and format_yaw(0) == "0")

    wins = parse_wmctrl_lp(
        "0x3a00007  0 1234 host Cascade\n"
        "0x3a00008  0 9999 host Other\n")
    check("wmctrl -l -p parses winid/pid",
          wins == [{"winid": "0x3a00007", "pid": 1234, "title": "Cascade"},
                   {"winid": "0x3a00008", "pid": 9999, "title": "Other"}],
          f"got {wins!r}")

    # Present-delay (Wave-7 §8 I5): default 1.6 s, explicit 0 disables.
    check("present-delay default == 1.6s (W6-T2)",
          build_parser().parse_args([]).present_delay == 1.6
          and DEFAULT_PRESENT_DELAY == 1.6)
    check("present-delay explicit 0 disables (legacy stock)",
          build_parser().parse_args(
              ["--present-delay", "0"]).present_delay == 0.0)
    check("present-delay explicit value parses",
          build_parser().parse_args(
              ["--present-delay", "2.5"]).present_delay == 2.5)

    class _StubProc:
        def poll(self):
            return None

    _t0 = time.monotonic()
    _slept = present_delay_sleep(_StubProc(), 0.05, _t0 + 10.0)
    check("present_delay_sleep sleeps ~requested (live child)",
          0.03 <= _slept < 1.0, f"slept={_slept}")
    check("present_delay_sleep(0) is a no-op",
          present_delay_sleep(_StubProc(), 0.0, time.monotonic() + 10.0) == 0.0)
    check("present_delay_sleep stops at the deadline",
          present_delay_sleep(_StubProc(), 30.0,
                              time.monotonic() - 1.0) < 1.0)

    print(f"self-test: {'FAIL' if failures else 'PASS'} "
          f"({len(failures)} failure(s))")
    return 1 if failures else 0


def build_parser():
    parser = argparse.ArgumentParser(
        description=("Pose-shot harness (Wave 6 spec §11.2): launch the "
                     "release binary per shot with §3.6 envs, wait for the "
                     "cascade-pose-shot ready line, screenshot our own "
                     "pid's window only, await natural exit. "
                     "Exit: 0 all OK, 1 shot failures, 2 BLOCKED "
                     "(no display / missing X tool), 3 ERROR."))
    parser.add_argument("--binary", default=None,
                        help="game binary (default: <repo>/target/release/cascade)")
    parser.add_argument("--out-dir", default="/tmp/opencode/pose-shots",
                        help="screenshot dir (default: /tmp/opencode/pose-shots)")
    parser.add_argument("--display", default=None,
                        help="X display (default: $DISPLAY or :0)")
    parser.add_argument("--only", default=None,
                        help="comma-separated kind filter (default: all 15)")
    parser.add_argument("--exit-ticks", type=int, default=400,
                        help="CASCADE_POSE_SHOT_EXIT_TICKS per shot "
                             "(default: 400; spec §10.3 default is 40 — "
                             "the harness raises it so window resolution "
                             "and capture finish before natural exit)")
    parser.add_argument("--present-delay", type=float,
                        default=DEFAULT_PRESENT_DELAY,
                        help="seconds to sleep after the ready line "
                             "matches and before window resolution/capture "
                             "(default: 1.6; help cites W6-T2: the ready "
                             "line precedes the first present on a "
                             "contended display — stock delay≈0 measured "
                             "≥19/55 defective captures, a 1.5s delay "
                             "runner fixed all 55. 0 disables, the legacy "
                             "stock behaviour)")
    parser.add_argument("--ready-timeout", type=float, default=30.0,
                        help="seconds to wait for the ready line (default: 30)")
    parser.add_argument("--winid-timeout", type=float, default=10.0,
                        help="seconds to resolve our winid by pid (default: 10)")
    parser.add_argument("--timeout", type=float, default=90.0,
                        help="per-shot overall bound in seconds (default: 90)")
    parser.add_argument("--kill-grace", type=float, default=5.0,
                        help="SIGTERM grace before SIGKILL own group (default: 5)")
    parser.add_argument("--repo-root", default=None,
                        help="repo root / child cwd (default: parent of tools/)")
    parser.add_argument("--self-test", action="store_true",
                        help="run pure-function self-tests (no binary/display) and exit")
    return parser


def main(argv=None):
    args = build_parser().parse_args(argv)

    if args.self_test:
        return run_self_test()
    if not args.present_delay >= 0:  # also rejects NaN
        print(f"ERROR: --present-delay must be >= 0 (got "
              f"{args.present_delay!r})", file=sys.stderr)
        return 3

    only = None
    if args.only:
        only = {k.strip() for k in args.only.split(",") if k.strip()}
        bad = sorted(only - set(KINDS))
        if bad:
            print(f"ERROR: unknown kind token(s) {bad}; valid: {KINDS}",
                  file=sys.stderr)
            return 3

    script_dir = Path(__file__).resolve().parent
    auto_root = script_dir.parent
    repo_root = Path(args.repo_root).resolve() if args.repo_root else (
        auto_root if (auto_root / "crates").exists() else Path.cwd())
    binary = Path(args.binary) if args.binary else (
        repo_root / "target" / "release" / "cascade")
    if not binary.is_absolute():
        binary = (Path.cwd() / binary).resolve()
    display = args.display or os.environ.get("DISPLAY") or ":0"
    out_dir = Path(args.out_dir)
    if not out_dir.is_absolute():
        out_dir = (Path.cwd() / out_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    missing = [t for t in REQUIRED_TOOLS if shutil.which(t) is None]
    if missing:
        print(f"BLOCKED: required X tool(s) missing: {missing}; "
              "no display capture possible — §11.3b Rust-extent "
              "fallback is the arbiter path (labelled)", file=sys.stderr)
        return 2
    probe_env = dict(os.environ)
    probe_env["DISPLAY"] = display
    probe = run_cmd(["xwininfo", "-root"], probe_env, 5.0)
    if not probe["ok"]:
        print(f"BLOCKED-NO-DISPLAY: xwininfo -root failed on DISPLAY={display} "
              f"(rc={probe['returncode']}); non-zero exit per spec §11.2 — "
              "§11.3b Rust-extent fallback is the arbiter path (labelled)",
              file=sys.stderr)
        return 2
    if not binary.exists() or not os.access(binary, os.X_OK):
        print(f"ERROR: binary missing or not executable: {binary} "
              "(build release first)", file=sys.stderr)
        return 3

    shots = build_shot_set(only=only)
    print(f"pose_shot: {len(shots)} shot(s), binary={binary}, "
          f"display={display}, out_dir={out_dir}")
    results = []
    for i, shot in enumerate(shots, start=1):
        out_path = out_dir / shot_filename(shot)
        res = take_shot(binary, repo_root, display, shot, out_path, args)
        results.append(res)
        print(f"[{i}/{len(shots)}] {res['shot']}: {res['status']} — "
              f"{res['detail']}")
    bad = [r for r in results if r["status"] != "OK"]
    print(f"pose_shot: {len(results) - len(bad)}/{len(results)} OK"
          + (f"; failures: {[r['shot'] + ':' + r['status'] for r in bad]}"
             if bad else ""))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
