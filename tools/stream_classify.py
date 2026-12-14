#!/usr/bin/env python3
"""Classify cascade-stream windows under the restated hitch bound.

Encodes docs/waves/wave-02-fps-runbook.md bound as restated in
docs/waves/wave-03-spec.md sections 5 and I7 (G1-G3 / D1 only; the
G4/G5/G6/D2 settle and cross-run oracles are not evaluated here).

Window definitions (spec section 5):
  * One window = one ``cascade-stream:`` line (120 frames, play.rs probe).
    ``cascade-stream-settled:`` and ``cascade-fps:`` lines are not windows.
  * w1 (the first parsed window) is excluded from every bound clause and
    from all aggregates; it is shown in the table as ``excluded-w1``.
  * Post-teleport = w2+.  No other teleport-window indexing is invented.
  * Streaming = ``jobs>0``; idle = ``jobs=0``.

Release clauses (budgeted streaming):
  G1  every post-teleport streaming window ``max_ms <= 75``
  G2  total streaming-window ``hitches>50ms <= 2`` per run (w2+ streaming)
  G3  idle windows excluded from G1/G2 but reported (count, worst,
      hitches); idle worst ``>90`` ms at load <3 is a HOST-ANOMALY
      flag, not a streaming FAIL.

Debug clauses (budgeted streaming):
  D1  every post-teleport streaming window ``max_ms <= 250`` AND no
      frame ``>=500`` ms in any post-teleport window, idle included
      (equivalently: every w2+ window ``max_ms < 500``).
      Debug hitches>50 is unbounded.

Load rule (spec section 5): a certifying run needs load1 <2.0 before
and <3.0 at every sample during; otherwise INCONCLUSIVE-contended.
This tool takes single load samples: ``--load1`` is the during-run
(maximum sampled) load1, so ``--load1 >= 3.0`` is INCONCLUSIVE
regardless of the bound clauses.  ``--load1-before`` is optional; when
supplied, ``>= 2.0`` is likewise INCONCLUSIVE-contended.  When no load
is supplied the bound verdict is still computed and the output marks
``load unknown`` (the run is then not certifying; see the load-note).

Usage:
    python3 tools/stream_classify.py [--profile release|debug]
                                     [--release|--debug]
                                     [--load1 FLOAT] [--load1-before FLOAT]
                                     [--json] [FILE|-]
    python3 tools/stream_classify.py --self-test

Input is FILE, or stdin when FILE is omitted or ``-``.

Exit codes:
  0  PASS (conclusive bound pass), or --self-test with all cases passing
  1  FAIL (a bound clause failed on a conclusive run),
     or --self-test with at least one case failing
  2  INCONCLUSIVE (contended load, or no post-w1 windows)
  3  ERROR (usage error, unreadable input file, bad --load value)
"""
import argparse
import json
import math
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

RELEASE_STREAM_MAX_MS = 75.0
RELEASE_STREAM_HITCH_BUDGET = 2
IDLE_HOST_ANOMALY_MS = 90.0  # idle worst strictly greater than this
DEBUG_STREAM_MAX_MS = 250.0
DEBUG_ANY_WINDOW_MAX_MS = 500.0  # any w2+ window max_ms >= this fails D1
LOAD_DURING_LIMIT = 3.0  # load1 >= this is INCONCLUSIVE-contended
LOAD_BEFORE_LIMIT = 2.0  # --load1-before >= this is INCONCLUSIVE-contended

EXIT_PASS = 0
EXIT_FAIL = 1
EXIT_INCONCLUSIVE = 2
EXIT_ERROR = 3

MARKER = "cascade-stream:"
SETTLED_MARKER = "cascade-stream-settled:"

RE_FRAMES = re.compile(r"\bframes=(\d+)")
RE_MAX_MS = re.compile(r"\bmax_ms=([0-9]+(?:\.[0-9]*)?)")
RE_HITCHES = re.compile(r"\bhitches>50ms=(\d+)")
RE_HITCHES_ALT = re.compile(r"\bhitches=(\d+)")
RE_JOBS = re.compile(r"\bjobs=([0-9]+(?:\.[0-9]*)?)")
RE_STREAM_MS = re.compile(r"\bstream_ms=([0-9]+(?:\.[0-9]*)?)")


@dataclass
class Window:
    number: int  # 1-based, in order of parsed cascade-stream lines
    line_no: int
    frames: int | None
    max_ms: float
    hitches: int
    hitches_derived: bool
    jobs: int
    stream_ms: float | None

    @property
    def is_streaming(self) -> bool:
        return self.jobs > 0

    @property
    def klass(self) -> str:
        if self.number == 1:
            return "excluded-w1"
        return "streaming" if self.is_streaming else "idle"


