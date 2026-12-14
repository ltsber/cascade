#!/usr/bin/env python3
"""FPS/streaming harness in-tree (Wave 3 spec I8): port of the PERF2
threaded-reader method (runbook sections 4.2/6.1) from
/tmp/opencode/perf2w2/harness2.py.

Method: spawn the game with CASCADE_FPS_LOG=1 (+ optional STREAM env
passthrough) in its own session/process group, timestamp every
stderr/stdout line from a reader thread, activate our window with the
runbook 4.2 sequence when the atlas line appears, sample loadavg
before/during/after, bound the run by timeout, then parse the
cascade-fps windows (count, per-window fps/avg_ms, median excl. w1,
min/max), the startup timings (t_atlas, t_first_fps, residual per
runbook 6.1) and any cascade-stream windows.  Outputs: human table on
stdout, transcript + .err/.out/.load logs + JSON summary in --out-dir
(and an extra summary copy at --json PATH if given).

Window safety (stricter than the PERF2 original, which took the first
"Cascade winid from xwininfo: ours is resolved ONLY by pid-match
(window pid == our child pid) or by elimination (a single new Cascade
winid vs the pre-launch snapshot).  wmctrl/xdotool are ever issued
only against that uniquely resolved winid; a competitor Cascade
window/process (e.g. a user window) is listed but never activated,
raised, clicked or signalled.  If our window cannot be distinguished
uniquely, the run is aborted, labelled BLOCKED-INDISTINGUISHABLE,
our own process group is cleaned up, and no window was touched.

Cleanup signals ONLY our child's process group (verified
pgid == child pid before any killpg), TERM then KILL.

Modes: idle (default, 60 s, stationary at spawn, FPS probe only) and
--mode walk (CASCADE_STREAM_WALK=1 + stream budget on, runbook 8.2
scripted teleports).  --bare skips activation entirely and labels the
run BARE (a stall observation, never "0 FPS").

Relationship to tools/bare_wake_check.py (I6, spec-owned, separate
file): the two tools deliberately share the same underlying method
(pre-launch wmctrl/xwininfo/pgrep snapshots, threaded timestamped
readers, own-pgid-only cleanup, load labelling) because both encode
runbook sections 1.2/4.1/6.1.  They differ in intent and must not be
merged: bare_wake_check sends ZERO input under any circumstances and
judges the wake question on a clean desktop; fps_harness performs the
normative 4.2 activation and measures FPS/streaming startup numbers.
Do not use fps_harness for bare-wake evidence, nor bare_wake_check
for activated FPS numbers.

Stdlib only.  Exit codes: 0 OK (>= --min-windows-excl-w1 post-warm-up
windows), 1 SHORT (run completed but too few windows / stall /
child exited early), 2 BLOCKED (window indistinguishable or
activation failed; labelled, no foreign window touched), 3 ERROR
(tool/binary failure, not a game verdict).
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import threading
import time
from datetime import datetime, timezone
from pathlib import Path

FPS_RE = re.compile(
    r"cascade-fps:\s+frames=(?P<frames>\d+)\s+avg_ms=(?P<avg_ms>[\d.]+)\s+"
    r"fps=(?P<fps>[\d.]+)\s+loaded_chunks=(?P<loaded>\d+)\s+"
    r"prepared_chunks=(?P<prepared>\d+)\s+vertices~(?P<verts>\d+)"
)
STREAM_RE = re.compile(
    r"cascade-stream:\s+frames=(?P<frames>\d+)\s+max_ms=(?P<max_ms>[\d.]+)\s+"
    r"hitches>50ms=(?P<hitches>\d+)\s+jobs=(?P<jobs>\d+)\s+"
    r"stream_ms=(?P<stream_ms>[\d.]+)\s+pending_gen=(?P<pending_gen>\d+)\s+"
    r"pending_prep=(?P<pending_prep>\d+)\s+pending_reprep=(?P<pending_reprep>\d+)\s+"
    r"loaded=(?P<loaded>\d+)\s+prepared=(?P<prepared>\d+)"
)
SETTLED_RE = re.compile(
    r"cascade-stream-settled:\s+at_frame=(?P<at_frame>\d+)\s+loaded=(?P<loaded>\d+)\s+"
    r"prepared=(?P<prepared>\d+)\s+vertices_desired=(?P<verts_desired>\d+)\s+"
    r"jobs_total=(?P<jobs_total>\d+)\s+stream_ms_total=(?P<stream_ms_total>[\d.]+)"
)
WINID_RE = re.compile(r"^(0x[0-9a-fA-F]+)$")
XWININFO_RE = re.compile(r'^\s*(0x[0-9a-fA-F]+)\b.*?"([^"]*)"')
# Env stripped from the child unless a flag sets it: these change the
# measured condition (streaming/walk/assets), so inheritance is a defect.
ALWAYS_STRIP_ENV = ("CASCADE_ASSETS",)


def norm_winid(raw):
    try:
        return f"0x{int(raw, 16):x}"
    except (TypeError, ValueError):
        return raw


def wall_now():
    return datetime.now(timezone.utc).astimezone().isoformat(timespec="milliseconds")


def safe_floats(text):
    try:
        p = text.split()
        return [float(p[0]), float(p[1]), float(p[2])]
    except Exception:
        return None


def read_load():
    out = {"wall": wall_now(), "loadavg": None, "loadavg_raw": None,
           "uptime_raw": None, "pressure_io": None, "pressure_cpu": None}
    try:
        out["loadavg_raw"] = Path("/proc/loadavg").read_text().strip()
        out["loadavg"] = safe_floats(out["loadavg_raw"])
    except OSError as exc:
        out["loadavg_error"] = str(exc)
    try:
        out["uptime_raw"] = Path("/proc/uptime").read_text().strip()
    except OSError:
        pass
    for key, path in (("pressure_io", "/proc/pressure/io"),
                      ("pressure_cpu", "/proc/pressure/cpu")):
        try:
            lines = Path(path).read_text().strip().splitlines()
            out[key] = lines[0] if lines else None
        except OSError:
            pass
    return out


def run_cmd(cmd, env, timeout_s):
    t0 = time.monotonic()
    rec = {"cmd": " ".join(cmd), "ok": False, "returncode": None,
           "stdout": "", "stderr": "", "elapsed_s": None, "error": None,
           "missing_tool": shutil.which(cmd[0]) is None}
    if rec["missing_tool"]:
        rec["error"] = f"tool not found: {cmd[0]}"
        rec["elapsed_s"] = round(time.monotonic() - t0, 3)
        return rec
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True,
                              timeout=timeout_s, env=env)
        rec["returncode"] = proc.returncode
        rec["stdout"] = proc.stdout
        rec["stderr"] = proc.stderr
        rec["ok"] = proc.returncode == 0
        if proc.returncode != 0:
            rec["error"] = f"exit {proc.returncode}"
    except subprocess.TimeoutExpired:
        rec["error"] = f"timeout after {timeout_s}s"
    except OSError as exc:
        rec["error"] = str(exc)
    rec["elapsed_s"] = round(time.monotonic() - t0, 3)
    return rec


def is_cascade_title(title):
    return "cascade" in (title or "").lower()


def parse_wmctrl_l(text):
    wins = []
    for line in (text or "").splitlines():
        parts = line.split(None, 3)
        if len(parts) < 4 or not WINID_RE.match(parts[0]):
            continue
        wins.append({"winid": norm_winid(parts[0]), "pid": None,
                     "title": parts[3].strip(), "source": "wmctrl -l"})
    return wins


def parse_wmctrl_lp(text):
    wins = []
    for line in (text or "").splitlines():
        parts = line.split(None, 4)
        if len(parts) < 5 or not WINID_RE.match(parts[0]):
            continue
        try:
            pid = int(parts[2])
        except ValueError:
            pid = None
        wins.append({"winid": norm_winid(parts[0]), "pid": pid,
                     "title": parts[4].strip(), "source": "wmctrl -l -p"})
    return wins


def parse_xwininfo(text):
    wins = []
    for line in (text or "").splitlines():
        m = XWININFO_RE.match(line)
        if m:
            wins.append({"winid": norm_winid(m.group(1)), "pid": None,
                         "title": m.group(2), "source": "xwininfo -root -tree"})
    return wins


def snapshot_all(label, env, timeout_s=5.0):
    snap = {"label": label, "wall": wall_now(), "commands": {}}
    listed = []
    for name, cmd in (
        ("wmctrl_l", ["wmctrl", "-l"]),
        ("wmctrl_lp", ["wmctrl", "-l", "-p"]),
        ("xwininfo_root_tree", ["xwininfo", "-root", "-tree"]),
        ("pgrep_x_cascade", ["pgrep", "-x", "cascade"]),
        ("pgrep_a_x_cascade", ["pgrep", "-a", "-x", "cascade"]),
    ):
        rec = run_cmd(cmd, env, timeout_s)
        snap["commands"][name] = rec
        if name == "wmctrl_l" and rec["ok"]:
            listed += parse_wmctrl_l(rec["stdout"])
        elif name == "wmctrl_lp" and rec["ok"]:
            listed += parse_wmctrl_lp(rec["stdout"])
        elif name == "xwininfo_root_tree" and rec["ok"]:
            listed += parse_xwininfo(rec["stdout"])
    pgrep_rec = snap["commands"]["pgrep_x_cascade"]
    if pgrep_rec["returncode"] == 1 and not pgrep_rec["missing_tool"]:
        pgrep_rec["ok"] = True
        pgrep_rec["error"] = None
    pids = []
    for tok in (pgrep_rec["stdout"] or "").split():
        try:
            pids.append(int(tok))
        except ValueError:
            pass
    snap["cascade_pids"] = sorted(set(pids))
    by_id = {}
    for w in listed:
        cur = by_id.get(w["winid"])
        if cur is None:
            by_id[w["winid"]] = dict(w)
        else:
            if cur.get("pid") is None and w.get("pid") is not None:
                cur["pid"] = w["pid"]
            cur["sources"] = sorted(set(cur.get("sources", [cur.get("source")]) + [w["source"]]))
    wins = [by_id[k] for k in sorted(by_id)]
    snap["all_windows"] = wins
    snap["cascade_windows"] = [w for w in wins if is_cascade_title(w.get("title"))]
    snap["window_listing_ok"] = any(
        snap["commands"][k]["ok"] for k in ("wmctrl_l", "wmctrl_lp", "xwininfo_root_tree"))
    snap["monotonic_s"] = time.monotonic()
    return snap


def pid_alive(pid):
    return Path(f"/proc/{pid}").exists()


def reader_thread(stream, name, records, lock, t0):
    try:
        for raw in iter(stream.readline, b""):
            text = raw.decode(errors="replace").rstrip("\r\n")
            rec = {"stream": name,
                   "t_rel_s": round(time.monotonic() - t0, 3),
                   "wall": wall_now(), "text": text}
            with lock:
                records.append(rec)
    except (OSError, ValueError):
        pass
    finally:
        try:
            stream.close()
        except Exception:
            pass


def terminate_our_group(proc, grace_s):
    result = {"action": None, "pgid": None, "exit_code_after": None}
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
            result["action"] = "sigkill_to_own_pid_only_pgid_mismatch_refused_killpg"
    except ProcessLookupError:
        pass
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        result["action"] += "+wait_timed_out"
    result["exit_code_after"] = proc.returncode
    return result


def stats(values):
    if not values:
        return {"n": 0, "median": None, "mean": None, "min": None, "max": None}
    s = sorted(values)
    n = len(s)
    median = s[n // 2] if n % 2 else (s[n // 2 - 1] + s[n // 2]) / 2
    return {"n": n, "median": round(median, 4), "mean": round(sum(s) / n, 4),
            "min": s[0], "max": s[-1]}


def sanitize_label(label):
    cleaned = re.sub(r"[^A-Za-z0-9._-]+", "-", label or "run").strip("-._")
    return cleaned or "run"


def sha256_file(path, cap_bytes=None):
    h = hashlib.sha256()
    try:
        with open(path, "rb") as fh:
            while True:
                chunk = fh.read(1 << 20)
                if not chunk:
                    break
                h.update(chunk)
                if cap_bytes is not None and h.digest() and False:
                    break
        return h.hexdigest()
    except OSError:
        return None


def main(argv=None):
    parser = argparse.ArgumentParser(
        description=(
            "FPS harness (Wave 3 I8): PERF2 threaded-reader method in-tree. "
            "Spawn cascade with CASCADE_FPS_LOG=1, activate our window per "
            "runbook 4.2 on the atlas line (winid by pid-match/elimination; "
            "foreign windows never touched), sample load, parse cascade-fps "
            "windows + startup timings, write human table + JSON summary."),
        epilog=(
            "Modes: idle (default 60s, stationary) / walk (STREAM_WALK=1). "
            "Exit codes: 0 OK, 1 SHORT, 2 BLOCKED-INDISTINGUISHABLE/"
            "ACTIVATION-FAILED, 3 ERROR. Related: tools/bare_wake_check.py "
            "(I6) shares the snapshot/reader/cleanup method but sends zero "
            "input; never substitute one for the other."))
    parser.add_argument("--binary", default=None,
                        help="game binary (default: <repo>/target/release/cascade)")
    parser.add_argument("--mode", choices=("idle", "walk"), default="idle",
                        help="idle (default) or walk (CASCADE_STREAM_WALK=1)")
    parser.add_argument("--timeout", type=float, default=60.0,
                        help="run bound in seconds from spawn (default: 60, spec I8 idle)")
    parser.add_argument("--label", default=None,
                        help="run label for filenames (default: fps-<mode>)")
    parser.add_argument("--out-dir", default="/tmp/opencode/w3fps",
                        help="log/summary output dir (default: /tmp/opencode/w3fps)")
    parser.add_argument("--json", default=None, metavar="PATH",
                        help="also write the JSON summary to PATH")
    parser.add_argument("--display", default=None,
                        help="X display (default: :0, forced per runbook 1.1)")
    parser.add_argument("--jobs", type=int, default=None, metavar="N",
                        help="CASCADE_STREAM_JOBS passthrough (unset = game default 1; 0 = legacy)")
    parser.add_argument("--stream-budget", action="store_true",
                        help="set CASCADE_STREAM_BUDGET=1 (default: on in walk mode, off in idle)")
    parser.add_argument("--no-stream-budget", action="store_true",
                        help="force CASCADE_STREAM_BUDGET off (overrides walk default)")
    parser.add_argument("--bare", action="store_true",
                        help="skip 4.2 activation entirely; label BARE (stall observation)")
    parser.add_argument("--atlas-timeout", type=float, default=30.0,
                        help="max seconds to wait for the atlas line before activating anyway via polling (default: 30)")
    parser.add_argument("--winid-poll-timeout", type=float, default=20.0,
                        help="max seconds to resolve our winid after the atlas line (default: 20)")
    parser.add_argument("--min-windows-excl-w1", type=int, default=5,
                        help="OK threshold: cascade-fps windows excl. w1 (default: 5, runbook 5.2)")
    parser.add_argument("--kill-grace", type=float, default=5.0,
                        help="SIGTERM grace before SIGKILL to our group (default: 5)")
    parser.add_argument("--repo-root", default=None,
                        help="repo root / child cwd (default: parent of tools/)")
    args = parser.parse_args(argv)

    started_wall = wall_now()
    t_start = time.monotonic()
    script_dir = Path(__file__).resolve().parent
    auto_root = script_dir.parent
    repo_root = Path(args.repo_root).resolve() if args.repo_root else (
        auto_root if (auto_root / "crates").exists() else Path.cwd())
    binary = Path(args.binary) if args.binary else repo_root / "target" / "release" / "cascade"
    if not binary.is_absolute():
        binary = (Path.cwd() / binary).resolve()
    # Runbook 1.1: force DISPLAY=:0 per-run even if the shell has :0.0.
    display = args.display or ":0"
    out_dir = Path(args.out_dir)
    if not out_dir.is_absolute():
        out_dir = (Path.cwd() / out_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    label = args.label or f"fps-{args.mode}"
    stamp = datetime.now().strftime("%Y%m%dT%H%M%S")
    prefix = f"{stamp}_{sanitize_label(label)}"
    files = {
        "transcript": out_dir / f"{prefix}_transcript.txt",
        "stderr": out_dir / f"{prefix}.err",
        "stdout": out_dir / f"{prefix}.out",
        "stderr_stamped": out_dir / f"{prefix}.err.stamped",
        "stdout_stamped": out_dir / f"{prefix}.out.stamped",
        "load": out_dir / f"{prefix}.load",
        "summary_json": out_dir / f"{prefix}_summary.json",
    }
    if args.json:
        files["summary_json_extra"] = Path(args.json)

    stream_budget = args.stream_budget or (args.mode == "walk" and not args.no_stream_budget)
    if args.no_stream_budget:
        stream_budget = False
    env_set = {"DISPLAY": display, "CASCADE_FPS_LOG": "1"}
    if stream_budget:
        env_set["CASCADE_STREAM_BUDGET"] = "1"
    if args.mode == "walk":
        env_set["CASCADE_STREAM_WALK"] = "1"
    if args.jobs is not None:
        env_set["CASCADE_STREAM_JOBS"] = str(args.jobs)

    summary = {
        "tool": "tools/fps_harness.py",
        "spec": "docs/waves/wave-03-spec.md I8",
        "runbook": "docs/waves/wave-02-fps-runbook.md sections 4.2/5/6.1/8.2",
        "started_wall": started_wall,
        "label": label,
        "mode": args.mode,
        "bare": bool(args.bare),
        "binary": str(binary),
        "binary_exists": binary.exists(),
        "binary_executable": os.access(binary, os.X_OK) if binary.exists() else False,
        "binary_sha256": None, "binary_size": None, "binary_mtime": None,
        "binary_mtime_epoch": None,
        "play_rs_mtime_epoch": None, "binary_older_than_play_rs": None,
        "repo_root_child_cwd": str(repo_root),
        "display": display,
        "timeout_s": args.timeout,
        "min_windows_excl_w1": args.min_windows_excl_w1,
        "env_set": env_set,
        "env_stripped_from_parent": sorted(k for k in ALWAYS_STRIP_ENV if k in os.environ),
        "activation_policy": ("runbook 4.2 on our uniquely resolved winid only "
                              "(pid-match or single-new-winid elimination); "
                              "foreign windows never touched")
                              if not args.bare else "none: --bare, zero input sent",
        "load_before": None, "load_during": [], "load_after": None,
        "snapshot_before": None, "snapshot_after": None,
        "competitor_present": None, "preexisting_pids": None,
        "activation": None,
        "child_pid": None, "child_pgid": None, "child_exit": None,
        "cleanup": None, "records_count": 0,
        "parsed": {}, "verdict": None, "verdict_reason": None,
        "labels": [], "certifying_eligible": None,
        "exit_code": None,
        "files": {k: str(v) for k, v in files.items()},
    }
    try:
        st = binary.stat()
        summary["binary_size"] = st.st_size
        summary["binary_mtime_epoch"] = st.st_mtime
        summary["binary_mtime"] = datetime.fromtimestamp(st.st_mtime).astimezone().isoformat(timespec="seconds")
        summary["binary_sha256"] = sha256_file(binary)
    except OSError:
        pass
    play_rs = repo_root / "crates" / "mc189-game" / "src" / "play.rs"
    try:
        summary["play_rs_mtime_epoch"] = play_rs.stat().st_mtime
        summary["play_rs_path"] = str(play_rs)
        if summary["binary_mtime_epoch"] is not None:
            summary["binary_older_than_play_rs"] = summary["binary_mtime_epoch"] < summary["play_rs_mtime_epoch"]
    except OSError:
        summary["play_rs_mtime_epoch"] = None

    records = []
    records_lock = threading.Lock()

    def parse_records():
        fps_wins, stream_wins, settled = [], [], []
        atlas = atlas_fb = None
        for rec in records:
            if rec["stream"] != "stderr":
                continue
            text = rec["text"]
            if atlas is None and "atlas built" in text:
                atlas = {"t_rel_s": rec["t_rel_s"], "wall": rec["wall"], "line": text}
            if atlas_fb is None and "no usable asset tree" in text:
                atlas_fb = {"t_rel_s": rec["t_rel_s"], "wall": rec["wall"], "line": text}
            m = FPS_RE.search(text)
            if m:
                fps_wins.append({"t_rel_s": rec["t_rel_s"], "wall": rec["wall"],
                                 "frames": int(m.group("frames")),
                                 "avg_ms": float(m.group("avg_ms")),
                                 "fps": float(m.group("fps")),
                                 "loaded_chunks": int(m.group("loaded")),
                                 "prepared_chunks": int(m.group("prepared")),
                                 "vertices": int(m.group("verts")), "line": text})
                continue
            m = STREAM_RE.search(text)
            if m:
                stream_wins.append({"t_rel_s": rec["t_rel_s"],
                                    "frames": int(m.group("frames")),
                                    "max_ms": float(m.group("max_ms")),
                                    "hitches_gt50": int(m.group("hitches")),
                                    "jobs": int(m.group("jobs")),
                                    "stream_ms": float(m.group("stream_ms")),
                                    "pending_gen": int(m.group("pending_gen")),
                                    "pending_prep": int(m.group("pending_prep")),
                                    "pending_reprep": int(m.group("pending_reprep")),
                                    "loaded": int(m.group("loaded")),
                                    "prepared": int(m.group("prepared")), "line": text})
                continue
            m = SETTLED_RE.search(text)
            if m:
                settled.append({"t_rel_s": rec["t_rel_s"],
                                "at_frame": int(m.group("at_frame")),
                                "loaded": int(m.group("loaded")),
                                "prepared": int(m.group("prepared")),
                                "vertices_desired": int(m.group("verts_desired")),
                                "jobs_total": int(m.group("jobs_total")),
                                "stream_ms_total": float(m.group("stream_ms_total")),
                                "line": text})
        excl = fps_wins[1:]
        first_avg = fps_wins[0]["avg_ms"] if fps_wins else None
        t_atlas = atlas["t_rel_s"] if atlas else None
        t_first = fps_wins[0]["t_rel_s"] if fps_wins else None
        residual = None
        if t_atlas is not None and t_first is not None and first_avg is not None:
            residual = round(t_first - t_atlas - 120 * first_avg / 1000.0, 3)
        return {
            "cascade_fps_windows_total": len(fps_wins),
            "cascade_fps_windows_excl_w1": len(excl),
            "fps_excl_w1": stats([w["fps"] for w in excl]),
            "avg_ms_excl_w1": stats([w["avg_ms"] for w in excl]),
            "fps_windows": fps_wins,
            "cascade_stream_windows": len(stream_wins),
            "stream_windows": stream_wins,
            "stream_jobs_positive": sum(1 for w in stream_wins if w["jobs"] > 0),
            "stream_jobs_zero": sum(1 for w in stream_wins if w["jobs"] == 0),
            "stream_worst_max_ms_excl_w1": (
                max((w["max_ms"] for w in stream_wins[1:]), default=None)),
            "settled_lines": settled,
            "first_settled": settled[0] if settled else None,
            "atlas_present": atlas is not None,
            "t_atlas_s": t_atlas,
            "atlas_line": atlas["line"] if atlas else None,
            "atlas_wall": atlas["wall"] if atlas else None,
            "atlas_fallback_procedural": atlas_fb,
            "t_first_fps_s": t_first,
            "first_window_avg_ms": first_avg,
            "first_window_fps": fps_wins[0]["fps"] if fps_wins else None,
            "residual_s": residual,
            "residual_caveat": ("runbook 6.2: post-streaming first window contains "
                                "budgeted fill jobs, so residual no longer isolates "
                                "a synchronous burst; report t_atlas/t_first/"
                                "first avg_ms + first settled line instead"),
        }

    def load_labels():
        labels = []
        lb = (summary["load_before"] or {}).get("loadavg")
        during1 = [d["loadavg"][0] for d in summary["load_during"] if d.get("loadavg")]
        if summary["competitor_present"]:
            labels.append("COMPETITOR-PRESENT")
        if lb is not None and lb[0] >= 2.0:
            labels.append("CONTENDED-load-before>=2")
        if during1 and max(during1) >= 3.0:
            labels.append("CONTENDED-load-during>=3")
        if not labels:
            labels.append("CLEAN-load")
        return labels

    def write_outputs():
        summary["records_count"] = len(records)
        summary["parsed"] = parse_records()
        summary["labels"] = load_labels()
        reasons = []
        if summary["competitor_present"]:
            reasons.append("competitor cascade present")
        lb = (summary["load_before"] or {}).get("loadavg")
        if lb is not None and lb[0] >= 2.0:
            reasons.append(f"load1_before={lb[0]}>=2.0")
        during1 = [d["loadavg"][0] for d in summary["load_during"] if d.get("loadavg")]
        if during1 and max(during1) >= 3.0:
            reasons.append(f"max_load1_during={max(during1)}>=3.0")
        summary["certifying_eligible"] = not reasons
        summary["certifying_ineligible_reasons"] = reasons
        summary["finished_wall"] = wall_now()
        summary["elapsed_wall_s"] = round(time.monotonic() - t_start, 3)
        for stream_name, raw_path, stamped_path in (
                ("stderr", files["stderr"], files["stderr_stamped"]),
                ("stdout", files["stdout"], files["stdout_stamped"])):
            raw_lines, stamped_lines = [], []
            for rec in records:
                if rec["stream"] == stream_name:
                    raw_lines.append(rec["text"])
                    stamped_lines.append(
                        f"[t+{rec['t_rel_s']:9.3f}s wall={rec['wall']}] {rec['text']}")
            raw_path.write_text(("\n".join(raw_lines) + "\n") if raw_lines else "", encoding="utf-8")
            stamped_path.write_text(("\n".join(stamped_lines) + "\n") if stamped_lines else "", encoding="utf-8")
        load_lines = []
        def fmt_load(tag, ld):
            return (f"{tag} wall={ld.get('wall')} loadavg={ld.get('loadavg')} "
                    f"raw={ld.get('loadavg_raw')!r} uptime={ld.get('uptime_raw')!r} "
                    f"io={ld.get('pressure_io')!r} cpu={ld.get('pressure_cpu')!r}")
        if summary["load_before"]:
            load_lines.append(fmt_load("before", summary["load_before"]))
        for i, ld in enumerate(summary["load_during"]):
            load_lines.append(fmt_load(f"during[{i}]", ld))
        if summary["load_after"]:
            load_lines.append(fmt_load("after", summary["load_after"]))
        files["load"].write_text("\n".join(load_lines) + "\n", encoding="utf-8")
        payload = json.dumps(summary, indent=2, sort_keys=True) + "\n"
        files["summary_json"].write_text(payload, encoding="utf-8")
        if "summary_json_extra" in files:
            files["summary_json_extra"].write_text(payload, encoding="utf-8")

        p = summary["parsed"]
        out = []
        out.append(f"=== fps_harness transcript (Wave 3 I8, mode={args.mode}) ===")
        out.append(f"label: {summary['label']}  bare={summary['bare']}")
        out.append(f"started_wall: {summary['started_wall']}  finished_wall: {summary['finished_wall']}")
        out.append(f"binary: {summary['binary']} exists={summary['binary_exists']} "
                   f"executable={summary['binary_executable']}")
        out.append(f"binary_sha256: {summary['binary_sha256']} size={summary['binary_size']} "
                   f"mtime={summary['binary_mtime']}")
        out.append(f"play_rs_mtime_epoch: {summary['play_rs_mtime_epoch']} "
                   f"binary_older_than_play_rs: {summary['binary_older_than_play_rs']}")
        out.append(f"child_cwd(repo_root): {summary['repo_root_child_cwd']}")
        out.append(f"env_set: {json.dumps(summary['env_set'], sort_keys=True)} "
                   f"stripped_from_parent: {summary['env_stripped_from_parent']}")
        out.append(f"timeout_s: {args.timeout}  min_windows_excl_w1: {args.min_windows_excl_w1}")
        out.append(f"labels: {summary['labels']}  certifying_eligible(spec-5 load rule)="
                   f"{summary['certifying_eligible']} reasons={summary['certifying_ineligible_reasons']}")
        out.append(f"competitor_present: {summary['competitor_present']} "
                   f"preexisting_pids: {summary['preexisting_pids']}")
        out.append(f"activation: {json.dumps(summary['activation'], sort_keys=True)}")
        out.append(f"child_pid: {summary['child_pid']} pgid: {summary['child_pgid']} "
                   f"exit: {summary['child_exit']} cleanup: {summary['cleanup']}")
        if summary.get("preexisting_pids_after_check") is not None:
            out.append(f"preexisting_pids_still_alive_after: {summary['preexisting_pids_after_check']}")
        out.append("--- load ---")
        out.extend(load_lines or ["(none)"])
        out.append("--- startup (runbook 6.1) ---")
        out.append(f"t_atlas_s: {p['t_atlas_s']}  atlas_line: {p['atlas_line']!r}")
        out.append(f"atlas_fallback_procedural: {p['atlas_fallback_procedural']}")
        out.append(f"t_first_fps_s: {p['t_first_fps_s']}  first_window_avg_ms: {p['first_window_avg_ms']}  "
                   f"first_window_fps: {p['first_window_fps']}")
        out.append(f"residual_s (= t_first - t_atlas - 120*first_avg_ms/1000): {p['residual_s']}")
        out.append(f"residual_caveat: {p['residual_caveat']}")
        out.append(f"first_settled: {p['first_settled']}")
        out.append("--- cascade-fps windows (w1 = warm-up, excluded from stats) ---")
        out.append(f"{'w':>3} {'t_s':>9} {'fps':>7} {'avg_ms':>8} {'loaded':>7} {'prepared':>9} {'verts~':>8}")
        for i, w in enumerate(p["fps_windows"], start=1):
            tag = str(i) + ("*" if i == 1 else "")
            out.append(f"{tag:>3} {w['t_rel_s']:9.3f} {w['fps']:7.1f} {w['avg_ms']:8.2f} "
                       f"{w['loaded_chunks']:7d} {w['prepared_chunks']:9d} {w['vertices']:8d}")
        out.append(f"total={p['cascade_fps_windows_total']} excl_w1={p['cascade_fps_windows_excl_w1']}")
        out.append(f"fps excl w1: {p['fps_excl_w1']}")
        out.append(f"avg_ms excl w1: {p['avg_ms_excl_w1']}")
        if p["stream_windows"]:
            out.append("--- cascade-stream windows ---")
            out.append(f"{'w':>3} {'t_s':>9} {'max_ms':>8} {'hitch':>5} {'jobs':>5} {'stream_ms':>10} {'loaded':>7} {'prepared':>9}")
            for i, w in enumerate(p["stream_windows"], start=1):
                out.append(f"{i:3d} {w['t_rel_s']:9.3f} {w['max_ms']:8.1f} {w['hitches_gt50']:5d} "
                           f"{w['jobs']:5d} {w['stream_ms']:10.1f} {w['loaded']:7d} {w['prepared']:9d}")
            out.append(f"streaming(jobs>0)={p['stream_jobs_positive']} idle(jobs=0)={p['stream_jobs_zero']} "
                       f"worst_max_ms_excl_w1={p['stream_worst_max_ms_excl_w1']} "
                       f"(bound verdicts belong to tools/stream_classify.py)")
        out.append("--- verdict ---")
        out.append(f"verdict: {summary['verdict']}")
        out.append(f"verdict_reason: {summary['verdict_reason']}")
        out.append(f"exit_code: {summary['exit_code']} (0 OK, 1 SHORT, 2 BLOCKED, 3 ERROR)")
        out.append(f"files: {json.dumps(summary['files'], sort_keys=True)}")
        text = "\n".join(out) + "\n"
        files["transcript"].write_text(text, encoding="utf-8")
        print(text, end="")

    def finish(verdict, reason, exit_code):
        summary["verdict"] = verdict
        summary["verdict_reason"] = reason
        summary["exit_code"] = exit_code
        write_outputs()
        return exit_code

    # ---- Before snapshot + load label (runbook 1.2). ----
    snap_env = dict(os.environ)
    snap_env["DISPLAY"] = display
    summary["load_before"] = read_load()
    before = snapshot_all("before", snap_env)
    summary["snapshot_before"] = before
    pre_pids = list(before["cascade_pids"])
    pre_wins = list(before["cascade_windows"])
    pre_winids = {w["winid"] for w in pre_wins}
    competitor = bool(pre_pids or pre_wins)
    summary["competitor_present"] = competitor
    summary["preexisting_pids"] = pre_pids

    if not before["window_listing_ok"] and not args.bare:
        return finish("BLOCKED-INDISTINGUISHABLE",
                      "window listing unavailable before launch (wmctrl/xwininfo "
                      "all failed); cannot guarantee foreign windows are untouched",
                      2)
    if not summary["binary_exists"] or not summary["binary_executable"]:
        return finish("ERROR", f"binary missing or not executable: {binary} (rebuild release first)", 3)

    child_env = dict(os.environ)
    for key in ALWAYS_STRIP_ENV:
        child_env.pop(key, None)
    child_env.pop("CASCADE_STREAM_WALK", None)
    child_env.pop("CASCADE_STREAM_BUDGET", None)
    child_env.pop("CASCADE_STREAM_JOBS", None)
    child_env["DISPLAY"] = display
    child_env["CASCADE_FPS_LOG"] = "1"
    child_env.setdefault("TMPDIR", "/home/ltsber/.cache/mc189-tmp")
    for k, v in env_set.items():
        child_env[k] = v

    proc = None
    threads = []
    t0 = time.monotonic()
    activation = None
    blocked_reason = None
    try:
        try:
            proc = subprocess.Popen(
                [str(binary)], stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                cwd=str(repo_root), env=child_env, start_new_session=True)
        except OSError as exc:
            return finish("ERROR", f"launch failed: {exc}", 3)
        summary["child_pid"] = proc.pid
        try:
            summary["child_pgid"] = os.getpgid(proc.pid)
        except OSError:
            summary["child_pgid"] = proc.pid
        for stream, name in ((proc.stderr, "stderr"), (proc.stdout, "stdout")):
            th = threading.Thread(target=reader_thread,
                                  args=(stream, name, records, records_lock, t0),
                                  daemon=True, name=f"reader-{name}")
            th.start()
            threads.append(th)

        deadline = t0 + max(args.timeout, 0.0)
        next_load = t0  # immediate first during-sample
        atlas_seen_at = None
        winid_deadline = None
        while True:
            now = time.monotonic()
            if proc.poll() is not None:
                break
            if now >= deadline:
                break
            if now >= next_load:
                summary["load_during"].append(read_load())
                next_load = now + 5.0
            if atlas_seen_at is None:
                with records_lock:
                    has_atlas = any("atlas built" in r["text"] for r in records
                                    if r["stream"] == "stderr")
                if has_atlas or (now - t0) >= max(args.atlas_timeout, 0.0):
                    # Normal trigger is the atlas line (4.2); the timeout
                    # fallback covers a slow/contended atlas (runbook 6.2).
                    atlas_seen_at = now
                    winid_deadline = now + max(args.winid_poll_timeout, 0.0)
            if (not args.bare and activation is None and blocked_reason is None
                    and atlas_seen_at is not None):
                snap = snapshot_all("resolve_winid", snap_env, timeout_s=3.0)
                wins = snap["cascade_windows"]
                pid_cands = sorted({w["winid"] for w in wins if w.get("pid") == proc.pid})
                all_ids = {w["winid"] for w in wins}
                new_cands = sorted(all_ids - pre_winids)
                chosen, method = None, None
                if len(pid_cands) == 1:
                    chosen, method = pid_cands[0], "pid-match"
                elif len(pid_cands) > 1:
                    blocked_reason = (f"ambiguous: {len(pid_cands)} windows carry child pid "
                                      f"{proc.pid}: {pid_cands}")
                elif len(new_cands) == 1:
                    chosen, method = new_cands[0], "elimination-single-new-winid"
                elif len(new_cands) > 1:
                    blocked_reason = (f"ambiguous: {len(new_cands)} new Cascade winids vs "
                                      f"before snapshot {new_cands}, none pid-matched")
                if blocked_reason:
                    activation = {"t_rel_s": round(now - t0, 3), "winid": None,
                                  "method": None, "blocked_reason": blocked_reason,
                                  "pid_candidates": pid_cands, "new_candidates": new_cands,
                                  "pre_winids": sorted(pre_winids), "commands": []}
                    summary["activation"] = activation
                    break
                if chosen is not None:
                    cmds = [
                        ["wmctrl", "-i", "-a", chosen],
                        ["xdotool", "windowactivate", "--sync", chosen],
                        ["xdotool", "windowfocus", "--sync", chosen],
                        ["xdotool", "windowraise", chosen],
                        ["xdotool", "mousemove", "--window", chosen, "640", "360", "click", "1"],
                        ["xdotool", "key", "--window", chosen, "Tab"],
                        ["xdotool", "mousemove", "700", "400"],
                    ]
                    results = [run_cmd(c, snap_env, 10.0) for c in cmds]
                    activation = {"t_rel_s": round(time.monotonic() - t0, 3),
                                  "winid": chosen, "method": method,
                                  "pid_candidates": pid_cands, "new_candidates": new_cands,
                                  "pre_winids": sorted(pre_winids),
                                  "competitor_present": competitor,
                                  "commands": results}
                    summary["activation"] = activation
                elif winid_deadline is not None and now >= winid_deadline:
                    if competitor:
                        blocked_reason = (
                            f"competitor present (pre_pids={pre_pids}, "
                            f"pre_winids={sorted(pre_winids)}) and our window never "
                            f"became distinguishable within {args.winid_poll_timeout}s "
                            f"(no pid-match, no single new winid)")
                    else:
                        blocked_reason = (
                            f"no Cascade window could be resolved for our child within "
                            f"{args.winid_poll_timeout}s of the atlas line")
                    activation = {"t_rel_s": round(now - t0, 3), "winid": None,
                                  "method": None, "blocked_reason": blocked_reason,
                                  "pid_candidates": pid_cands, "new_candidates": new_cands,
                                  "pre_winids": sorted(pre_winids), "commands": []}
                    summary["activation"] = activation
                    break
                else:
                    time.sleep(0.4)
            time.sleep(0.1)
        summary["load_during"].append(read_load())
    finally:
        if proc is not None:
            try:
                summary["cleanup"] = terminate_our_group(proc, args.kill_grace)
            except Exception as exc:  # never mask the run, never kill others
                summary["cleanup"] = {"action": f"cleanup_exception:{exc!r}",
                                      "pgid": summary.get("child_pgid")}
            summary["child_exit"] = proc.poll()
            for th in threads:
                th.join(timeout=5.0)
    if args.bare:
        summary["activation"] = {"winid": None, "method": "bare-no-activation", "commands": []}
    elif summary["activation"] is None:
        summary["activation"] = {"winid": None, "method": None,
                                 "blocked_reason": blocked_reason or
                                 "child exited / deadline before winid resolution completed",
                                 "commands": []}
        if blocked_reason is None:
            blocked_reason = summary["activation"]["blocked_reason"]

    after = snapshot_all("after", snap_env)
    summary["snapshot_after"] = after
    summary["load_after"] = after.get("load") or read_load()
    summary["preexisting_pids_after_check"] = (
        {pid: pid_alive(pid) for pid in pre_pids} if pre_pids else {})

    parsed = parse_records()
    n_excl = parsed["cascade_fps_windows_excl_w1"]
    if blocked_reason and not args.bare:
        return finish("BLOCKED-INDISTINGUISHABLE",
                      f"aborted before touching any window: {blocked_reason}; "
                      f"competitor_present={competitor}", 2)
    if n_excl >= args.min_windows_excl_w1:
        act = "bare" if args.bare else f"activated winid={summary['activation']['winid']}"
        return finish("OK",
                      f"{parsed['cascade_fps_windows_total']} cascade-fps windows total, "
                      f"{n_excl} excl. w1 >= threshold {args.min_windows_excl_w1}; {act}; "
                      f"labels={load_labels()}", 0)
    stall = ""
    if parsed["cascade_fps_windows_total"] == 0:
        stall = (f" zero windows in timeout {args.timeout:g}s; "
                 f"atlas_present={parsed['atlas_present']} (stall observation, not 0 FPS)")
    return finish("SHORT",
                  f"{n_excl} cascade-fps windows excl. w1 < threshold "
                  f"{args.min_windows_excl_w1}; child_exit={summary['child_exit']}.{stall}",
                  1)


if __name__ == "__main__":
    sys.exit(main())
