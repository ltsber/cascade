# Wave 3 — R4 review verdict (I7 stream classifier + I8 FPS harness)

Reviewer R4 of Wave 3 (`docs/waves/wave-03-spec.md` §§R4, 5, I7, I8).
Read-only on code; this file is the only write. No cargo run (other agents
measuring FPS on this host); all checks below are python/grep/stdin against
the real logs. No live Cascade run was relaunched by R4.

**Overall: I7 PASS · I8 PASS (with notes/tickets below).**
The notes do not change either verdict, but T2/PERF must read §A3 (walk2
adjudication), §B3 (loaded-growth anomaly) and §B4 (tickets) before relying
on either tool for certifying runs.

Files audited (`git status` at review time): NEW `tools/stream_classify.py`,
NEW `tools/fps_harness.py` — each exactly its spec-owned file (see §C).

---

## A. I7 — `tools/stream_classify.py`

### A1. Clause-by-clause encoding audit vs spec §5

Spec §5 restated bound (`wave-03-spec.md:113-139`): window = one
`cascade-stream:` line; w1 excluded; post-teleport = w2+; streaming =
`jobs>0`, idle = `jobs=0`; certifying load <2.0 before / <3.0 at every
sample during / no competitor, else INCONCLUSIVE-contended. Release G1
streaming `max_ms ≤ 75`, G2 streaming `hitches>50ms ≤ 2`/run, G3 idle
excluded+reported with idle worst >90 at load <3 = HOST-ANOMALY (not a
FAIL). Debug D1: streaming `max_ms ≤ 250` and no frame ≥500 in any
post-teleport window incl. idle; debug hitches unbounded.

| Clause | Code | Audit result |
|---|---|---|
| Window = `cascade-stream:` only; `cascade-stream-settled:`/`cascade-fps:` not windows | `parse_windows` L202-238: requires `MARKER` present and `SETTLED_MARKER` absent, parses `max_ms`+`jobs`; regexes L78-83 | Correct. Settled line cannot match (`cascade-stream:` ≠ `cascade-stream-settled:`) and is double-guarded. Verified live: settled+fps lines in stdin test ignored. |
| w1 excluded from every clause/aggregate | L257 `post = windows[1:]`; streaming/idle/D1-any all derive from `post`; w1 row shown as `excluded-w1` (L103-105, notes suppressed L429-430) | Correct. Self-test `window1-exclusion` (w1 800 ms/99 hitches ignored) + R4 stdin tests confirm. |
| streaming = `jobs>0`, idle = `jobs=0` | L97-99, L258-259 | Correct. |
| G1 ≤75 (release) | L276: FAIL iff `max_ms > 75.0` | Correct incl. boundary: 75.0 PASS / 75.1 FAIL (R4 stdin, §A2). |
| G2 ≤2 streaming hitches/run (release) | L299-315: sums `hitches` over streaming post-w1 only | Correct: exactly 2 PASS, 3 FAIL; idle hitches never counted (self-tests `idle-hitches-excluded-from-G2`, `idle-61.8ms-excluded-pass`). |
| G3 idle excluded, reported; >90 @load<3 = HOST-ANOMALY flag, not FAIL | L317-346: report string count/worst/hitches; anomaly iff `idle_worst > 90.0` **and** confirmed `load1 < 3.0`; overall `bound_pass` = G1∧G2 only (L351-353) | Correct incl. strictness: 90.0 no flag / 90.1 flag (R4 stdin @load 2.9 → `HOST-ANOMALY` line, verdict still PASS, exit 0). Idle >90 with load unknown/≥3 → `UNKNOWN-LOAD`, still excluded, not FAIL — correct because §5 G3 requires the load<3 condition. |
| D1 debug ≤250 streaming + none ≥500 incl. idle | L368-396: streaming FAIL iff `>250.0`; any-post FAIL iff `>=500.0` | Correct incl. boundaries: 250.0 PASS / 250.1 FAIL; idle 300 PASS; idle 499.9 PASS / idle 500.0 FAIL (R4 stdin). Spec §I7 case "debug idle 500 fail" present. |
| Debug hitches unbounded | debug branch L354-397 evaluates D1 only (G1/G2/G3 `NOT-APPLICABLE`) | Correct. |
| Load ≥3 during → INCONCLUSIVE-contended, never PASS/FAIL | L263-267 sets contended reason; L401-404 verdict override before bound pass/fail; contended also overrides a bound FAIL (self-test `load-contended-overrides-bound-fail`) | Correct. Exact boundaries tested by R4: load1 3.0 → INCONCLUSIVE exit 2; 2.99 → PASS. |
| Load before ≥2 → INCONCLUSIVE-contended | optional `--load1-before`, L268-272 (`>= 2.0`) | Correct: 2.0 → INCONCLUSIVE, 1.99 → PASS (R4 stdin). Tool takes single samples; caller supplies max-during as `--load1` (documented L29-36). |
| Vacuous cases | no streaming post-w1 → G1 PASS "(vacuous)" L293-296, G2 PASS on 0; no post-w1 at all → clauses `NO-DATA`, verdict INCONCLUSIVE exit 2 (L277-278, L405-410) | Correct. Empty input and only-w1 both → INCONCLUSIVE exit 2 (R4 stdin). Note for PERF: an idle-only log PASSes vacuously — streaming count is printed, so a walk-env-misset run is visible, not silent. |
| Derived-hitch fallback flagging | hitches field absent → derived `1 if max_ms>50 else 0`, `hitches_derived=True` (L220-225); per-window `hitches-derived*` note (L431-432) + table footnote (L495-498) + JSON bool (L185) | Correctly flagged. R4 stdin: 3 derived streaming windows @60 ms → G2 FAIL (3>2), notes shown. Real probe always emits the field (`play.rs:844`), so fallback only affects synthetic inputs; it undercounts multi-hitch windows (derived 1 regardless of true count) — acceptable, flagged, see ticket I7-M3. |
| G4/G5/G6/D2 | explicitly `NOT-EVALUATED` (L195, L514-517); JSON `not_evaluated` | Correct scope: spec §I7 requires G1–G3/D1 from the classifier; settle/cross-run oracles stay with PERF/T2 hand-checks (§5 last line). Not a gap. |
| Exit codes | 0 PASS / 1 FAIL / 2 INCONCLUSIVE / 3 ERROR (usage distinct, L804-807); usage/load validation finite ≥0 (L810-819) | Correct; verified on every R4 run below. |