@dataclass
class Clause:
    name: str
    status: str  # PASS / FAIL / HOST-ANOMALY / NOT-APPLICABLE / UNKNOWN-LOAD / NO-DATA
    detail: str


@dataclass
class Result:
    profile: str
    windows: list
    malformed_lines: int
    load1: float | None
    load1_before: float | None
    streaming: list = field(default_factory=list)
    idle: list = field(default_factory=list)
    clauses: dict = field(default_factory=dict)
    contended_reasons: list = field(default_factory=list)
    verdict: str = "INCONCLUSIVE"  # PASS / FAIL / INCONCLUSIVE
    verdict_label: str = "INCONCLUSIVE"
    exit_code: int = EXIT_INCONCLUSIVE

    @property
    def host_anomaly(self) -> bool:
        clause = self.clauses.get("G3")
        return clause is not None and clause.status == "HOST-ANOMALY"

    @property
    def load_unknown(self) -> bool:
        return self.load1 is None and self.load1_before is None

    @staticmethod
    def _worst(windows):
        return max((w.max_ms for w in windows), default=None)

    @staticmethod
    def _hitches(windows):
        return sum(w.hitches for w in windows)

    def aggregates(self) -> dict:
        return {
            "streaming_count": len(self.streaming),
            "streaming_worst_ms": self._worst(self.streaming),
            "streaming_hitches": self._hitches(self.streaming),
            "idle_count": len(self.idle),
            "idle_worst_ms": self._worst(self.idle),
            "idle_hitches": self._hitches(self.idle),
        }

    def to_dict(self, source: str) -> dict:
        agg = self.aggregates()
        return {
            "profile": self.profile,
            "source": source,
            "load1": self.load1,
            "load1_before": self.load1_before,
            "load_unknown": self.load_unknown,
            "contended": bool(self.contended_reasons),
            "contended_reasons": list(self.contended_reasons),
            "windows_total": len(self.windows),
            "windows_excluded_w1": 1 if self.windows else 0,
            "malformed_stream_lines": self.malformed_lines,
            "streaming_windows_post_w1": agg["streaming_count"],
            "streaming_worst_ms": agg["streaming_worst_ms"],
            "streaming_hitches": agg["streaming_hitches"],
            "idle_windows_post_w1": agg["idle_count"],
            "idle_worst_ms": agg["idle_worst_ms"],
            "idle_hitches": agg["idle_hitches"],
            "host_anomaly": self.host_anomaly,
            "windows": [
                {
                    "window": w.number,
                    "class": w.klass,
                    "line": w.line_no,
                    "frames": w.frames,
                    "max_ms": w.max_ms,
                    "hitches>50ms": w.hitches,
                    "hitches_derived": w.hitches_derived,
                    "jobs": w.jobs,
                    "stream_ms": w.stream_ms,
                }
                for w in self.windows
            ],
            "clauses": {
                name: {"status": c.status, "detail": c.detail}
                for name, c in self.clauses.items()
            },
            "not_evaluated": ["G4", "G5", "G6", "D2"],
            "verdict": self.verdict,
            "verdict_label": self.verdict_label,
            "exit_code": self.exit_code,
        }


def parse_windows(text: str):
    windows = []
    malformed = 0
    for line_no, line in enumerate(text.splitlines(), start=1):
        if MARKER not in line or SETTLED_MARKER in line:
            continue
        max_match = RE_MAX_MS.search(line)
        jobs_match = RE_JOBS.search(line)
        if max_match is None or jobs_match is None:
            malformed += 1
            continue
        frames_match = RE_FRAMES.search(line)
        stream_match = RE_STREAM_MS.search(line)
        hitch_match = RE_HITCHES.search(line) or RE_HITCHES_ALT.search(line)
        max_ms = float(max_match.group(1))
        if hitch_match is not None:
            hitches = int(hitch_match.group(1))
            hitches_derived = False
        else:
            # Real probe lines always carry hitches>50ms=.  If a minimal
            # synthetic line omits it, the max alone bounds the count
            # only from below; use 1 when max>50 (flagged derived).
            hitches = 1 if max_ms > 50.0 else 0
            hitches_derived = True
        windows.append(
            Window(
                number=len(windows) + 1,
                line_no=line_no,
                frames=int(frames_match.group(1)) if frames_match else None,
                max_ms=max_ms,
                hitches=hitches,
                hitches_derived=hitches_derived,
                jobs=int(float(jobs_match.group(1))),
                stream_ms=float(stream_match.group(1)) if stream_match else None,
            )
        )
    return windows, malformed


