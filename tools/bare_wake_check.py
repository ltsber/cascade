#!/usr/bin/env python3
"""Bare-wake clean-desktop check (Wave 3 spec I6).

Launches the release game BARE: no window activation, no synthetic input
of any kind is sent to the game window.  The only window-system commands
used are read-only listings (`wmctrl -l`, `xwininfo -root -tree`,
`pgrep -x cascade`) for before/during/after snapshots.

    DISPLAY=:0 CASCADE_FPS_LOG=1 timeout(40s) target/release/cascade

Spec: docs/waves/wave-03-spec.md section I6.  There PASS is >=5
`cascade-fps:` windows in 40 s (default --min-windows 5; a lower value
may be passed explicitly, e.g. --min-windows 3, but 5 is the spec
threshold).  A pre-existing Cascade window/process is a competitor:

  * default (spec-strict): abort before launch, verdict
    BLOCKED-WINDOW-STATE;
  * --allow-competitor: still run, label COMPETITOR-PRESENT, and only
    if our window can be distinguished (a new winid not present in the
    before snapshot, and/or a window whose pid == our child pid);
    if it cannot be distinguished the verdict is BLOCKED-WINDOW-STATE.
    A competitor-present run is never a certifying clean-desktop run:
    `certifying_clean_desktop` is recorded as false.

Verdicts / exit codes:
    PASS                  exit 0   >= threshold windows, not blocked
    FAIL-CLEAN            exit 1   < threshold, no competitor, full run
    FAIL-CONTENDED        exit 1   < threshold, competitor distinguishable
    BLOCKED-WINDOW-STATE  exit 2   cannot isolate / window state unknown
    ERROR                 exit 3   tool/binary failure (not a game verdict)

Safety: the child is started in its own session/process group
(start_new_session).  Cleanup signals only that process group (and
only after verifying pgid == child pid), TERM then KILL after a grace
period, always in a finally path.  Competitor windows/processes are
listed but never signalled, activated, raised, clicked or closed.

Stdlib only.  Outputs (transcript, stamped stderr/stdout, JSON summary)
are written to --out-dir (default /tmp/opencode/w3bare/).
"""

import argparse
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
WINID_RE = re.compile(r"^(0x[0-9a-fA-F]+)$")
XWININFO_RE = re.compile(r'^\s*(0x[0-9a-fA-F]+)\b.*?"([^"]*)"')


def norm_winid(raw):
    """Canonicalise winids: wmctrl pads (0x05e00003), xwininfo does not
    (0x5e00003) -- both are the same window and must de-duplicate."""
    try:
        return f"0x{int(raw, 16):x}"
    except (TypeError, ValueError):
        return raw
# Env vars that would turn this into a scripted/streaming run instead of
# the bare default invocation; stripped (and recorded) if inherited.
STRIP_ENV = (
    "CASCADE_STREAM_WALK",
    "CASCADE_STREAM_BUDGET",
    "CASCADE_STREAM_JOBS",
    "CASCADE_STREAM_DEBUG_VERTS",
)


def wall_now():
    return datetime.now(timezone.utc).astimezone().isoformat(timespec="milliseconds")


def safe_floats(text):
    try:
        parts = text.split()
        return [float(parts[0]), float(parts[1]), float(parts[2])]
    except Exception:
        return None


def read_load():
    out = {"wall": wall_now(), "loadavg": None, "pressure_io": None}
    try:
        out["loadavg_raw"] = Path("/proc/loadavg").read_text().strip()
        out["loadavg"] = safe_floats(out["loadavg_raw"])
    except OSError as exc:
        out["loadavg_error"] = str(exc)
    try:
        lines = Path("/proc/pressure/io").read_text().strip().splitlines()
        out["pressure_io"] = lines[0] if lines else None
    except OSError:
        pass
    return out