Load-absent behaviour (audited explicitly): with neither `--load1` nor
`--load1-before`, the tool still computes the bound verdict (PASS exit 0 /
FAIL exit 1) and prints `load1: unknown` + a load-note stating a certifying
run also needs <2.0 before / <3.0 during (L458-459, L523-528). This is a
documented caller-contract, not spec §5 certifying semantics by itself —
see ticket I7-M1. With load supplied ≥ thresholds the verdict is correctly
forced INCONCLUSIVE-contended regardless of bound clauses.

Malformed `cascade-stream:` lines (missing `max_ms`/`jobs`) are dropped,
counted and printed (`malformed_stream_lines`, L210-212) but do not gate
the verdict (R4 stdin: malformed 999 ms line counted, run PASSes on the
well-formed windows). Real probe lines are always well-formed; §5 requires
PERF/T2 to hand-check one window per run against the raw line, which
covers this. Ticket I7-M2 (non-blocking).

### A2. `--self-test` and R4 independent boundary tests

`python3 tools/stream_classify.py --self-test` → **20/20 passed, exit 0**
(verbatim run by R4). It contains every case spec §I7 names — idle 61.8 ms
excluded (pass), streaming 71.6 pass, streaming 80 fail, streaming hitches
3 fail, debug idle 500 fail, debug streaming 249 pass — plus boundaries
(75.0 pass, idle 90.0 no-anomaly), load rules (≥3.0, before ≥2.0, contended
overrides FAIL), w1 exclusion, vacuous/no-data, debug idle 300 pass.