def _fmt_ms(value) -> str:
    return "-" if value is None else f"{value:.1f}"


def _offenders(windows) -> str:
    return ",".join(f"w{w.number}" for w in windows) or "-"


def classify(windows, malformed_lines, profile, load1, load1_before) -> Result:
    result = Result(
        profile=profile,
        windows=list(windows),
        malformed_lines=malformed_lines,
        load1=load1,
        load1_before=load1_before,
    )
    post = result.windows[1:]  # w1 excluded; post-teleport = w2+
    result.streaming = [w for w in post if w.is_streaming]
    result.idle = [w for w in post if not w.is_streaming]
    agg = result.aggregates()
    clauses = {}

    if load1 is not None and load1 >= LOAD_DURING_LIMIT:
        result.contended_reasons.append(
            f"load1={load1:g} >= {LOAD_DURING_LIMIT:g} "
            "(spec section 5: <3.0 at every sample during)"
        )
    if load1_before is not None and load1_before >= LOAD_BEFORE_LIMIT:
        result.contended_reasons.append(
            f"load1-before={load1_before:g} >= {LOAD_BEFORE_LIMIT:g} "
            "(spec section 5: <2.0 before)"
        )

    if profile == "release":
        # G1: every post-teleport streaming window max_ms <= 75.
        bad_g1 = [w for w in result.streaming if w.max_ms > RELEASE_STREAM_MAX_MS]
        if not post:
            clauses["G1"] = Clause("G1", "NO-DATA", "no post-w1 windows")
        elif bad_g1:
            clauses["G1"] = Clause(
                "G1", "FAIL",
                f"streaming worst {_fmt_ms(agg['streaming_worst_ms'])} ms > "
                f"{RELEASE_STREAM_MAX_MS:.0f} ms cap; windows over cap: "
                f"{_offenders(bad_g1)}",
            )
        elif result.streaming:
            clauses["G1"] = Clause(
                "G1", "PASS",
                f"streaming worst {_fmt_ms(agg['streaming_worst_ms'])} ms "
                f"<= {RELEASE_STREAM_MAX_MS:.0f} ms cap "
                f"({len(result.streaming)} streaming windows w2+)",
            )
        else:
            clauses["G1"] = Clause(
                "G1", "PASS", "no streaming windows post-w1 (vacuous)"
            )

        # G2: total streaming-window hitches>50ms <= 2 per run.
        hitch_windows = [w for w in result.streaming if w.hitches > 0]
        if not post:
            clauses["G2"] = Clause("G2", "NO-DATA", "no post-w1 windows")
        elif agg["streaming_hitches"] <= RELEASE_STREAM_HITCH_BUDGET:
            clauses["G2"] = Clause(
                "G2", "PASS",
                f"streaming hitches>50ms total={agg['streaming_hitches']} "
                f"<= {RELEASE_STREAM_HITCH_BUDGET}/run"
                + (f" (in {_offenders(hitch_windows)})" if hitch_windows else ""),
            )
        else:
            clauses["G2"] = Clause(
                "G2", "FAIL",
                f"streaming hitches>50ms total={agg['streaming_hitches']} "
                f"> {RELEASE_STREAM_HITCH_BUDGET}/run budget "
                f"(in {_offenders(hitch_windows)})",
            )

        # G3: idle excluded from G1/G2, reported; >90 at load<3 flags.
        idle_worst = agg["idle_worst_ms"]
        idle_report = (
            f"idle count={agg['idle_count']}, worst={_fmt_ms(idle_worst)} ms, "
            f"hitches>50ms={agg['idle_hitches']} (excluded from G1/G2)"
        )
        if not post:
            clauses["G3"] = Clause("G3", "NO-DATA", "no post-w1 windows")
        elif idle_worst is not None and idle_worst > IDLE_HOST_ANOMALY_MS:
            if load1 is not None and load1 < LOAD_DURING_LIMIT:
                clauses["G3"] = Clause(
                    "G3", "HOST-ANOMALY",
                    f"{idle_report}; idle worst >{IDLE_HOST_ANOMALY_MS:.0f} ms "
                    f"at load1={load1:g} <3 = HOST-ANOMALY "
                    "(not a streaming FAIL)",
                )
            else:
                clauses["G3"] = Clause(
                    "G3", "UNKNOWN-LOAD",
                    f"{idle_report}; idle worst >{IDLE_HOST_ANOMALY_MS:.0f} ms "
                    "but load<3 not confirmed "
                    + (
                        f"(load1={load1:g})"
                        if load1 is not None
                        else "(load unknown)"
                    )
                    + " - HOST-ANOMALY requires load<3; still excluded, not a FAIL",
                )
        else:
            clauses["G3"] = Clause("G3", "PASS", idle_report)

        clauses["D1"] = Clause(
            "D1", "NOT-APPLICABLE", "debug clause; profile=release"
        )
        bound_pass = (
            clauses["G1"].status == "PASS" and clauses["G2"].status == "PASS"
        )
    else:  # debug
        clauses["G1"] = Clause(
            "G1", "NOT-APPLICABLE",
            "release clause; profile=debug (debug hitches>50 unbounded)",
        )
        clauses["G2"] = Clause(
            "G2", "NOT-APPLICABLE",
            "release clause; profile=debug (debug hitches>50 unbounded)",
        )
        clauses["G3"] = Clause(
            "G3", "NOT-APPLICABLE",
            "release clause; idle telemetry reported above, "
            "D1 no->=500 rule applies to idle windows",
        )
        bad_d1_stream = [
            w for w in result.streaming if w.max_ms > DEBUG_STREAM_MAX_MS
        ]
        bad_d1_any = [w for w in post if w.max_ms >= DEBUG_ANY_WINDOW_MAX_MS]
        if not post:
            clauses["D1"] = Clause("D1", "NO-DATA", "no post-w1 windows")
        elif not bad_d1_stream and not bad_d1_any:
            clauses["D1"] = Clause(
                "D1", "PASS",
                f"streaming worst {_fmt_ms(agg['streaming_worst_ms'])} ms "
                f"<= {DEBUG_STREAM_MAX_MS:.0f} ms and no w2+ window "
                f">= {DEBUG_ANY_WINDOW_MAX_MS:.0f} ms "
                f"(any-window worst {_fmt_ms(max((w.max_ms for w in post), default=None))} ms); "
                "debug hitches>50 unbounded",
            )
        else:
            parts = []
            if bad_d1_stream:
                parts.append(
                    f"streaming over {DEBUG_STREAM_MAX_MS:.0f} ms cap: "
                    f"{_offenders(bad_d1_stream)} "
                    f"(worst {_fmt_ms(agg['streaming_worst_ms'])} ms)"
                )
            if bad_d1_any:
                parts.append(
                    f"window(s) >= {DEBUG_ANY_WINDOW_MAX_MS:.0f} ms incl idle: "
                    f"{_offenders(bad_d1_any)}"
                )
            clauses["D1"] = Clause("D1", "FAIL", "; ".join(parts))
        bound_pass = clauses["D1"].status == "PASS"

    result.clauses = clauses

    if result.contended_reasons:
        result.verdict = "INCONCLUSIVE"
        result.verdict_label = "INCONCLUSIVE-contended"
        result.exit_code = EXIT_INCONCLUSIVE
    elif not post:
        result.verdict = "INCONCLUSIVE"
        result.verdict_label = (
            "INCONCLUSIVE (insufficient data: no post-w1 windows)"
        )
        result.exit_code = EXIT_INCONCLUSIVE
    elif bound_pass:
        result.verdict = "PASS"
        result.verdict_label = "PASS"
        result.exit_code = EXIT_PASS
    else:
        result.verdict = "FAIL"
        result.verdict_label = "FAIL"
        result.exit_code = EXIT_FAIL
    return result