def run_cmd(cmd, env, timeout_s):
    """Read-only snapshot command with a hard timeout; never raises."""
    t0 = time.monotonic()
    rec = {
        "cmd": " ".join(cmd),
        "ok": False,
        "returncode": None,
        "stdout": "",
        "stderr": "",
        "elapsed_s": None,
        "error": None,
        "missing_tool": shutil.which(cmd[0]) is None,
    }
    if rec["missing_tool"]:
        rec["error"] = f"tool not found: {cmd[0]}"
        rec["elapsed_s"] = round(time.monotonic() - t0, 3)
        return rec
    try:
        proc = subprocess.run(
            cmd, capture_output=True, text=True, timeout=timeout_s, env=env
        )
        rec["returncode"] = proc.returncode
        rec["stdout"] = proc.stdout
        rec["stderr"] = proc.stderr
        rec["ok"] = proc.returncode == 0
        if proc.returncode != 0:
            rec["error"] = f"exit {proc.returncode}"
    except subprocess.TimeoutExpired as exc:
        rec["error"] = f"timeout after {timeout_s}s"
        rec["stdout"] = exc.stdout.decode(errors="replace") if isinstance(exc.stdout, bytes) else (exc.stdout or "")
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
        wins.append({"winid": norm_winid(parts[0]), "pid": None, "title": parts[3].strip(),
                     "source": "wmctrl -l"})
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
        wins.append({"winid": norm_winid(parts[0]), "pid": pid, "title": parts[4].strip(),
                     "source": "wmctrl -l -p"})
    return wins


def parse_xwininfo(text):
    wins = []
    for line in (text or "").splitlines():
        m = XWININFO_RE.match(line)
        if m:
            wins.append({"winid": norm_winid(m.group(1)), "pid": None, "title": m.group(2),
                         "source": "xwininfo -root -tree"})
    return wins


def snapshot_all(label, env, timeout_s=5.0):
    """Before/after snapshot: wmctrl -l (+-p), xwininfo tree, pgrep."""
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
    # pgrep exit 1 = no match, which is a successful observation.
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
    snap["pgrep_a_stdout"] = snap["commands"]["pgrep_a_x_cascade"]["stdout"]
    # De-duplicate windows by winid, merging pid/source information.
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
        snap["commands"][k]["ok"] for k in ("wmctrl_l", "wmctrl_lp", "xwininfo_root_tree")
    )
    snap["load"] = read_load()
    snap["monotonic_s"] = time.monotonic()
    return snap


def snapshot_summary(snap, t0):
    return {
        "label": snap["label"],
        "t_rel_s": round(snap["monotonic_s"] - t0, 3) if t0 else None,
        "wall": snap["wall"],
        "cascade_pids": snap["cascade_pids"],
        "cascade_winids": [w["winid"] for w in snap["cascade_windows"]],
        "cascade_windows": snap["cascade_windows"],
        "window_listing_ok": snap["window_listing_ok"],
        "loadavg": (snap.get("load") or {}).get("loadavg"),
    }


def pid_alive(pid):
    return Path(f"/proc/{pid}").exists()


def reader_thread(stream, name, records, lock, t0):
    """Threaded timestamped reader: every line gets elapsed + wall time."""
    try:
        for raw in iter(stream.readline, b""):
            text = raw.decode(errors="replace").rstrip("\r\n")
            rec = {
                "stream": name,
                "t_rel_s": round(time.monotonic() - t0, 3),
                "wall": wall_now(),
                "text": text,
            }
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
    """Signal ONLY our child's process group. Never touches anything else."""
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
            # Refuse killpg on a group that is not provably ours.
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


def sanitize_label(label):
    cleaned = re.sub(r"[^A-Za-z0-9._-]+", "-", label or "run").strip("-._")
    return cleaned or "run"