R4 independently re-tested via stdin (fresh inputs, not the self-test's):
streaming 75.0 PASS exit 0 / 75.1 FAIL exit 1 (G1); idle 90.0 PASS no-flag /
idle 90.1 @load1=2.9 PASS + HOST-ANOMALY flag / idle 90.1 load-absent PASS
with G3 UNKNOWN-LOAD (no anomaly claimed); debug idle 500 FAIL exit 1 /
debug streaming 250.0 PASS / 250.1 FAIL / debug idle 499.9 PASS; load1=3.0
INCONCLUSIVE exit 2 / 2.99 PASS; before=2.0 INCONCLUSIVE / 1.99 PASS;
G2 exactly-2 PASS; idle-only vacuous PASS; empty and w1-only INCONCLUSIVE;
derived-hitch x3 FAIL with flags; settled/fps lines ignored; malformed line
counted. All match §5 exactly. `--help` exits 0; `py_compile` OK.

### A3. Real-log adjudication — walk2 (binding reading for T2/PERF1/PERF2)

Classifier on the real PERF2 logs (loads from `wave-02-perf2.md` §2.1):

```
walk2 (--load1 2.20 --load1-before 1.38): 43 windows, 6 streaming post-w1
  w6 streaming 71.6 ms / hitches 2 / jobs 60 / stream_ms 866.8  (hand-checked
  vs raw line PERF2 §2.3 — identical)
  G1 PASS (71.6 ≤ 75) · G2 PASS (2 ≤ 2) · G3 PASS (idle worst 61.8, n=36)
  VERDICT: PASS, exit 0
walk1: G1 PASS (worst 49.1) · G2 PASS (0) · VERDICT PASS
idle1: G1 PASS (sole streaming w2 32.0) · G2 PASS · G3 PASS (idle worst
  59.5, n=27) · VERDICT PASS
legacy p1_rel_legacy0.err (JOBS=0, /tmp/opencode/t2w2/): G1 FAIL
  (streaming worst 896.9 ms; over-cap w2,w4,w6,w8) · G2 FAIL (4 > 2) ·
  VERDICT FAIL, exit 1   [run without load args to expose bound clauses;
  its .load.txt shows before-load 2.31, so as a certifying run it would
  be INCONCLUSIVE-contended — the bound FAIL is the regression signal]
```

**Adjudication.** Spec §I7 Accept text says walk2 classifies as
"FAIL-G1/G2-historical-note", but its own gloss says "71.6 ≤75 passes G1".
That label is a drafting error in §I7; the classifier is right and the
spec label is wrong. Reasoning, from the two authoritative texts:

1. Spec §5 (`wave-03-spec.md:113-131`) **is** the contract I7 must encode
   (spec §4: "bound text is §5 of this spec = contract"). §5 derives the
   75 ms cap explicitly from walk2: "worst-case stack ≈62+14 ≈76 ms → cap
   75 (**observed worst stack 71.6, PERF2 walk2 w6**)". G1 = ≤75,
   G2 = ≤2. Walk2's numbers (71.6, 2 streaming hitches in w6) satisfy
   both, and its loads (before 1.38, max during 2.20, no competitor)
   satisfy the certifying rule, so no INCONCLUSIVE escape applies.
2. `wave-02-perf2.md` §5.1's FAIL-stated verdict is under the **old**
   bound (wave-01 §5.6.4: streaming `max≤60`, hitches≥2-in-streaming =
   FAIL; walk2 w6 71.6 >60 with 2 hitches breaches both). Spec §5
   sentence 1: "Historical texts are **not** rewritten" — PERF2's
   historical FAIL stands, unedited, as a statement about the old bound.
3. §I7's gloss resolves its own contradiction: "the run is reported under
   the *new* bound with its raw numbers shown (classifier never rewrites
   history, it just applies current rules)". Applying current rules to
   71.6/2 yields PASS G1/G2 with raw numbers displayed — exactly what the
   classifier prints (w6 row + G1/G2 detail strings).

**Binding instruction for T2/PERF (unambiguous):** expect and report
walk2 as **PASS-G1/G2 under the restated §5 bound** (exit 0 with
`--load1 2.20 --load1-before 1.38`), citing w6 in prose in dual form:
"71.6 ms / 2 hitches — FAIL under the superseded wave-2 bound
(PERF2 §5.1 FAIL-stated, historical, unedited), PASS under restated §5
(G1≤75, G2≤2)". Do **not** expect or manufacture a FAIL-G1/G2 classifier
verdict for walk2; a classifier emitting FAIL here would be buggy.
Runbook §8.2 as landed by I1 carries the same §5 text (spot-checked:
`wave-02-fps-runbook.md:517-539`), corroborating this reading.

**I7 verdict: PASS.** Minor tickets (non-blocking):
I7-M1 load-absent still yields PASS/FAIL exit codes — T2/PERF **must**
always pass `--load1` (max sampled during) and `--load1-before`; consider
a future `--require-load` flag. I7-M2 malformed-line count doesn't gate
the verdict (count is printed). I7-M3 derived-hitch fallback undercounts
multi-hitch synthetic lines (flagged; real probe immune).

---

## B. I8 — `tools/fps_harness.py`

### B1. Code audit

| Area | Code | Audit result |
|---|---|---|
| Winid resolution: pid-match or elimination, never foreign | L776-798: candidates from merged `wmctrl -l`/`-l -p`/`xwininfo` snapshot (L198-242, hex-normalised L91-95, pid merged from `-l -p`). Exactly 1 pid-match → chosen; >1 pid-match → blocked; else exactly 1 new-vs-before winid → elimination; >1 new → blocked; 0 → keep polling to deadline, then blocked. All 7 activation commands (L800-808) target the chosen winid explicitly except the final global `xdotool mousemove 700 400`, which is runbook §4.2 verbatim. | Correct. Commands are issued only in the `chosen is not None` branch; every blocked branch stores `commands: []`. Residual risk (noted, not blocking): elimination assumes a single new Cascade winid appearing during polling is ours — a competitor launched in the same window could in principle be mis-resolved when pid data is unavailable. Pid-match is tried first; this is the spec-sanctioned method. |
| BLOCKED-INDISTINGUISHABLE path | Window listing unavailable before launch → BLOCKED exit 2 **before spawn** (L707-711); ambiguous candidates → blocked, break, own-group cleanup in `finally`, `finish("BLOCKED-INDISTINGUISHABLE", …, 2)` (L792-798, L866-869); deadline with competitor/no-window → same (L817-833). | Correct: no window is touched on any blocked path (evidence field `commands: []`). Edge (ticket I8-M4): a child that exits before resolution is also funnelled to BLOCKED rather than SHORT/ERROR — mislabel only, cleanup still correct. |
| Own-pgid cleanup verification | Spawn `start_new_session=True` (L737); `terminate_our_group` (L267-308) re-derives pgid via `os.getpgid`, `killpg` **only if pgid == child pid**, else SIGTERM/SIGKILL to the pid alone with `…_refused_killpg` recorded; TERM→grace→KILL; always run in `finally` (L838-847), exceptions recorded never propagated to others. | Correct and stricter than the PERF2 original. Ticket I8-M3 (trivial): spawn-time `child_pgid` falls back to `pid` unverified on `getpgid` OSError (L742-744) — the recorded field could overstate, but termination re-verifies independently, so safety is unaffected. (Dead `and False` branch in `sha256_file` L335 is harmless sloppiness.) |
| `certifying_eligible` vs spec §5 | L585-595: ineligible iff competitor cascade present (before-snapshot pids/windows, L703) OR load1-before ≥2.0 OR max during-sample ≥3.0. Labels L567-579 mirror this. | Matches spec §5 for cascade-competitor + both load thresholds. **Gap (ticket I8-M1):** §5 also requires "no competitor cascade/**cargo**" — the harness snapshots cascade only (no cargo pgrep anywhere in the file), so `certifying_eligible=True` does not by itself prove §5-cleanliness w.r.t. cargo; a missing before-load sample also cannot make it ineligible, and a competitor arriving *during* the run is not re-checked (after-snapshot recorded but unused for eligibility). PERF/T2 must still apply runbook §1.2 cargo checks. Non-blocking for I8 as a harness (smoke result was correctly ineligible on all implemented reasons). |
| Residual formula vs runbook §6 | L536-537: `residual = t_first − t_atlas − 120·first_avg_ms/1000`, with §6.2 caveat string (L561-564); t_atlas = first "atlas built" stderr line via threaded timestamped reader (L249-264, L493-494) | Exact match to runbook §6.1 (`wave-02-fps-runbook.md:352-356`) and §6.2 reading guidance. Smoke recomputation §B2 confirms arithmetic. |
| DISPLAY forced `:0` | L399-400 `display = args.display or ":0"`; applied to snapshot env, child env and `env_set` (L696, L721, L423) | **Current code correct.** The smoke transcript shows `DISPLAY=:0.0` because the smoke ran 19:35–19:36 under the pre-fix harness (file mtime 19:37); the forcing landed afterwards. `:0.0`≡`:0` functionally, so smoke validity is unaffected, but T2/PERF re-runs will now record `:0` per runbook §1.1/§4.2. |
| Activation sequence vs runbook §4.2 | L800-808: `wmctrl -i -a` → `windowactivate --sync` → `windowfocus --sync` → `windowraise` → `mousemove --window <winid> 640 360 click 1` → `key Tab` → `mousemove 700 400`, triggered on the atlas line (L765-773), identical order/args to runbook L188-194. Threaded reader, load sampling before/during(5 s)/after, timeout bound, `.err/.out/.load` + JSON + transcript outputs. | Correct (port of PERF2 method as spec'd). Note: atlas-timeout fallback (default 30 s, L769) can activate without an atlas line on a very slow startup — documented deviation from the runbook trigger, labelled in the activation record; acceptable, flagged here for PERF awareness. Idle mode sets only `CASCADE_FPS_LOG=1` (no `CASCADE_STREAM_BUDGET`), matching runbook §4.2 exactly — hence idle runs emit no `cascade-stream:` lines and cannot feed I7; bound runs must use `--mode walk` or `--stream-budget`. By design, but PERF/T2 must not feed an idle-mode log to the classifier expecting stream verdicts. |
| Stats | `stats()` L311-318 (even-n median = mean of middle two, matching runbook §5.2 awk); excl-w1 slicing L531 | Correct; independently recomputed §B2. |
| `--help` / compile | `fps_harness.py --help` exit 0; `py_compile` OK (R4 run) | Pass. |

### B2. Smoke evidence recomputed (`/tmp/opencode/w3fps/20261214T193519_smoke-idle*`)

R4 recomputed independently in python from the raw stamped/unstamped
`.err` (not from the transcript): 22 `cascade-fps:` windows, 21 excl. w1.
Excl-w1 fps sorted: 32.0, 33.1, 37.2, 46.1, 49.4, 50.3, 54.9, 54.9, 55.0,
55.8, **56.2**, 56.3, … median **56.2**, mean **52.4905**, min 32.0,
max 58.8 — exactly the transcript/summary values (56.2 / 52.49).
avg_ms excl w1: median 17.81, mean 19.6976 — also exact. Startup:
t_atlas 2.433 s, t_first 8.015 s, first avg 45.85 ms →
residual 8.015 − 2.433 − 5.502 = **0.080 s** ✓.

Conditions (transcript + `.load`): load1 before **7.88**, during samples
7.56–8.37, io avg10 ≈60–70; two competitor Cascades pre-present (pids
566205/`0x5e00003`, 602301/`0x6200003`). Harness correctly computed
`certifying_eligible=False` with all three reasons and labels
`COMPETITOR-PRESENT / CONTENDED-load-before>=2 / CONTENDED-load-during>=3`.
Activation was by **pid-match** to our child `0x6600003` (commands all
exit 0, all targeted our winid); cleanup SIGTERM to own verified pgid
602775 (exit −15); competitor 566205 still alive after — foreign windows
untouched in practice, not just in code (602301's later absence is its
own lifecycle; no harness kill path reaches it).

Honest framing: the smoke proves harness plumbing under labelled
contention. It does **not** meet spec §I8's clean-run numbers (≥25
post-warm-up windows, median ≈59–60): it produced 21 excl-w1 windows and
median 56.2 — entirely explained by load ~8 + competitors (early windows
32.0/33.1/37.2/46.1 during slow fill drag the mean; late windows sit at
54.9–58.8, consistent with a contended 60 Hz vsync ceiling). A clean
certifying smoke is still owed by T2/PERF under gate §9.3; that is an
environment debt, not an I8 code defect — the harness refused to call
this run certifying, which is the correct behaviour.

### B3. Loaded-growth anomaly (49 → 70 during "idle" smoke): assessment

Visibility/timing from raw `.err`/`err.stamped` (`loaded_chunks`):
49 at w1–w2 (t+8.0, t+11.8 s) → **56 at w3 (t+15.4 s)** → 63 at w18
(t+48.6 s) → **70 at w21 (t+55.6 s)**; `vertices~` steps with it
(369012 → 415532 → 455388/450856 → 487800). No `cascade-stream:` lines
exist in this run (idle mode, §B1), so `loaded_chunks` on fps lines is
the only growth evidence — and the harness transcript prints it plainly
(no hiding), though it does not auto-flag non-constancy (ticket I8-M2).

Deduction from code: the only chunk-loading paths are spawn-centre
(`play.rs:532`) and the pump's gen queue (`play.rs:683`), which only
ever loads chunks inside `desired_chunks(stream_center)` (L620-624);
`stream_center` changes only when the player's chunk `pc` changes
(L614-630, L965-970). Store is monotonic (no eviction), so +7 per step =
the desired 7×7 square shifted by exactly one chunk centre, three times.
**The player therefore crossed into a neighbouring chunk three times**
(≥7.5 blocks from spawn centre (8.5,·,8.5), `play.rs:567`).

Harness-induced? **No — ruled out on timing and mechanism:**

- Timing: the sole activation burst completed at t_rel ≈4.0 s; growth
  occurred at ≈15 s, ≈49 s, ≈56 s. The harness sends **no input after
  activation** (poll loop only samples load, L762-764).
- Mechanism: activation sends no movement keys ever (only key is `Tab`,
  L806 — `play.rs` has no Tab handler). The centre click cannot break:
  `can_act = was_captured` gates the raycast (`play.rs:985,990`), and a
  break would reprepare loaded chunks only (L740) — it cannot add
  loaded chunks anyway. The trailing global mousemove can only yaw/pitch
  (`play.rs:911-915`, captured-gated); yaw does not move the player
  (forward/strafe come solely from W/S/A/D, L952-957).
- The run was on a shared, contended X desktop (load ~8, two other
  Cascade windows already open from parallel sessions, a human session
  present). External physical input to our focused window is possible
  but unprovable either way: HUD pos/yaw is screen-only (`play.rs:1081+`),
  never logged to stderr, so no post-hoc evidence exists.

**Classification: unexplained anomaly, not harness-induced.** It breaks
the runbook §5.4 comparability contract (stationary, settled
49/49/369012), so this smoke's median was never a stationary-idle
measurement regardless of contention. It does not indict the harness
(the growth is visible in its raw outputs); it indicts the run
conditions. PERF/T2 clean runs must verify loaded/prepared/verts
constancy per runbook §5.2 and treat any growth as a run-validity alarm.
Recommended I8 ticket I8-M2: warn in transcript when loaded/prepared/
verts change after w1 in idle mode.

### B4. I8 verdict

**I8 PASS** (code + smoke-as-plumbing-proof), with tickets:
I8-M1 certifying_eligible ignores cargo competitors / during-arrivals /
missing-sample cases (PERF must cargo-check per runbook §1.2);
I8-M2 no loaded-growth warning in idle mode (see §B3 — unexplained
anomaly, clean re-run owed by T2/PERF, not an I8 defect);
I8-M3 trivial pgid-record fallback + dead branch (cosmetic);
I8-M4 early-exit mislabelled BLOCKED (cosmetic);
I8-M5 atlas-timeout activation fallback (documented deviation, PERF
awareness). None blocks T2/PERF use of the harness; I8-M1/M2 should be
fixed or worked around (manual cargo check + loaded-column check)
before any certifying claim.

---

## C. Owned-files audit (spec §R4)

`git status --porcelain` at review: I7 owns only untracked
`tools/stream_classify.py`; I8 owns only untracked `tools/fps_harness.py`.
No out-of-scope edits attributable to I7/I8 (modifications present belong
to I1 runbook, I3/I5 `play.rs` work-in-progress, I4 goldens, pre-existing
`docs/PROGRESS.md`). R4 created no other files (py_compile left no
`__pycache__` in-tree). No cargo, no network, no commits by R4.

## D. Verdict summary

| Item | Verdict |
|---|---|
| I7 `tools/stream_classify.py` (encoding §5 G1–G3/D1, self-test, boundaries, real logs) | **PASS** — walk2 = PASS-G1/G2 under restated bound (§A3 binding reading); legacy = FAIL G1/G2 as required |
| I8 `tools/fps_harness.py` (winid safety, BLOCKED path, pgid cleanup, certifying computation, residual, DISPLAY, smoke recomputation) | **PASS with notes** — smoke numbers recompute exactly (56.2 / 52.49); smoke was contended and correctly labelled ineligible, clean certifying re-run remains T2/PERF work; loaded-growth 49→70 classified **unexplained anomaly, not harness-induced** |