def classify_text(text, profile, load1, load1_before) -> Result:
    windows, malformed = parse_windows(text)
    return classify(windows, malformed, profile, load1, load1_before)


def _window_notes(result: Result, window: Window) -> str:
    notes = []
    if window.number == 1:
        return "excluded-w1"
    if window.hitches_derived:
        notes.append("hitches-derived*")
    if result.profile == "release":
        if window.is_streaming and window.max_ms > RELEASE_STREAM_MAX_MS:
            notes.append(f"G1>{RELEASE_STREAM_MAX_MS:.0f}")
    else:
        if window.is_streaming and window.max_ms > DEBUG_STREAM_MAX_MS:
            notes.append(f"D1>{DEBUG_STREAM_MAX_MS:.0f}")
        if window.max_ms >= DEBUG_ANY_WINDOW_MAX_MS:
            notes.append(f"D1>={DEBUG_ANY_WINDOW_MAX_MS:.0f}")
    if (
        result.profile == "release"
        and not window.is_streaming
        and window.max_ms > IDLE_HOST_ANOMALY_MS
        and result.load1 is not None
        and result.load1 < LOAD_DURING_LIMIT
    ):
        notes.append(f"idle>{IDLE_HOST_ANOMALY_MS:.0f}")
    return ",".join(notes)