def main(argv=None):
    parser = argparse.ArgumentParser(
        description=(
            "Bare-wake check (Wave 3 I6): launch the release game with "
            "CASCADE_FPS_LOG=1 and absolutely no window activation or "
            "synthetic input, count cascade-fps windows over a bounded "
            "run, and label window state (CLEAN / COMPETITOR-PRESENT / "
            "BLOCKED-WINDOW-STATE) from wmctrl/xwininfo/pgrep snapshots."
        ),
        epilog=(
            "Exit codes: 0=PASS, 1=FAIL-CLEAN/FAIL-CONTENDED, "
            "2=BLOCKED-WINDOW-STATE, 3=ERROR. "
            "Spec threshold is >=5 cascade-fps windows in 40s "
            "(docs/waves/wave-03-spec.md I6); --min-windows defaults to 5."
        ),
    )
    parser.add_argument("--binary", default=None,
                        help="game binary (default: <repo>/target/release/cascade)")
    parser.add_argument("--timeout", type=float, default=40.0,
                        help="run bound in seconds from spawn (default: 40)")
    parser.add_argument("--min-windows", type=int, default=5,
                        help="PASS threshold: cascade-fps windows (default: 5, spec I6)")
    parser.add_argument("--display", default=None,
                        help="X display (default: $DISPLAY or :0)")
    parser.add_argument("--out-dir", default="/tmp/opencode/w3bare",
                        help="transcript/log output dir (default: /tmp/opencode/w3bare)")
    parser.add_argument("--label", default="run", help="run label for filenames")
    parser.add_argument("--allow-competitor", action="store_true",
                        help=("run even if a Cascade window/process pre-exists, "
                              "label COMPETITOR-PRESENT; default is the spec-strict "
                              "BLOCKED-WINDOW-STATE abort before launch"))
    parser.add_argument("--kill-grace", type=float, default=5.0,
                        help="SIGTERM grace before SIGKILL to our group (default: 5)")
    parser.add_argument("--snapshot-interval", type=float, default=2.0,
                        help="read-only window snapshot interval while running (default: 2)")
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
    display = args.display or os.environ.get("DISPLAY") or ":0"
    out_dir = Path(args.out_dir)
    if not out_dir.is_absolute():
        out_dir = (Path.cwd() / out_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    stamp = datetime.now().strftime("%Y%m%dT%H%M%S")
    prefix = f"{stamp}_{sanitize_label(args.label)}"
    files = {
        "transcript": out_dir / f"{prefix}_transcript.txt",
        "stderr_stamped": out_dir / f"{prefix}.err.stamped",
        "stdout_stamped": out_dir / f"{prefix}.out.stamped",
        "summary_json": out_dir / f"{prefix}_summary.json",
    }

    summary = {
        "tool": "tools/bare_wake_check.py",
        "spec": "docs/waves/wave-03-spec.md I6",
        "started_wall": started_wall,
        "label": args.label,
        "binary": str(binary),
        "binary_exists": binary.exists(),
        "binary_executable": os.access(binary, os.X_OK) if binary.exists() else False,
        "repo_root_child_cwd": str(repo_root),
        "display": display,
        "timeout_s": args.timeout,
        "min_windows_threshold": args.min_windows,
        "allow_competitor": bool(args.allow_competitor),
        "input_policy": "none: no activation, no click/move/key events ever sent",
        "window_policy": "read-only listings only: wmctrl -l/-l -p, xwininfo -root -tree, pgrep -x cascade",
        "env_set": {"DISPLAY": display, "CASCADE_FPS_LOG": "1"},
        "env_stripped": [k for k in STRIP_ENV if k in os.environ],
        "load_before": None,
        "load_during": [],
        "load_after": None,
        "snapshot_before": None,
        "snapshots_during": [],
        "snapshot_after": None,
        "child_pid": None,
        "child_pgid": None,
        "child_exit": None,
        "cleanup": None,
        "records_count": 0,
        "parsed": {},
        "verdict": None,
        "verdict_reason": None,
        "window_state": None,
        "certifying_clean_desktop": None,
        "exit_code": None,
        "files": {k: str(v) for k, v in files.items()},
    }
    # Binary freshness label (informational; this tool never builds).
    try:
        summary["binary_mtime"] = datetime.fromtimestamp(
            binary.stat().st_mtime).astimezone().isoformat(timespec="seconds")
        summary["binary_mtime_epoch"] = binary.stat().st_mtime
    except OSError:
        summary["binary_mtime"] = None
        summary["binary_mtime_epoch"] = None
    play_rs = repo_root / "crates" / "mc189-game" / "src" / "play.rs"
    try:
        summary["play_rs_mtime_epoch"] = play_rs.stat().st_mtime
        summary["play_rs_path"] = str(play_rs)
        summary["binary_older_than_play_rs"] = (
            summary["binary_mtime_epoch"] is not None
            and summary["binary_mtime_epoch"] < summary["play_rs_mtime_epoch"])
    except OSError:
        summary["play_rs_mtime_epoch"] = None
        summary["binary_older_than_play_rs"] = None

    records = []
    records_lock = threading.Lock()

    def parse_records():
        fps_windows = []
        atlas = None
        atlas_fallback = None
        stream_windows = 0
        for rec in records:
            if rec["stream"] != "stderr":
                continue
            text = rec["text"]
            if atlas is None and "atlas built" in text:
                atlas = {"t_rel_s": rec["t_rel_s"], "wall": rec["wall"], "line": text}
            if atlas_fallback is None and "no usable asset tree" in text:
                atlas_fallback = {"t_rel_s": rec["t_rel_s"], "wall": rec["wall"], "line": text}
            if "cascade-stream:" in text:
                stream_windows += 1
            m = FPS_RE.search(text)
            if m:
                fps_windows.append({
                    "t_rel_s": rec["t_rel_s"], "wall": rec["wall"],
                    "frames": int(m.group("frames")),
                    "avg_ms": float(m.group("avg_ms")),
                    "fps": float(m.group("fps")),
                    "loaded_chunks": int(m.group("loaded")),
                    "prepared_chunks": int(m.group("prepared")),
                    "vertices": int(m.group("verts")),
                    "line": text,
                })
        return {
            "cascade_fps_windows": len(fps_windows),
            "fps_windows": fps_windows,
            "first_window_t_s": fps_windows[0]["t_rel_s"] if fps_windows else None,
            "first_window_fps": fps_windows[0]["fps"] if fps_windows else None,
            "first_window_avg_ms": fps_windows[0]["avg_ms"] if fps_windows else None,
            "window_times_s": [w["t_rel_s"] for w in fps_windows],
            "fps_values": [w["fps"] for w in fps_windows],
            "atlas_present": atlas is not None,
            "t_atlas_s": atlas["t_rel_s"] if atlas else None,
            "atlas_line": atlas["line"] if atlas else None,
            "atlas_wall": atlas["wall"] if atlas else None,
            "atlas_fallback_procedural": atlas_fallback,
            "cascade_stream_lines": stream_windows,
        }

    def write_outputs():
        summary["records_count"] = len(records)
        summary["parsed"] = parse_records()
        summary["finished_wall"] = wall_now()
        summary["elapsed_wall_s"] = round(time.monotonic() - t_start, 3)
        # Stamped logs.
        for stream_name, path in (("stderr", files["stderr_stamped"]),
                                  ("stdout", files["stdout_stamped"])):
            lines = []
            for rec in records:
                if rec["stream"] == stream_name:
                    lines.append(
                        f"[t+{rec['t_rel_s']:9.3f}s wall={rec['wall']}] {rec['text']}")
            path.write_text(("\n".join(lines) + "\n") if lines else "", encoding="utf-8")
        files["summary_json"].write_text(
            json.dumps(summary, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        # Human transcript with embedded before/after snapshots.
        out = []
        out.append("=== bare_wake_check transcript (Wave 3 I6) ===")
        out.append(f"label: {summary['label']}")
        out.append(f"started_wall: {summary['started_wall']}  finished_wall: {summary['finished_wall']}")
        out.append(f"binary: {summary['binary']} (exists={summary['binary_exists']} "
                   f"executable={summary['binary_executable']})")
        out.append(f"binary_mtime: {summary.get('binary_mtime')}  "
                   f"play_rs_mtime_epoch: {summary.get('play_rs_mtime_epoch')}  "
                   f"binary_older_than_play_rs: {summary.get('binary_older_than_play_rs')}")
        out.append(f"child_cwd(repo_root): {summary['repo_root_child_cwd']}")
        out.append(f"env: DISPLAY={display} CASCADE_FPS_LOG=1 stripped={summary['env_stripped']}")
        out.append(f"timeout_s: {args.timeout}  min_windows_threshold(spec I6 default 5): {args.min_windows}")
        out.append(f"allow_competitor: {summary['allow_competitor']}")
        out.append(f"input_policy: {summary['input_policy']}")
        out.append(f"window_policy: {summary['window_policy']}")
        out.append(f"child_pid: {summary['child_pid']}  child_pgid: {summary['child_pgid']}  "
                   f"child_exit: {summary['child_exit']}")
        out.append(f"cleanup: {summary['cleanup']}")
        out.append(f"records(stderr+stdout lines): {summary['records_count']}")

        def load_str(load):
            if not load:
                return "none"
            return f"wall={load.get('wall')} loadavg={load.get('loadavg')} raw={load.get('loadavg_raw')!r} pressure_io={load.get('pressure_io')!r}"

        out.append("--- load ---")
        out.append(f"before: {load_str(summary['load_before'])}")
        for i, ld in enumerate(summary["load_during"]):
            out.append(f"during[{i}]: {load_str(ld)}")
        out.append(f"after: {load_str(summary['load_after'])}")

        def dump_snapshot(title, snap):
            out.append(f"--- snapshot {title} ---")
            if snap is None:
                out.append("(none)")
                return
            out.append(f"wall: {snap.get('wall')} window_listing_ok={snap.get('window_listing_ok')} "
                       f"cascade_pids={snap.get('cascade_pids')}")
            out.append(f"cascade_windows: {json.dumps(snap.get('cascade_windows'), sort_keys=True)}")
            for name, rec in (snap.get("commands") or {}).items():
                out.append(f"[{name}] cmd={rec.get('cmd')} ok={rec.get('ok')} "
                           f"rc={rec.get('returncode')} error={rec.get('error')} "
                           f"missing_tool={rec.get('missing_tool')} elapsed_s={rec.get('elapsed_s')}")
                if rec.get("stdout"):
                    out.append(rec["stdout"].rstrip("\n"))
                if rec.get("stderr"):
                    out.append(f"(stderr)\n{rec['stderr'].rstrip(chr(10))}")

        dump_snapshot("BEFORE", summary["snapshot_before"])
        out.append("--- snapshots DURING (summary only) ---")
        for s in summary["snapshots_during"]:
            out.append(json.dumps(s, sort_keys=True))
        dump_snapshot("AFTER", summary["snapshot_after"])
        if summary.get("preexisting_pids_after_check") is not None:
            out.append(f"preexisting_pids_still_alive_after: {summary['preexisting_pids_after_check']}")
        out.append("--- stamped stderr ---")
        for rec in records:
            if rec["stream"] == "stderr":
                out.append(f"[t+{rec['t_rel_s']:9.3f}s wall={rec['wall']}] {rec['text']}")
        out.append("--- stamped stdout ---")
        for rec in records:
            if rec["stream"] == "stdout":
                out.append(f"[t+{rec['t_rel_s']:9.3f}s wall={rec['wall']}] {rec['text']}")
        p = summary["parsed"]
        out.append("--- parsed ---")
        out.append(f"atlas_present: {p['atlas_present']} t_atlas_s: {p['t_atlas_s']} "
                   f"atlas_wall: {p['atlas_wall']} atlas_line: {p['atlas_line']!r}")
        out.append(f"atlas_fallback_procedural: {p['atlas_fallback_procedural']}")
        out.append(f"cascade_fps_windows: {p['cascade_fps_windows']}  threshold: {args.min_windows}")
        out.append(f"first_window_t_s: {p['first_window_t_s']} first_window_fps: {p['first_window_fps']} "
                   f"first_window_avg_ms: {p['first_window_avg_ms']}")
        out.append(f"window_times_s: {p['window_times_s']}")
        out.append(f"fps_values: {p['fps_values']}")
        out.append(f"cascade_stream_lines(should be 0 bare): {p['cascade_stream_lines']}")
        out.append("--- verdict ---")
        out.append(f"verdict: {summary['verdict']}")
        out.append(f"verdict_reason: {summary['verdict_reason']}")
        out.append(f"window_state: {summary['window_state']}")
        out.append(f"competitor_present: {summary.get('competitor_present')}")
        out.append(f"our_window_distinguished: {summary.get('our_window_distinguished')}")
        out.append(f"our_window_evidence: {summary.get('our_window_evidence')}")
        out.append(f"certifying_clean_desktop: {summary['certifying_clean_desktop']}")
        out.append(f"exit_code: {summary['exit_code']} (0 PASS, 1 FAIL, 2 BLOCKED, 3 ERROR)")
        out.append(f"files: {json.dumps(summary['files'], sort_keys=True)}")
        files["transcript"].write_text("\n".join(out) + "\n", encoding="utf-8")
        # Console transcript.
        print("\n".join(out))

    def finish(verdict, reason, window_state, certifying, exit_code, competitor, distinguished, evidence):
        summary["verdict"] = verdict
        summary["verdict_reason"] = reason
        summary["window_state"] = window_state
        summary["certifying_clean_desktop"] = certifying
        summary["exit_code"] = exit_code
        summary["competitor_present"] = competitor
        summary["our_window_distinguished"] = distinguished
        summary["our_window_evidence"] = evidence
        write_outputs()
        return exit_code

    # ---- BEFORE snapshot: window-state labelling at start (spec I6). ----
    snap_env = dict(os.environ)
    snap_env["DISPLAY"] = display
    summary["load_before"] = read_load()
    before = snapshot_all("before", snap_env)
    summary["snapshot_before"] = before
    summary["load_before"] = before.get("load") or summary["load_before"]
    pre_pids = list(before["cascade_pids"])
    pre_cascade_wins = list(before["cascade_windows"])
    pre_winids = {w["winid"] for w in pre_cascade_wins}
    competitor = bool(pre_pids or pre_cascade_wins)
    listing_ok_before = bool(before["window_listing_ok"])

    if not listing_ok_before:
        return finish(
            "BLOCKED-WINDOW-STATE",
            "window_listing_unavailable_before_launch: neither wmctrl -l nor "
            "xwininfo -root -tree succeeded, so window state cannot be labelled",
            "UNKNOWN", False, 2, competitor, False,
            "no readable window list before launch")
    if competitor and not args.allow_competitor:
        return finish(
            "BLOCKED-WINDOW-STATE",
            "pre-existing Cascade window/process present and "
            "--allow-competitor not given (spec-strict abort, not launched)",
            "COMPETITOR-PRESENT-ABORTED", False, 2, True, False,
            f"pre_pids={pre_pids} pre_cascade_winids={sorted(pre_winids)}")
    if competitor and not pre_winids and not listing_ok_before:
        return finish(
            "BLOCKED-WINDOW-STATE",
            "competitor process present but no winids could be listed to "
            "distinguish our window from the competitor window",
            "COMPETITOR-PRESENT", False, 2, True, False,
            f"pre_pids={pre_pids}")

    if not summary["binary_exists"] or not summary["binary_executable"]:
        return finish(
            "ERROR",
            f"binary missing or not executable: {binary} (rebuild release first)",
            "COMPETITOR-PRESENT" if competitor else "CLEAN", False, 3,
            competitor, False, "not launched")

    # ---- Bare launch: zero input, own session/process group. ----
    child_env = dict(os.environ)
    for key in STRIP_ENV:
        child_env.pop(key, None)
    child_env["DISPLAY"] = display
    child_env["CASCADE_FPS_LOG"] = "1"

    proc = None
    threads = []
    our_winids = set()
    our_window_evidence = []
    t0 = time.monotonic()
    try:
        try:
            proc = subprocess.Popen(
                [str(binary)],
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                cwd=str(repo_root),
                env=child_env,
                start_new_session=True,
            )
        except OSError as exc:
            return finish("ERROR", f"launch failed: {exc}",
                          "COMPETITOR-PRESENT" if competitor else "CLEAN",
                          False, 3, competitor, False, "not launched")
        summary["child_pid"] = proc.pid
        # start_new_session => pgid == pid, verified before any signal.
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
        next_snap = t0 + 1.0  # first during-snapshot shortly after spawn
        next_load = t0 + 5.0
        while True:
            now = time.monotonic()
            if proc.poll() is not None:
                break
            if now >= deadline:
                break
            if now >= next_snap:
                snap = snapshot_all("during", snap_env, timeout_s=3.0)
                summ = snapshot_summary(snap, t0)
                summary["snapshots_during"].append(summ)
                cur_ids = {w["winid"] for w in snap["cascade_windows"]}
                new_ids = cur_ids - pre_winids
                pid_ids = {w["winid"] for w in snap["cascade_windows"]
                           if w.get("pid") == proc.pid}
                if new_ids:
                    our_winids |= new_ids
                    our_window_evidence.append(
                        f"t+{summ['t_rel_s']}s new_winids_vs_before={sorted(new_ids)}")
                if pid_ids:
                    our_winids |= pid_ids
                    our_window_evidence.append(
                        f"t+{summ['t_rel_s']}s winids_with_child_pid={sorted(pid_ids)}")
                next_snap = now + max(args.snapshot_interval, 0.2)
            if now >= next_load:
                summary["load_during"].append(read_load())
                next_load = now + 5.0
            time.sleep(0.1)

        # Final during-snapshot while the child is (usually) still alive,
        # so our winid is recorded before we signal our own group.
        if proc.poll() is None:
            snap = snapshot_all("during_end_before_kill", snap_env, timeout_s=3.0)
            summ = snapshot_summary(snap, t0)
            summary["snapshots_during"].append(summ)
            cur_ids = {w["winid"] for w in snap["cascade_windows"]}
            new_ids = cur_ids - pre_winids
            pid_ids = {w["winid"] for w in snap["cascade_windows"]
                       if w.get("pid") == proc.pid}
            if new_ids:
                our_winids |= new_ids
                our_window_evidence.append(
                    f"t+{summ['t_rel_s']}s new_winids_vs_before={sorted(new_ids)}")
            if pid_ids:
                our_winids |= pid_ids
                our_window_evidence.append(
                    f"t+{summ['t_rel_s']}s winids_with_child_pid={sorted(pid_ids)}")
        summary["load_during"].append(read_load())
    finally:
        # Cleanup always: kill ONLY our pid/process group.
        if proc is not None:
            try:
                summary["cleanup"] = terminate_our_group(proc, args.kill_grace)
            except Exception as exc:  # never mask the run, never kill others
                summary["cleanup"] = {"action": f"cleanup_exception:{exc!r}",
                                      "pgid": summary.get("child_pgid")}
            summary["child_exit"] = proc.poll()
            for th in threads:
                th.join(timeout=5.0)

    after = snapshot_all("after", snap_env)
    summary["snapshot_after"] = after
    summary["load_after"] = after.get("load")
    summary["preexisting_pids_after_check"] = (
        {pid: pid_alive(pid) for pid in pre_pids} if pre_pids else {})
    summary["our_winids"] = sorted(our_winids)

    parsed = parse_records()
    n_windows = parsed["cascade_fps_windows"]
    distinguished = bool(our_winids)
    if not distinguished and not competitor:
        # fps/stderr provenance is still exclusively our child's pipe;
        # absence of a listed winid in a clean run is labelled, not fatal.
        evidence_extra = ("no competitor pre-existed; stderr is our child's "
                          "own pipe; our winid was not separately listed")
        evidence = "; ".join(our_window_evidence + [evidence_extra])
        distinguished_for_verdict = True
    else:
        evidence = "; ".join(our_window_evidence) or "none observed"
        distinguished_for_verdict = distinguished

    if competitor and not distinguished_for_verdict:
        return finish(
            "BLOCKED-WINDOW-STATE",
            "competitor present and our window could not be distinguished "
            "(no new winid vs before snapshot and no winid with child pid)",
            "COMPETITOR-PRESENT", False, 2, True, False, evidence)
    if n_windows >= args.min_windows:
        window_state = "COMPETITOR-PRESENT" if competitor else "CLEAN"
        return finish(
            "PASS",
            f"{n_windows} cascade-fps windows >= threshold {args.min_windows}",
            window_state, (not competitor), 0, competitor,
            distinguished_for_verdict, evidence)
    if competitor:
        return finish(
            "FAIL-CONTENDED",
            f"{n_windows} cascade-fps windows < threshold {args.min_windows} "
            f"with a distinguishable competitor present; not a clean FAIL",
            "COMPETITOR-PRESENT", False, 1, True,
            distinguished_for_verdict, evidence)
    stall_note = ""
    if n_windows == 0:
        stall_note = (f" zero windows in {args.timeout:g}s; "
                      f"atlas_present={parsed['atlas_present']}")
    return finish(
        "FAIL-CLEAN",
        f"{n_windows} cascade-fps windows < threshold {args.min_windows}, "
        f"no competitor, log is this child's own stderr.{stall_note}",
        "CLEAN", True, 1, False, distinguished_for_verdict, evidence)


if __name__ == "__main__":
    sys.exit(main())