def render_table(result: Result, source: str) -> str:
    agg = result.aggregates()
    lines = []
    lines.append(
        f"stream_classify: profile={result.profile} source={source}"
    )
    if result.load1 is None and result.load1_before is None:
        lines.append("load1: unknown (no --load1 supplied)")
    else:
        load_parts = []
        if result.load1 is not None:
            load_parts.append(f"load1={result.load1:g}")
        if result.load1_before is not None:
            load_parts.append(f"load1-before={result.load1_before:g}")
        lines.append("load: " + ", ".join(load_parts))
    if result.contended_reasons:
        lines.append(
            "load: INCONCLUSIVE-contended - "
            + "; ".join(result.contended_reasons)
        )
    lines.append(
        f"windows: total={len(result.windows)} "
        f"excluded_w1={1 if result.windows else 0} "
        f"streaming_post_w1={agg['streaming_count']} "
        f"idle_post_w1={agg['idle_count']} "
        f"malformed_stream_lines={result.malformed_lines}"
    )
    lines.append("")
    lines.append(
        f"{'win':>4} {'class':<13} {'frames':>6} {'max_ms':>9} "
        f"{'hitches>50ms':>12} {'jobs':>6} {'stream_ms':>10}  notes"
    )
    if not result.windows:
        lines.append("  (no cascade-stream windows parsed)")
    for window in result.windows:
        lines.append(
            f"{window.number:>4} {window.klass:<13} "
            f"{window.frames if window.frames is not None else '-':>6} "
            f"{window.max_ms:>9.1f} {window.hitches:>12} "
            f"{window.jobs:>6} "
            f"{window.stream_ms if window.stream_ms is None else format(window.stream_ms, '.1f'):>10}  "
            f"{_window_notes(result, window)}"
        )
    if any(w.hitches_derived for w in result.windows):
        lines.append(
            "* hitches derived as 1 if max_ms>50 else 0 (hitches>50ms field absent)"
        )
    lines.append("")
    lines.append(
        f"streaming (w2+, jobs>0): count={agg['streaming_count']}, "
        f"worst={_fmt_ms(agg['streaming_worst_ms'])} ms, "
        f"hitches>50ms={agg['streaming_hitches']}"
    )
    lines.append(
        f"idle (w2+, jobs=0): count={agg['idle_count']}, "
        f"worst={_fmt_ms(agg['idle_worst_ms'])} ms, "
        f"hitches>50ms={agg['idle_hitches']}"
    )
    lines.append("")
    for name in ("G1", "G2", "G3", "D1"):
        clause = result.clauses[name]
        lines.append(f"{name}: {clause.status} - {clause.detail}")
    lines.append(
        "G4/G5/G6/D2: NOT-EVALUATED - settle/cross-run oracles, "
        "outside the G1-G3/D1 stream-window clauses encoded here"
    )
    if result.host_anomaly:
        lines.append(
            "HOST-ANOMALY: idle worst >90 ms at load<3 "
            "(reported under G3; not a streaming FAIL)"
        )
    if result.load_unknown and result.verdict in ("PASS", "FAIL"):
        lines.append(
            "load-note: load unknown - bound verdict shown; a certifying "
            "run per spec section 5 also needs load1 <2.0 before and "
            "<3.0 at every sample during"
        )
    lines.append(f"VERDICT: {result.verdict_label}")
    return "\n".join(lines)


# --self-test ---------------------------------------------------------------

def _win(max_ms, hitches, jobs, stream_ms=100.0):
    return (max_ms, hitches, jobs, stream_ms)


def _render(windows) -> str:
    lines = []
    for max_ms, hitches, jobs, stream_ms in windows:
        lines.append(
            f"cascade-stream: frames=120 max_ms={max_ms:.1f} "
            f"hitches>50ms={hitches} jobs={jobs} stream_ms={stream_ms:.1f} "
            "pending_gen=0 pending_prep=0 pending_reprep=0 loaded=49 prepared=49"
        )
    return "\n".join(lines) + "\n"


# Each case: name, profile, windows (w1 first), load1, load1-before,
# expected verdict, expected exit code, expected clause statuses,
# expected host_anomaly, expected aggregates (subset).
def _self_test_cases():
    w1 = _win(138.2, 7, 119, 1915.2)  # warm-up, always excluded
    return [
        {
            "name": "clean-pass",
            "profile": "release",
            "windows": [w1, _win(47.8, 0, 49), _win(32.0, 0, 0, 0.2),
                        _win(60.0, 1, 26)],
            "load1": 1.0, "load1_before": None,
            "verdict": "PASS", "exit": EXIT_PASS,
            "clauses": {"G1": "PASS", "G2": "PASS", "G3": "PASS"},
            "host_anomaly": False,
            "agg": {"streaming_worst_ms": 60.0, "streaming_hitches": 1,
                    "idle_worst_ms": 32.0},
        },
        {
            "name": "streaming-76ms-fail",
            "profile": "release",
            "windows": [w1, _win(76.0, 1, 60)],
            "load1": 1.0, "load1_before": None,
            "verdict": "FAIL", "exit": EXIT_FAIL,
            "clauses": {"G1": "FAIL", "G2": "PASS"},
            "host_anomaly": False, "agg": {"streaming_worst_ms": 76.0},
        },
        {
            "name": "streaming-80ms-fail",
            "profile": "release",
            "windows": [w1, _win(80.0, 0, 60)],
            "load1": 1.0, "load1_before": None,
            "verdict": "FAIL", "exit": EXIT_FAIL,
            "clauses": {"G1": "FAIL", "G2": "PASS"},
            "host_anomaly": False, "agg": {"streaming_worst_ms": 80.0},
        },
        {
            "name": "streaming-71.6-pass",
            "profile": "release",
            "windows": [w1, _win(71.6, 2, 60, 866.8)],
            "load1": 1.0, "load1_before": None,
            "verdict": "PASS", "exit": EXIT_PASS,
            "clauses": {"G1": "PASS", "G2": "PASS"},
            "host_anomaly": False,
            "agg": {"streaming_worst_ms": 71.6, "streaming_hitches": 2},
        },
        {
            "name": "release-boundary-75.0-pass",
            "profile": "release",
            "windows": [w1, _win(75.0, 0, 60)],
            "load1": 1.0, "load1_before": None,
            "verdict": "PASS", "exit": EXIT_PASS,
            "clauses": {"G1": "PASS"},
            "host_anomaly": False, "agg": {"streaming_worst_ms": 75.0},
        },
        {
            "name": "streaming-hitches-3-fail",
            "profile": "release",
            "windows": [w1, _win(60.0, 1, 20), _win(55.0, 1, 20),
                        _win(70.0, 1, 20)],
            "load1": 1.0, "load1_before": None,
            "verdict": "FAIL", "exit": EXIT_FAIL,
            "clauses": {"G1": "PASS", "G2": "FAIL"},
            "host_anomaly": False, "agg": {"streaming_hitches": 3},
        },
        {
            "name": "idle-61.8ms-excluded-pass",
            "profile": "release",
            "windows": [w1, _win(40.0, 0, 20), _win(61.8, 1, 0, 0.2)],
            "load1": 1.0, "load1_before": None,
            "verdict": "PASS", "exit": EXIT_PASS,
            "clauses": {"G1": "PASS", "G2": "PASS", "G3": "PASS"},
            "host_anomaly": False,
            "agg": {"idle_count": 1, "idle_worst_ms": 61.8,
                    "idle_hitches": 1, "streaming_hitches": 0},
        },
        {
            "name": "idle-hitches-excluded-from-G2",
            "profile": "release",
            "windows": [w1, _win(40.0, 0, 20), _win(70.0, 5, 0, 0.2)],
            "load1": 1.0, "load1_before": None,
            "verdict": "PASS", "exit": EXIT_PASS,
            "clauses": {"G1": "PASS", "G2": "PASS"},
            "host_anomaly": False,
            "agg": {"streaming_hitches": 0, "idle_hitches": 5},
        },
        {
            "name": "idle-only-hitch-host-anomaly-pass",
            "profile": "release",
            "windows": [w1, _win(40.0, 0, 20), _win(95.0, 1, 0, 0.2)],
            "load1": 1.0, "load1_before": None,
            "verdict": "PASS", "exit": EXIT_PASS,
            "clauses": {"G1": "PASS", "G2": "PASS", "G3": "HOST-ANOMALY"},
            "host_anomaly": True, "agg": {"idle_worst_ms": 95.0},
        },
        {
            "name": "idle-90.0-boundary-no-anomaly",
            "profile": "release",
            "windows": [w1, _win(40.0, 0, 20), _win(90.0, 1, 0, 0.2)],
            "load1": 1.0, "load1_before": None,
            "verdict": "PASS", "exit": EXIT_PASS,
            "clauses": {"G3": "PASS"},
            "host_anomaly": False, "agg": {"idle_worst_ms": 90.0},
        },
        {
            "name": "idle-over-90-load-unknown-no-anomaly",
            "profile": "release",
            "windows": [w1, _win(40.0, 0, 20), _win(95.0, 1, 0, 0.2)],
            "load1": None, "load1_before": None,
            "verdict": "PASS", "exit": EXIT_PASS,
            "clauses": {"G3": "UNKNOWN-LOAD"},
            "host_anomaly": False, "agg": {"idle_worst_ms": 95.0},
        },
        {
            "name": "load-ge-3-inconclusive",
            "profile": "release",
            "windows": [w1, _win(40.0, 0, 20)],
            "load1": 3.0, "load1_before": None,
            "verdict": "INCONCLUSIVE", "exit": EXIT_INCONCLUSIVE,
            "clauses": {"G1": "PASS", "G2": "PASS"},
            "host_anomaly": False, "agg": {},
        },
        {
            "name": "load-contended-overrides-bound-fail",
            "profile": "release",
            "windows": [w1, _win(80.0, 0, 20)],
            "load1": 4.0, "load1_before": None,
            "verdict": "INCONCLUSIVE", "exit": EXIT_INCONCLUSIVE,
            "clauses": {"G1": "FAIL"},
            "host_anomaly": False, "agg": {},
        },
        {
            "name": "load-before-ge-2-inconclusive",
            "profile": "release",
            "windows": [w1, _win(40.0, 0, 20)],
            "load1": 2.2, "load1_before": 2.5,
            "verdict": "INCONCLUSIVE", "exit": EXIT_INCONCLUSIVE,
            "clauses": {"G1": "PASS"},
            "host_anomaly": False, "agg": {},
        },
        {
            "name": "window1-exclusion",
            "profile": "release",
            "windows": [_win(800.0, 99, 119, 2000.0), _win(40.0, 0, 20),
                        _win(30.0, 0, 0, 0.2)],
            "load1": 1.0, "load1_before": None,
            "verdict": "PASS", "exit": EXIT_PASS,
            "clauses": {"G1": "PASS", "G2": "PASS"},
            "host_anomaly": False,
            "agg": {"streaming_worst_ms": 40.0, "streaming_hitches": 0,
                    "streaming_count": 1},
        },
        {
            "name": "debug-streaming-249-pass",
            "profile": "debug",
            "windows": [w1, _win(249.0, 5, 60), _win(120.0, 2, 0, 0.2)],
            "load1": 1.0, "load1_before": None,
            "verdict": "PASS", "exit": EXIT_PASS,
            "clauses": {"D1": "PASS"},
            "host_anomaly": False, "agg": {"streaming_worst_ms": 249.0},
        },
        {
            "name": "debug-idle-500-fail",
            "profile": "debug",
            "windows": [w1, _win(100.0, 1, 20), _win(500.0, 1, 0, 0.2)],
            "load1": 1.0, "load1_before": None,
            "verdict": "FAIL", "exit": EXIT_FAIL,
            "clauses": {"D1": "FAIL"},
            "host_anomaly": False, "agg": {"idle_worst_ms": 500.0},
        },
        {
            "name": "debug-streaming-251-fail",
            "profile": "debug",
            "windows": [w1, _win(251.0, 3, 60)],
            "load1": 1.0, "load1_before": None,
            "verdict": "FAIL", "exit": EXIT_FAIL,
            "clauses": {"D1": "FAIL"},
            "host_anomaly": False, "agg": {"streaming_worst_ms": 251.0},
        },
        {
            "name": "debug-idle-300-pass",
            "profile": "debug",
            "windows": [w1, _win(100.0, 1, 20), _win(300.0, 1, 0, 0.2)],
            "load1": 1.0, "load1_before": None,
            "verdict": "PASS", "exit": EXIT_PASS,
            "clauses": {"D1": "PASS"},
            "host_anomaly": False, "agg": {"idle_worst_ms": 300.0},
        },
        {
            "name": "no-post-w1-inconclusive",
            "profile": "release",
            "windows": [w1],
            "load1": 1.0, "load1_before": None,
            "verdict": "INCONCLUSIVE", "exit": EXIT_INCONCLUSIVE,
            "clauses": {"G1": "NO-DATA", "G2": "NO-DATA"},
            "host_anomaly": False, "agg": {"streaming_count": 0},
        },
    ]


def run_self_test() -> int:
    passed = 0
    cases = _self_test_cases()
    for case in cases:
        result = classify_text(
            _render(case["windows"]),
            case["profile"],
            case["load1"],
            case["load1_before"],
        )
        problems = []
        if result.verdict != case["verdict"]:
            problems.append(
                f"verdict {result.verdict} != {case['verdict']}"
            )
        if result.exit_code != case["exit"]:
            problems.append(f"exit {result.exit_code} != {case['exit']}")
        for name, status in case["clauses"].items():
            got = result.clauses[name].status if name in result.clauses else None
            if got != status:
                problems.append(f"{name} {got} != {status}")
        if result.host_anomaly != case["host_anomaly"]:
            problems.append(
                f"host_anomaly {result.host_anomaly} != {case['host_anomaly']}"
            )
        agg = result.aggregates()
        for key, value in case["agg"].items():
            if agg.get(key) != value:
                problems.append(f"{key} {agg.get(key)} != {value}")
        if case["load1"] is None and not result.load_unknown:
            problems.append("load_unknown False != True")
        if problems:
            print(
                f"SELF-TEST: {case['name']}: FAIL "
                f"({'; '.join(problems)}; verdict={result.verdict_label}, "
                f"profile={case['profile']}, load1={case['load1']})"
            )
        else:
            passed += 1
            print(
                f"SELF-TEST: {case['name']}: PASS "
                f"(verdict={result.verdict_label}, profile={case['profile']}, "
                f"load1={case['load1']})"
            )
    print(f"SELF-TEST SUMMARY: {passed}/{len(cases)} passed")
    if passed == len(cases):
        print("SELF-TEST: PASS")
        return EXIT_PASS
    print("SELF-TEST: FAIL")
    return EXIT_FAIL


# CLI -----------------------------------------------------------------------

class _Parser(argparse.ArgumentParser):
    def error(self, message):  # usage errors exit 3, distinct from 2
        self.print_usage(sys.stderr)
        self.exit(EXIT_ERROR, f"{self.prog}: error: {message}\n")


def _load_value(text: str) -> float:
    try:
        value = float(text)
    except ValueError:
        raise argparse.ArgumentTypeError(f"invalid load value: {text!r}")
    if not math.isfinite(value) or value < 0:
        raise argparse.ArgumentTypeError(
            f"load value must be finite and >= 0: {text!r}"
        )
    return value


def _build_parser() -> _Parser:
    parser = _Parser(
        description=(
            "Classify cascade-stream windows under the restated bound "
            "(wave-03 spec section 5: G1-G3 release, D1 debug)."
        )
    )
    parser.add_argument(
        "input", nargs="?", default=None,
        help="log file to classify; omit or pass - to read stdin",
    )
    parser.add_argument(
        "--profile", choices=("release", "debug"), default=None,
        help="bound profile (default: release)",
    )
    parser.add_argument("--release", action="store_true",
                        help="shortcut for --profile release")
    parser.add_argument("--debug", action="store_true",
                        help="shortcut for --profile debug")
    parser.add_argument(
        "--load1", "--load", dest="load1", type=_load_value, default=None,
        metavar="FLOAT",
        help="during-run (maximum sampled) load1; >=3.0 is "
             "INCONCLUSIVE-contended. Omit to mark load unknown.",
    )
    parser.add_argument(
        "--load1-before", dest="load1_before", type=_load_value,
        default=None, metavar="FLOAT",
        help="optional before-run load1; >=2.0 is INCONCLUSIVE-contended",
    )
    parser.add_argument("--json", action="store_true",
                        help="emit a JSON object instead of the plain table")
    parser.add_argument("--self-test", action="store_true",
                        help="run synthetic self-test cases and exit")
    return parser


def main(argv=None) -> int:
    parser = _build_parser()
    args = parser.parse_args(argv)

    if args.release and args.debug:
        parser.error("--release and --debug are mutually exclusive")
    profile_from_flag = None
    if args.release:
        profile_from_flag = "release"
    elif args.debug:
        profile_from_flag = "debug"
    if (
        args.profile is not None
        and profile_from_flag is not None
        and args.profile != profile_from_flag
    ):
        parser.error("--profile conflicts with --release/--debug")
    profile = args.profile or profile_from_flag or "release"

    if args.self_test:
        return run_self_test()

    if args.input is None or args.input == "-":
        if args.input is None and sys.stdin.isatty():
            parser.error(
                "no input: pass a log FILE or pipe log text on stdin "
                "(or use --self-test)"
            )
        source = "<stdin>"
        text = sys.stdin.read()
    else:
        source = args.input
        try:
            text = Path(args.input).read_text(
                encoding="utf-8", errors="replace"
            )
        except OSError as exc:
            print(f"ERROR: cannot read {args.input}: {exc}", file=sys.stderr)
            return EXIT_ERROR

    result = classify_text(text, profile, args.load1, args.load1_before)
    if args.json:
        print(json.dumps(result.to_dict(source), indent=2, sort_keys=False))
    else:
        print(render_table(result, source))
    return result.exit_code


if __name__ == "__main__":
    raise SystemExit(main())
