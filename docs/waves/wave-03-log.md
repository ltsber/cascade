# Wave 3 (Foundation cont.) — Log

- **Wave:** 3 of 100 (`docs/PLAN_100_WAVES.md`, Waves 1–5 Foundation phase)
- **Spec:** `docs/waves/wave-03-spec.md` (Specifier S1, §§1–10)
- **Base:** Wave 2 committed `a045cfc feat(wave2): budgeted streaming, voxel
  dedupe, foundation hardening`, gate **PASS-WITH-WAIVER** (host jitter floor,
  KD#12). At log time `git log --oneline -1` is `3771c3c docs: public README
  badges, development-status notice, performance goals` (one docs-only commit
  on top of `a045cfc`; D1 verified by `git log`, no Wave-3 code in it as far
  as the log subject states — D1 did not audit that commit's diff).
- **Log date:** 2026-12-14 · **Author:** Docs Agent D1 (Wave 3)
- **Status at log time: IN PROGRESS — exit gate NOT met/written as passed.**
  T1, T2, PERF1, PERF2, D2, Safety and Verifier are **PENDING** (no in-tree
  verdict files at write time). GLITCHINV's depth-mask fix is present in the
  working tree (see §1.1 truth-check) but its verification verdict is **not
  in-tree** — also PENDING. Nothing in this log certifies integration; that
  is the Verifier's and then the integrator's independent rebuild (plan
  gate #5). The banner stays **IN PROGRESS until the Verifier** runs the
  full gate on the settled tree (exit item 1, §1).
- **Commits by Wave-3 agents:** none known in-tree. `git status --short` at
  log time: modified `crates/mc189-game/src/play.rs`,
  `crates/mc189-render/src/glow_renderer.rs`, `docs/PROGRESS.md`
  (integrator-owned), `docs/waves/wave-02-fps-runbook.md`; untracked 8 new
  golden files, `docs/waves/wave-03-{spec,r1,r2,r3,r4}.md`,
  `tools/{bare_wake_check,border_click_test,fps_harness,stream_classify}.py`
  (+ this log). All Wave-3 work is uncommitted working-tree state.

## How to read evidence in this log

| Tag | Meaning |
|---|---|
| `IN-TREE VERIFIED` | D1 read/grepped the file, or ran a read-only shell/`git` check on 2026-12-14 (no cargo or live game run by D1, per brief). |
| `AGENT-REPORTED` | Reported by the named agent in its in-tree verdict file (R1–R4) or relayed via `docs/PROGRESS.md`, or session-only evidence (`/tmp/opencode/...`) summarised by a reviewer. Not independently re-run by D1. |
| `UNVERIFIED` | No authoritative in-tree re-run yet. Test-count claims are UNVERIFIED by D1 unless a reviewer report in-tree carries them (§4). |
| `PENDING` | Agent still running / verdict not yet in-tree at log time (T1, T2, PERF1, PERF2, D2, Safety, Verifier, GLITCHHUNT, GLITCHINV). |
| `GAP Gn` | Evidence expected on disk was not found in-tree at log time. Numbering continues from Wave-2 gaps G6–G14 (`docs/waves/wave-02-log.md` Appendix): Wave-3 gaps start at **G15** (§5/Appendix). Wave-2 gaps are not re-adjudicated as closed here; their transcription is the Wave-2 closeout addendum / D2 scope (§5, GAP G22). |

## 1. Wave goal and exit gate

**Goal (spec §1/§3): Foundation continues** — restate the hitch bound so the
measured host jitter floor is budgeted instead of waived every wave; prove
the chunk-border edit effect with an in-tree harness; close the mouse-2×
folklore by measurement; name the legacy +32-verts mechanism; get a
window-state-labelled bare-wake run; complete the 11 golden baselines; put
the fps/stream tooling in-tree (`tools/stream_classify.py`,
`tools/fps_harness.py`) — with every non-implementer verdict written to its
owned in-tree report file before reporting done (spec §2.5 evidence-in-tree
rule, the process fix for Wave-2 gaps G6–G14).

**Exit gate (spec §9, all required; integrator signs — no
self-certification):** in the brief's shorthand, `gate.sh = 0` **AND**
restated bound certified under the new §5 rules **AND** ≥491 reconciled
**AND** border/bare items PASS-or-signed-exception. Spelled out (spec
§9.1–9.9):

1. `scripts/gate.sh` **and** `scripts/gate.sh --release` exit 0 (Verifier
   tables in-tree). The Wave-2 `--release` stage gap closes here; neither
   run exists in-tree at log time.
2. Workspace test/clippy/fmt green; **≥491 reconciled, zero lost** (expected
   494 = 491 + 3 new pins, §4 — T1 verification PENDING).
3. **Restated bound (§5, §3.1) certified or honestly failed** by PERF1+PERF2
   on certifying runs (load-labelled, classified by I7); idle telemetry
   reported. No Wave-3 PERF verdict in-tree yet.
4. **Border:** effect confirmed (break+place across border, probe-observed)
   or honest automation-LIMIT report — either closes the item in-tree.
   At log time the item stands at **LIMIT-REACH** (§3.6); the quiet T2
   rerun that could upgrade or re-confirm it is still owed.
5. **Mouse:** factor measured + decided (fix pinned, or documented constant);
   no unresolved 2× folklore. **Met at reviewer level** (R2 PASS, §3.3),
   pending integrator acceptance and D2 transcription.
6. **+32:** mechanism named with per-chunk evidence; all-centre A/B equality
   restored or KD-recorded disposition. **Met at reviewer level** (R1 PASS,
   §3.4: clean A/B identical, external-break attribution), pending D2's KD
   text.
7. **Wake:** I6 clean PASS (≥5/40 s, window-state labelled) or clean FAIL +
   integrator-signed exception. BLOCKED-WINDOW-STATE rolls to Wave 4
   labelled. At log time only a **labelled non-certifying** PASS exists
   (§3.6) — gate item 7 is **not** closable from in-tree evidence yet.
8. **Goldens:** 11 committed baselines parse/reproduce; FNV untouched.
   **Met at reviewer level** (R3 PASS, §3.5), pending T1/T2/Safety.
9. Public-tree/history OK; all R/T/PERF/Safety/Verifier verdicts in-tree;
   D1/D2 merged-ready; wave-02 addendum landed. **Not met** (T/PERF/Safety/
   Verifier/D2 pending; addendum not in this deliverable, GAP G22).

Frozen invariants for the whole wave (spec §2): FNV spec v1 + ChunkGolden v1
(incl. `GENERATOR_LABEL`) frozen, FNV wins conflicts, no f64-order change in
noise/worldgen/sim, no fast-math; MSRV 1.74 (`is_none_or` forbidden); public
APIs frozen (`VoxelWorld`/`RayHit`/`raycast`, `Inventory::click`,
`Chunk`/`ChunkStore`); streaming semantics frozen — only I5's proven fix +
I3's mouse lines may touch `play.rs`, serialized I5→I3; `LOAD_RADIUS`/fog/
`REACH`/physics unchanged; no commits/network/sudo/parallel cargo; no auto
mouse-capture on launch; KD entries never deleted (status annotations only).

### 1.1 Banner truth-check: GLITCHINV depth-mask fix at write time

D1 read `crates/mc189-render/src/glow_renderer.rs` and its `git diff` at log
time. **The fix is present in the uncommitted working tree; its verification
is pending.** Truthfully, in current-tree line numbers:

- `begin_frame` (`glow_renderer.rs:885-928`) now calls
  `gl.depth_mask(true)` at **:906**, *before* `clear_color` (:907) and
  `clear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT)` (:908), with the comment at
  :902-905: "Depth mask must be restored BEFORE the clear: the previous
  frame may have ended with a Translucent draw (mask off), and a masked
  clear would leave stale depth for this frame's depth tests (fog-colored
  holes while the camera moves)."
- The diff is exactly that reorder: `depth_mask(true)` moved from after
  `depth_func(LEQUAL)` to before the clear (5 insertions / 1 deletion,
  `git diff` verified). This matches the Critical mechanism (§3.7): the
  per-layer writer at :683 sets `depth_mask(layer != Translucent)`, so a
  frame ending on Translucent left the mask off into the next frame's clear.
- **What is not in-tree:** any GLITCHINV verdict, A/B adjudication or sign-off
  (`docs/waves/` contains no glitch file; grep of `docs/` finds the ordering
  claim only in `docs/PROGRESS.md:4`). Session A/B captures exist under
  `/tmp/opencode/glitch/` (incl. `after6/`, `before6b/` dirs — existence
  `ls`-verified by D1, contents/adjudication **not** verified and not an
  in-tree verdict). R2 also observed this hunk mid-audit and flagged it as
  another agent's, outside I2/I3 scope (`wave-03-r2.md` §B1/Gate note 6) —
  i.e. it is **not** covered by any R1–R4 PASS.
- **Banner therefore reads:** GLITCHINV fix *applied in working tree,
  verification PENDING*. This log does not claim the Critical item closed,
  and gate item 1/VERIFIER must run on a tree that includes this hunk
  consciously (accepted, ticketed as exception, or reverted) — not silently
  carried (§5, GAP G19).

## 2. Agent roster

Scope/files-owned are from the Specifier brief (`docs/waves/wave-03-spec.md`
§§4–8). "Evidence pointer" = the in-tree artefact or §3/§4 result.
Reviewer verdicts link their owned in-tree report files.

| Agent | Scope | Files owned | Status at log time | Evidence pointer |
|---|---|---|---|---|
| **S1** Specifier | Per-agent briefs I1–I8, R1–R4, T1–T2, PERF1–PERF2, D1–D2, Safety, Verifier; frozen invariants; tree snapshot §1; candidate disposition §3 (kept/cut); sequencing §4; restated bound §5 (contract) | `docs/waves/wave-03-spec.md` (only deliverable) | **Done** | Spec file on disk (344 lines). |
| **I1** Runbook bound restatement | Replace runbook §8.2 bound table with spec §5 verbatim (G1–G6/D1–D2 + load rule + floor rationale citing PERF2 §§3–5); refresh stale `PENDING-I1` tags/line refs in touched sections; jobs/stream_ms classification note §5.1; border row → `tools/border_click_test.py` | `docs/waves/wave-02-fps-runbook.md` only | **Done; R1 PASS (§3.1)** | Runbook modified in-tree; R1 whitespace-normalised diff vs spec §5 equal (1766 chars, `wave-03-r1.md` §A1), zero `PENDING-I1` (§A2). |
| **I2** Border click-test harness | Self-contained python3 harness: launch release binary, §4.2 activation, spawn control break+place, fly+aim border attempt (edge column `x&15==15`), place-back; probe-only assertions + screenshots; exhausted retries ⇒ `LIMIT` (valid outcome) | NEW `tools/border_click_test.py` only | **Done (harness); R2 PASS as harness, border effect LIMIT-REACH (§3.6)** | Tool in-tree (untracked); `--help`/`py_compile` exit 0 (R2 §A3). Six contaminated live runs adjudicated (`/tmp/opencode/w3border/i2live{1..6}/`, R2 §A2). |
| **I3** Mouse sensitivity X11 | Measure first: env-gated motion-sum instrument (temporary, removed), synthetic bursts px→delivered motion→yaw, warp A/B, `pixels_per_point`; decide exactly one outcome (a) fix (b) synthetic-artefact+document (c) ppp-divide; pure `look_delta` + pins if fixing | `play.rs` mouse lines only (`:403-435,:873-916`, test module), after I5 | **Done; R2 PASS — outcome (a) fix landed (§3.3)** | `look_delta` `play.rs:437-451`, call site :929-933 area, 3 pins :1418-1449 (D1 grep/diff-verified); instrument removed (R2 §B1). |
| **I4** Remaining 8 golden baselines | Prove 3 committed user files byte-identical from all-11 capture first (any diff = STOP), then add exactly the 8 spec files; `GENERATOR_LABEL` frozen | NEW 8 files in `crates/mc189-worldgen/tests/golden/` only | **Done; R3 PASS (§3.5)** | 8 untracked files in `git status`; R3 independent recapture 11/11 byte-identical (`wave-03-r3.md` §A). |
| **I5** Legacy +32 verts | Env-gated (`CASCADE_STREAM_DEBUG_VERTS=1`) per-chunk dump at settle; legacy-vs-budgeted diff all 5 centres → culprit chunk/quads; hypotheses H1/H2/H3 in order; fix only a proven H1-class missed enqueue in pump lines | `play.rs` settled block (+gated dump), pump only iff fix proven; first on `play.rs` | **Done; R1 PASS — no pump fix (none proven), dump retained (§3.4)** | +31-line additive hunk (`play.rs:1061-1091` current numbering, gate :1068 — D1 diff-verified); evidence `/tmp/opencode/w3i5/` (R1 §B). |
| **I6** Bare-wake clean-desktop | Snapshot `wmctrl -l`+`pgrep -x cascade` before/after; abort-labelled `BLOCKED-WINDOW-STATE` if competitor pre-exists; else bare launch 40 s zero xdotool, count `cascade-fps` windows; PASS ⇔ ≥5 | NEW `tools/bare_wake_check.py` only (+ its one live run) | **Done (tool+labelled run); R3 PASS (labelled, non-certifying) — clean certification still owed (§3.6)** | Tool in-tree; `live1` + abort transcripts `/tmp/opencode/w3bare/` (R3 §B). |
| **I7** Stream-bound classifier | Reads `cascade-stream:` lines, drops w1, streaming=`jobs>0`/idle=`jobs=0`, applies spec §5 (`--release`/--debug`), per-window table + verdicts; `--self-test` synthetic cases | NEW `tools/stream_classify.py` only | **Done; R4 PASS (§3.2)** | Tool in-tree; `--self-test` 20/20 exit 0 (R4 §A2). |
| **I8** FPS harness in-tree | Port PERF2 threaded-reader method (runbook §§4.2/6.1) standalone: activation on atlas line, load sampling, timeout, JSON + `.err/.out/.load` logs; live smoke after I6 only | NEW `tools/fps_harness.py` only | **Done; R4 PASS with notes/tickets (§3.6)** | Tool in-tree; smoke transcript `/tmp/opencode/w3fps/20261214T193519_smoke-idle*` (R4 §B2 recomputed). |
| **F (fix agent)** | Would be spawned only on a reviewer FAIL (owner fix → same-reviewer re-review, spec §7) | As scoped by integrator | **None yet** — no F agent in-tree/reported at log time; all R1–R4 verdicts PASS (I2/I6/I8 with conditions, §3), so no template fix round was triggered. GLITCHINV's depth-mask hunk is a user-requested reviewer/investigator item below, not a template F. | — |
| **R1** Reviewer (I1+I5) | §8.2 == spec §5 by diff; floor numbers trace to PERF2; I5 per-chunk table identifies chunk/quads; fix minimal/pump-confined if any, dump default-off additive | Read-only (+ scoped cargo); verdict → `docs/waves/wave-03-r1.md` | **Done: I1 PASS, I5 PASS** | [`wave-03-r1.md`](wave-03-r1.md) (188 lines) in-tree. Notes: post-I3 line-ref refresh (+22 after :919), `DEBUG_VERTS` runbook §3 row owed (§5). |
| **R2** Reviewer (I2+I3) | Harness asserts only probe-observable effects; I3 factor table closes 2× (warp A/B shown); diff confined to mouse lines; Wayland untouched | Verdict → [`wave-03-r2.md`](wave-03-r2.md) | **Done: I2 PASS (harness+LIMIT-REACH), I3 PASS** | [`wave-03-r2.md`](wave-03-r2.md) (304 lines) in-tree. 6 gate notes (§3.3/§3.6) incl. `--mouse-factor 1.0`, HUD-confirm, clippy not run by R2. |
| **R3** Reviewer (I4+I6) | Independently re-capture one new seed + diff; 3 user files untouched byte-identical; I6 window-state labels + real abort path | Verdict → [`wave-03-r3.md`](wave-03-r3.md) | **Done: I4 PASS, I6 PASS (labelled, non-certifying)** | [`wave-03-r3.md`](wave-03-r3.md) (276 lines) in-tree. Gate #7 clean-PASS caveat explicit (§B2). |
| **R4** Reviewer (I7+I8) | Classifier self-test + hand-checked window vs raw line; harness activation == runbook §4.2; I7/I8/I2 no out-of-scope files (`git status` audit) | Verdict → [`wave-03-r4.md`](wave-03-r4.md) | **Done: I7 PASS, I8 PASS with notes** | [`wave-03-r4.md`](wave-03-r4.md) (269 lines) in-tree. Walk2 binding reading §A3; tickets I7-M1…M3, I8-M1…M5 (§3.6). |
| **T1** Tester (full matrix) | Workspace build/test/clippy `-j2 --offline`, `fmt --check`, `gate.sh --quick`; per-crate counts vs spec §2 (≥491, zero lost); enumerate new pins | → `wave-03-t1.md`; fixes nothing | **PENDING** — no `wave-03-t1.md` in-tree | §4 marks workspace verification PENDING (GAP G15). |
| **T2** Tester (live/adversarial) | Border harness live run (effect or honest LIMIT); spawn control; restated-bound walks via I8+I7 (release×2 + idle control, load-labelled); legacy-vs-budgeted intermediates equality post-I5; mouse spot-check; golden capture-twice + corruption rejection; `-h/-V/--bogus`; `STREAM_JOBS` garbage | → `wave-03-t2.md` | **PENDING** | Quiet border rerun + bare clean-desktop certifying run owed here (GAP G16, §3.6/§5). |
| **PERF1** Perf auditor 1 | Execute I1 runbook as written; certifying runs per §5 load rule; classify with I7; idle median vs Wave-2 (59.95); `stream_ms_total` drift G6 (±5% of 5076–5255 ms band or explained) | → `wave-03-perf1.md`; measure only | **PENDING** | Restated-bound certification runs owed (GAP G17). |
| **PERF2** Perf auditor 2 | Independent repeat, never averaged with PERF1/contended; fresh idle-control floor (feeds §5 cap sanity); debug walk vs D1; startup with `t_atlas`+load+io labelled (reported, not gated); worldgen spot-check | → `wave-03-perf2.md` | **PENDING** | As PERF1 (GAP G17). |
| **D1** Docs (= this log) | This wave log per roster; **plus** (spec §8) Wave-2 closeout addendum appended to `docs/waves/wave-02-log.md` (banner flip to CLOSED/PASS-WITH-WAIVER ref `a045cfc`; R1–R4/RF3/T1/T2/Safety/Verifier verdicts transcribed verbatim from integrator-supplied session texts; unsupplied = `SESSION-ONLY-UNRECOVERABLE`) | `docs/waves/wave-03-log.md` only **in this deliverable** | **Running (this file)** | The wave-02-log addendum is spec-assigned to Wave-3 D1 but **outside this brief's ONLY-file constraint** — not done here, carried as GAP G22 (§5). |
| **D2** Docs | `TODO.md` Wave-2 gate bullet → closed (PASS-WITH-WAIVER, `a045cfc`); new Wave-3 section; KD#12 annotation (bound restated, §5 pointer, waiver history retained); new KD entries only if evidenced (I3 user-facing outcome; I5 H2 if unresolved); KD#11/#7/#8/#9 unchanged | `TODO.md` + `KNOWN_DIFFERENCES.md` only | **PENDING** | No Wave-3 KD/TODO entries in-tree at log time (D1 grep: no `Wave 3`/`DEBUG_VERTS` in `TODO.md`; KD ends at Wave-2 #11/#12). Owed list §5 (GAP G21). |
| **Safety** auditor | `check_public_tree.py --history` PASS; scan all diffs incl. new `tools/*.py` (no assets/secrets/network/persisted `/tmp` dependence); frozen formats/APIs intact; no agent commits | → `wave-03-safety.md` | **PENDING** | No safety file in-tree (GAP G18). |
| **Verifier** | `scripts/gate.sh` default **AND** `scripts/gate.sh --release` live on settled tree (`--release` stage gap closes here); stage tables verbatim; PASS ⇔ both exit 0; go/no-go | → `wave-03-verifier.md`; fixes nothing | **PENDING** | Banner stays IN PROGRESS until this lands (§1). |
| **GLITCHHUNT** (user-requested reviewer) | Visual glitch hunt on the shared display (session captures/metrics in `/tmp/opencode/glitch/`); findings ticketed Critical/Important/minor | No in-tree report file at log time | **PENDING in-tree** — findings known to D1 only via the integrator-owned one-liner `docs/PROGRESS.md:4` + spawning brief | §3.7 summarises only what files support; minors list unverifiable (GAP G19). |
| **GLITCHINV** (user-requested investigator) | Investigate/fix the Critical depth_mask/clear-order bug; before/after A/B captures | Working-tree hunk in `crates/mc189-render/src/glow_renderer.rs` (outside template ownership) | **PENDING verdict** — fix present (§1.1), verification not in-tree | Session A/B dirs `/tmp/opencode/glitch/{after6,before6b}` exist (existence only verified by D1). |
| Integrator (main agent, not counted as a wave agent) | Quiescence/cargo queue; independent rebuild/retest (plan gate #5); `PROGRESS.md` row + tally; commit decision; sign exceptions (bare wake, bound) | — | **In progress** | HEAD `3771c3c`; `PROGRESS.md` modified in-tree, states Wave 2 PASS-WITH-WAIVER/`a045cfc`, no Wave-3 gate row yet. |

**Plan-agents-launched tally note (integrator-owned, GAP G23):**
`docs/PROGRESS.md:4` at log time reads **63 / 2100** cumulative (Wave 2 closed
at 48 cum. per the Wave-2 table row, `docs/PROGRESS.md:17`). The increment
48→63 = 15 is *arithmetically consistent with* S1 + I1–I8 + R1–R4 (13 template
agents launched and reported in-tree so far) + GLITCHHUNT + GLITCHINV (2
user-requested reviewers) — i.e. the two glitch reviewers sit **outside the
21-agent template roster** (§2 above lists them separately) but **inside the
plan tally** as PROGRESS counts them. D1 states this as arithmetic
consistency only: no launched-agent ledger is in-tree, D1 (this agent) and
T1/T2/PERF1/PERF2/D2/Safety/Verifier are not reflected in any breakdown D1
could verify, and the final Wave-3 tally (template 21 + 2 glitch + any F
fix agents) is the integrator's to reconcile at gate time.

## 3. Results

### 3.1 Restated bound (spec §5, verbatim substance)

Historical texts are **not** rewritten; runbook §8.2 + KD#12 annotation carry
the new text with a pointer back (`wave-03-spec.md:115-116`; KD#12 in
`KNOWN_DIFFERENCES.md:39` still carries the Wave-2 waiver text at log time —
annotation is D2's, §5). Window = one `cascade-stream:` line (120 frames,
`play.rs:844` at spec numbering); **w1 excluded**; post-teleport = w2+;
*streaming* = `jobs>0`, *idle* = `jobs=0`. Certifying run: load1 <2.0 before,
<3.0 at every sample during, no competitor cascade/cargo; otherwise
**INCONCLUSIVE-contended** (never PASS/FAIL). Rationale (quoted numbers):
measured zero-work floor 59.5–61.8 ms (one frame in 3/99 idle windows,
≈+43–45 ms over the 16.7 ms vsync frame); nominal streaming frame
≈16.7 + ~14.4 (`stream_ms`/job at w6) ≈31 ms; worst-case stack ≈62+14 ≈76 ms
→ cap 75 (observed worst stack 71.6, PERF2 walk2 w6). The cap stays ~4×
below legacy straight-cross frames (329–370 ms). If a future idle control
measures floor >65 ms the integrator re-derives the cap — no silent
stretching (`wave-03-spec.md:116-126`).

- **Release, budgeted (default jobs=1):** G1 every post-teleport streaming
  window `max_ms ≤ 75`. G2 total streaming-window `hitches>50ms ≤ 2` per run.
  G3 idle windows excluded from G1/G2 but reported (count, worst, hitches);
  idle worst >90 ms at load <3 = HOST-ANOMALY flag (not a streaming FAIL).
  G4 settle oracle unchanged (`vertices_desired`/`at_frame`/`jobs_total`
  sequence; legacy-vs-budgeted equality at final centre — intermediates per
  I5 disposition, §3.4). G5 legacy validation unchanged (straight crosses
  ≥200 ms). G6 (auditor rule): `stream_ms_total` to final settle within ±5%
  of the Wave-2 band (5076–5255 ms) or explained.
- **Debug, budgeted:** D1 every streaming window `max_ms ≤ 250`; **no frame
  ≥500 ms in any post-teleport window incl. idle**. D2 settle oracle identical
  to release. (Debug `hitches>50` unbounded — ~116 ms/prepare is expected.)

`tools/stream_classify.py` (I7) encodes G1–G3/D1–D2 exactly; PERF/T2 run it
and hand-check one window per run against the raw line
(`wave-03-spec.md:141-142`). **Old bound for contrast** (superseded, not
rewritten): Wave-1 §5.6.4 as applied in `wave-02-perf2.md` §5.1 — release
post-teleport `max≤60`, `hitches>50ms = 0` (strict), judged FAIL-stated/
NOT CERTIFIED there (walk2 w6 71.6 ms/2 streaming hitches; strict
`hitches==0` failed 3/3 runs incl. the zero-work control). KD#12
(`KNOWN_DIFFERENCES.md:39`) records the Wave-2 integrator waiver of exactly
that text: zero-work idle frames reach 59.5–61.8 ms in 3/99 idle windows, so
`hitches==0` is uncertifiable on this host irrespective of streaming code;
"Future bounds must budget the ~60ms zero-work floor explicitly" — §5 above
is that budget, not a loosening after the fact.

Review status: I1's runbook §8.2 == spec §5 verbatim by R1's
whitespace-normalised diff (both 1766 chars, `wave-03-r1.md` §A1); floor
numbers trace to `wave-02-perf2.md` §§3–5 (59.5–61.8 ms floor, 71.6 ms walk2
w6, legacy 329–370 ms). I7's clause-by-clause encoding PASSes R4's audit
(`wave-03-r4.md` §A1–A2). **Certification** of the restated bound on fresh
Wave-3 runs is PERF1/PERF2's, still pending (§5).

### 3.2 Walk2 adjudication — PASS-new / FAIL-old dual form (R4 binding)

Classifier on the real Wave-2 PERF2 walk2 log (loads from
`wave-02-perf2.md` §2.1; R4 §A3): 43 windows, 6 streaming post-w1; w6
streaming 71.6 ms / hitches 2 / jobs 60 / stream_ms 866.8 (hand-checked vs
raw line). With `--load1 2.20 --load1-before 1.38`: **G1 PASS (71.6 ≤ 75) ·
G2 PASS (2 ≤ 2) · G3 PASS (idle worst 61.8, n=36) · VERDICT PASS, exit 0.**
walk1 and idle1 also PASS under the restated bound; the legacy `JOBS=0` log
FAILs G1/G2 (streaming worst 896.9 ms) as the regression signal requires
(R4 §A3; as a certifying run that legacy log would be INCONCLUSIVE-contended
on its before-load 2.31 — bound FAIL is the signal, load label is the
certification qualifier).

**Binding citation rule for T2/PERF1/PERF2 (R4 §A3):** report walk2 in dual
form — *"71.6 ms / 2 hitches — FAIL under the superseded wave-2 bound (PERF2
§5.1 FAIL-stated, historical, unedited), PASS under restated §5 (G1≤75,
G2≤2)"*. Spec §I7's Accept label "FAIL-G1/G2-historical-note" is a drafting
error in the spec (its own gloss resolves it: "71.6 ≤75 passes G1 … the run
is reported under the *new* bound with its raw numbers shown"); the §5
contract text I7 must encode derives the 75 cap explicitly from walk2's
71.6. A classifier emitting FAIL here would be buggy. Historical texts keep
their FAIL (§5 sentence 1); the classifier never rewrites history, it
applies current rules to raw numbers shown.

### 3.3 Mouse sensitivity — root cause and fix (2.000× → halved → net 1.000)

**Root cause (outcome (a), code-side duplication — not synthetic artefact,
not ppp):** on X11, winit selects `XI_RawMotion` on the root window for
`ALL_MASTER_DEVICES`, and this host's X server delivers the slave-device
RawMotion copy **and** its master-device copy (same raw valuators, same
timestamp) to that selection, so egui's `motion()` sums each physical motion
twice. In-tree calibration text (`play.rs:437-447`, D1-verified): measured
delivered motion was **exactly 2.000×** the sent counts for both
XTest-injected and evdev (uinput) relative moves, **warp on or off** (warp
A/B null — the per-frame warp contributes nothing; `ppp=1.0` on every segment
rules out spec outcome (c)). XI2 pair logs (`/tmp/opencode/w3mouse/`
`xi2_root2.log`/`xi2_slave4.log` and the uinput pair) show both copies
server-side with identical timestamps/valuators (R2 §B2). Precision note
(R2): no single log captures one selection receiving *both* copies — dual
delivery is inferred from (i) both copies existing identically and (ii) the
end-to-end egui sum being exactly 2.000× on both injection paths; the
inference is strong and the X11-only halving is correct under any of the
possible micro-mechanisms.

**Fix (confined to I3's owned lines, D1 diff-verified):** pure helper
`look_delta(motion_x, motion_y, wayland)` (`play.rs:448-451`): X11 scale
`0.0023 * 0.5`, Wayland `0.0023` (unchanged — no such pair on Wayland, and
the host/wave has no Wayland measurement, spec §3 cut). Single application
site (`pointer.motion()` read once, applied once inside the captured gate,
:927-933 area); pitch clamp unchanged at the call site,
`(pitch + dpitch).clamp(-1.55, 1.55)`; warp line untouched; temporary
`CASCADE_MOUSE_DEBUG` instrument fully removed (R2 §B1 grep-verified).
**Net: 1.000×** — post-fix, 100 sent px deliver 200 motion units, halved in
the helper to `100 * 0.0023 = 0.23 rad` exactly (R2 §B2 table: every complete
segment 2.000× pre-fix on both paths/warp states, 1.000× post-fix; excluded
`lines=0`/clamped/incomplete segments listed, not averaged).

Pins (R2-run, §4): `look_delta_x11_halves_duplicated_motion`,
`look_delta_wayland_unchanged`, `look_delta_zero_and_unclamped`
(`play.rs:1418-1449`). R2's assessment: sensitivity closed pending
integrator acceptance; "D2 needs no KD entry for a corrected constant" —
but the integrator brief for this log expects D2 to carry the calibration
text (I3 §5 per brief; no in-tree I3 report exists to transcribe from,
GAP G20) and R2's gate note 5 expects the border tool's `--mouse-factor`
default/docs updated by its owner. D2/integrator to reconcile (§5); this log
records the factor, it does not mint the KD text.

**Downstream dependency (load-bearing for T2):** the border harness default
`--mouse-factor 2.0` was correct for the pre-fix game; with the post-I3
binary T2 **must pass `--mouse-factor 1.0`** (R2 Gate note 2), else
`pitch_to(79°)` actually pitches ~39.5° and border aiming likely misses.
Same dependency for any Wave-2 xdotool pitch choreography.

### 3.4 Legacy +32 verts — external break, clean A/B identical

**Clean A/B (the load-bearing result, R1 §B2 verified from saved dumps):**
`w3i5-budget3bare` vs `w3i5-legacy2bare` — both bare, identical centre
sequence (0,0)→(1,0)→(2,0)→(3,3)→(6,3), settled `vertices_desired` sequence
**369012 / 326624 / 303104 / 276472 / 282072 in both modes**,
`jobs_total` identical at every settle (142/168/194/277/345), **per-chunk
diff empty over 245 rows** (49 chunks × 5 settles). Budgeted-vs-legacy
equality at *all* centres holds when visitation is identical — the historical
+32 intermediates (326656/303136/276504 at (1,0)/(2,0)/(3,3), spawn+final
equal) are **not** a streaming-mode difference.

**Attribution (external break):** a single persistent culprit chunk for the
historical +32 must lie in ∩squares(1,0),(2,0),(3,3) minus the final square
= x∈[0,2], z∈[0,3] (R1 §B2, sound). The live reproduction
(`w3i5-legacy3act`, activated) shows chunk **(0,0)** at (2264, 216, 0, 0,
2480) at spawn settle, then (2272, 224, 0, 0, **2496**) at (1,0) and
persistently thereafter — **+16 total = solid +8, cutout_mipped +8**,
`jobs_total`-invisible, arising between the spawn settle and the (1,0)
settle. That is consistent with an activation-click edit remesh via
`reprepare_block` (uncounted by the pump) — an **external break**, not a
missed enqueue. R1's honesty bound: no probe line logs edits, so the positive
attribution is inference from timing+counts, not direct log proof; and no
saved dump reproduces a **+32 total** (live repro is +16 single-chunk —
historical +32 may be two +16 chunks or a different single-edit delta; dumps
cannot distinguish). Drifted-centre runs differ by thousands on edge rows
purely from different beyond-square neighbours (settled mesh is a function
of loaded-set history) — only same-sequence pairs are valid A/B, and the
clean pair is same-sequence.

**Hypotheses rejected (R1 §B3, sound):** H1 (missed reprepare via the
`!pending_prepare.contains` :689 guard) — structurally impossible: a generate
job only executes when `pending_prepare` is empty, so the guard is always
true at gen time; corroborated by identical `jobs_total`. H2 (absent vs
present-empty section) — rejected for vertex counts: unloaded/absent reads
as AIR identically (`ChunkStore::block`, `Chunk::get`); light sampling
differs but affects colour/AO, not quad emission. H3 (stale pre-teleport
mesh) — rejected: retain+re-sort (:629) plus gen-branch reprepares for
meshed neighbours with no desired-membership filter mean no code path
strands a stale mesh at settle. **No pump fix was made** — correct per §I5
("fix only an H1-class missed enqueue"). Historical activated-legacy
intermediates are to be treated as artefact-prone (KD-worthy via D2 if the
integrator agrees, R1 §B3), not as a streaming defect. The brief's "I5 §4"
attribution text has no in-tree I3/I5 report file to transcribe from
(GAP G20); R1 §B2–B3 + the in-tree dump are the citable sources.

**Dump probe retained:** I5's +31-line additive hunk (0 deletions, existing
probe formats untouched) emits `cascade-stream-verts:` lines per chunk at
settle iff `CASCADE_STREAM_DEBUG_VERTS=1` exactly (`play.rs:1068` gate in
current numbering; inert-check: 0 verts lines when unset, R1 §B2). It
inherits the settled block's `stream_log` gate, so it also requires
`CASCADE_STREAM_BUDGET=1` (R1 §B1 note). Spec §I5: "Gated dump stays …
Waves 6–15 may use it." Runbook §3 env-table row is still owed (§5) — R1
notes I1/I5 landed in parallel and §3's re-grep instruction surfaces it.

### 3.5 Goldens — 11/11

Exactly the 8 spec files added (`zero, neg-one, one, i64-min, i64-max,
pow53-plus-1, pow48-minus-1, neg-pow48` — D1 `git status`-verified untracked),
joining the 3 committed user baselines for **11 `*_dim0.golden.txt` files**
(+ `seeds.txt` registry = 12 directory entries, R3 §A1). R3 independent
verification (all 11 files, not a sample): headers exactly ChunkGolden v1
with frozen `generator default-candidate-wave02`, 5 chunk lines/file in
deterministic (z,x) order, all hashes 64-char lowercase hex, section lines ==
`presence_mask` bits, features/structures == frozen empty-stream pins; the 3
committed files byte-identical by full sha256 recompute; independent
all-11 recapture **diff-empty on 11/11** (incl. designated `pow53-plus-1`
spot-check `d05f1954…`), second capture via the built binary also
`diff -r`-identical (capture-twice holds); FNV pin files untouched
(`git diff HEAD` empty in the golden path). Corrupted-file rejection is
T2's item (§5), still pending. These remain **candidate** baselines vs
vanilla (KD-2b standing unchanged from Wave 2 log §4.3).

### 3.6 Tools in-tree — border, bare-wake, fps_harness, stream_classify

All four tools are new uncommitted files in `tools/` (D1 `git status`
verified). Reviewer status, with what each verdict does **not** prove:

**`tools/border_click_test.py` (I2) — harness PASS (R2), item LIMIT-REACH.**
Code properties verified by R2 §A1: winid resolution pid==child-only (no
elimination fallback), cleanup signals only its own pid, keys always
released (finally + cleanup sweep), crosshair detector threshold 0.30
separates captured (0.433–1.000) from uncaptured (0.100) on all 21 Wave-2
shots, assertions probe-only (no chunk-attribution overclaim — every verdict
surface discloses attribution is structural via `reprepare_block` and
position needs HUD confirmation). Current code carries post-run confound
guards (loop-top loaded-change stop; per-attempt `confounded` = loaded
changed OR |break delta| > 1000, threshold ~64× below the run-4 chunk-cross
+64104 it must reject; `LIMIT-INTERFERENCE` baseline guard) — but those
guards postdate runs 4/6, so **the harness in its final form has never had a
live run**. All six live runs were contaminated by concurrent agents
steering the shared display (loads 4.6–10.7): run 4's tool PASS rejected on
two grounds (HUD pos 2.5/72.8/7.7 yaw 187.4 vs tool-implied x≈14/yaw≈0;
+64104 chunk-column stream-in, loaded 49→78), run 5's PASS rejected as
probe-blind within-chunk steering (HUD pos 10.7/64.3/7.7 yaw 79.0 vs claimed
edge x=15.21; `loaded` pinned at 49 so no probe guard fires — the disclosed
residual hole), run 6 lost its attempt record to a deadline bug the current
code fixes. **The border effect itself is not proven; LIMIT-REACH stands**
(R2 §A2/A3 — independently confirmed by R2 from HUD/probe evidence; no
in-tree text claims border success). Owed by T2 (§5): one quiet live rerun,
single Cascade, load-labelled, **`--mouse-factor 1.0`** with the post-I3
binary, HUD-confirmed `pos x ∈ [15,16)` in aim/break screenshots before any
tool PASS is transcribed, and clean control break+place evidence (run 4
proved control break +32 but all places failed to move verts; Wave-2 T2
already proved place mechanics, so this is rerun completeness, not a game
defect). If contaminated again, correct transcription is
LIMIT-REACH/INTERFERENCE. Gate #4 closes on effect-confirmed **or** honest
LIMIT report (§1) — at log time the LIMIT side is evidenced by R2's
adjudication, the rerun is still owed to close it in T2's own report.

**`tools/bare_wake_check.py` (I6) — PASS (labelled, non-certifying) (R3).**
Code implements the spec contract (R3 §B1): genuinely bare launch (zero
xdotool in file, stdin DEVNULL, `CASCADE_STREAM_*` stripped), competitor
detection via merged `wmctrl -l`/`-l -p`/`xwininfo`/`pgrep -x cascade`,
default abort `BLOCKED-WINDOW-STATE` exit 2 **before** launch, `--allow-competitor`
labelling with `certifying_clean_desktop=False`, winid normalisation
(`0x05e00003 == 0x5e00003`, exercised live), own-pgid-only cleanup (verified
`getpgid == pid` before any `killpg`), spec threshold 5 default
documented against the ≥3 prompt variant. Live evidence (R3 §B2):
`live1` verdict PASS, 7 `cascade-fps` windows ≥ threshold 5 in 40 s,
competitor pid 566205 (`0x5e00003`) vs ours 595961 (`0x6200003`), competitor
still alive after — correctly labelled `COMPETITOR-PRESENT`,
**`certifying_clean_desktop=false`**, loads labelled (before 10.66). Abort
path evidenced: exit 2, `child_pid=None`, no launch. **This labelled PASS
does not certify gate item 7** (R3 gate caveat): a certifying clean-desktop
run (no Cascade competitor, load-labelled) is still owed, or the spec'd
integrator-signed exception / Wave-4 rollover. Prior-session RF3 evidence
(19 windows) remains cited-not-sufficient (unlabelled, session-only).

**`tools/stream_classify.py` (I7) — PASS (R4).** Clause audit G1–G3/D1 +
load rules + w1 exclusion + vacuous/no-data cases all boundary-exact
(75.0 PASS/75.1 FAIL; idle 90.0 no-flag/90.1 HOST-ANOMALY at load<3;
debug idle 500.0 FAIL/499.9 PASS; load1 3.0 INCONCLUSIVE/2.99 PASS);
`--self-test` 20/20 exit 0 incl. every spec §I7-named case; R4's independent
stdin boundary tests all match §5 (R4 §A1–A2). Tickets (non-blocking):
**I7-M1** load-absent still yields PASS/FAIL exit codes — T2/PERF **must**
always pass `--load1` (max sampled during) and `--load1-before` (future
`--require-load` considered); **I7-M2** malformed-line count printed but
does not gate (PERF/T2 hand-check-one-window rule covers it); **I7-M3**
derived-hitch fallback (field absent) undercounts multi-hitch synthetic
lines, flagged — real probe always emits the field, immune.

**`tools/fps_harness.py` (I8) — PASS with notes (R4); smoke contended.**
Code audit PASS (R4 §B1): pid-match-or-elimination winid resolution (never
foreign), `BLOCKED-INDISTINGUISHABLE` touches no window, own-pgid cleanup
re-verified at termination, residual formula exact vs runbook §6.1,
activation sequence == runbook §4.2 verbatim, DISPLAY forcing `:0` landed
*after* the smoke (smoke recorded `:0.0`, functionally equivalent).
Smoke (`/tmp/opencode/w3fps/20261214T193519_smoke-idle`, R4 §B2 recomputed
from raw `.err`, not transcript): 21 excl-w1 windows, median **56.2** fps,
mean 52.49, residual 0.080 s — exactly the summary values. Conditions:
load1 before 7.88, during 7.56–8.37, two competitor Cascades pre-present;
harness correctly computed `certifying_eligible=False` on all implemented
reasons, activation by pid-match, competitors untouched. **Honest framing
(R4): the smoke does not meet §I8's clean numbers (≥25 post-warm-up windows,
median ≈59–60)** — a clean certifying smoke is still owed by T2/PERF; that
is environment debt, not an I8 defect. **Loaded-growth anomaly (R4 §B3):**
`loaded_chunks` grew 49→56 (t+15.4 s) →63 (t+48.6 s) →70 (t+55.6 s) during
the "idle" smoke = the 7×7 desired square shifted one chunk three times =
player crossed chunk boundaries ≥3×. Ruled **not harness-induced**
(activation burst ended t≈4 s; harness sends no input after; no movement
keys ever; click cannot break while uncaptured and could not add loaded
chunks anyway; yaw does not move the player) — classified **unexplained
anomaly** (external input on the shared contended desktop possible but
unprovable: HUD pos/yaw is screen-only, never logged). It breaks the
stationary-49/49/369012 comparability contract, so the smoke median was
never a stationary-idle measurement. Clean T2/PERF runs must verify
loaded/prepared/verts constancy per runbook §5.2. Tickets:
**I8-M1** `certifying_eligible` ignores cargo competitors / during-run
arrivals / missing before-sample (PERF must cargo-check per runbook §1.2);
**I8-M2** no loaded-growth warning in idle mode; **I8-M3** trivial pgid-record
fallback + dead branch (cosmetic); **I8-M4** early-exit mislabelled BLOCKED
(cosmetic); **I8-M5** atlas-timeout activation fallback (documented
deviation, PERF awareness). Also by design: idle mode sets only
`CASCADE_FPS_LOG=1` (no stream lines) — bound runs must use `--mode walk`
or `--stream-budget`; do not feed an idle-mode log to I7 expecting verdicts.

### 3.7 Glitch-hunt findings summary

Source discipline: the **only** in-tree finding text D1 could verify is the
integrator-owned one-liner in `docs/PROGRESS.md:4` plus the Critical
mechanism corroborated by the working-tree code/comment (§1.1). No
GLITCHHUNT or GLITCHINV report file exists in-tree; session material under
`/tmp/opencode/glitch/` (captures, metrics JSON, capture scripts, before/
after A/B dirs) is not a verdict and was not adjudicated by D1. Items:

| # | Finding | Severity / status in-tree | Evidence D1 could verify |
|---|---|---|---|
| 1 | **depth_mask / clear-order**: previous frame ending on a Translucent draw left `depth_mask(false)` (`glow_renderer.rs:683`); `begin_frame` cleared colour+depth *before* restoring `depth_mask(true)`, so the depth clear was masked and stale depth survived into the next frame's tests (fog-coloured holes while the camera moves, per the fix comment). | **Critical** (PROGRESS). Fix applied in working tree (§1.1): `depth_mask(true)` now at :906 before clear :908. **Verification PENDING** — no GLITCHINV verdict in-tree. | Code + `git diff` (D1-verified, §1.1). A/B capture dirs exist session-only (`/tmp/opencode/glitch/after6`, `before6b` — existence only). |
| 2 | **Atlas filter flip-flop / no-gutter** | **Important, ticketed** (PROGRESS wording). No mechanism text, reproduction, or verdict in-tree. D1 notes filter-setting code exists at `glow_renderer.rs:639-663` (per-layer `LINEAR_MIPMAP_LINEAR` vs `NEAREST` + TEXTURE1 restore comment) but cannot verify from files whether that code is the flip-flop's site, a prior partial fix, or unrelated — **unverifiable connection, not asserted**. | PROGRESS one-liner only (GAP G19). |
| 3 | **Translucent insertion-order** (draw-order dependence) | **Important, ticketed** (PROGRESS). No in-tree detail. Transition item to renderer transparency work (§7). | PROGRESS one-liner only. |
| 4 | **Unbounded retention** (chunk/GPU retention with no eviction) | **Important, ticketed** (PROGRESS). Consistent in scope with the frozen Wave-2 "no eviction" guardrail; eviction design is renderer-phase work (§7). No in-tree detail. | PROGRESS one-liner only. |
| — | **Minors list** | The integrator brief for this log expects a minors list tracked KD#12-style (severity + evidence pointer + status annotation, entry retained, history kept). **No minors list was found by D1 in any in-tree file** (grep of `docs/` for the glitch terms hits only PROGRESS:4; no glitch report file in `docs/waves/`). D1 therefore records the minors list as **unverifiable from files** rather than inventing items (GAP G19). | Absence verified by D1 grep/`ls`; contents of `/tmp/opencode/glitch/` metrics do not constitute a findings list. |

Tracking instruction carried to D2 (§5): record #1–#4 (and the minors, once
GLITCHHUNT supplies them in-tree) as KD-style entries in the #12 mould —
numbered, severity, evidence pointer, status annotation updated (never
deleted), waiver/history retained where applicable. Until GLITCHINV's
verdict lands, #1's status is "fix in working tree, verification pending",
not Fixed.

## 4. Test counts (T1 verification PENDING — not claimed run by D1)

D1 ran **no cargo** (per brief). Counts below are the Wave-2 reconciled
baseline (`wave-02-log.md` §3: 491 run = 470 Wave-1 + 21 Wave-2, zero lost)
plus Wave-3 reviewer-reported scoped runs. **Workspace 494 is EXPECTED, not
verified** — T1's workspace build/test/clippy/`fmt --check`/`gate.sh --quick`
run (→ `wave-03-t1.md`) is PENDING, and this log must not be read as claiming
it ran.

| Crate | Wave-2 baseline run | Wave-3 change | Expected now | Evidence status |
|---|---:|---|---:|---|
| `mc189-game` | 43 (play 12) | **+3** `look_delta` pins (`play.rs:1418-1449`) | **46** | R2 ran `cargo test -p mc189-game --offline -j 2 look_delta` → 3 passed, 0 failed; "game total now 46 = 43 baseline + 3 new pins, zero lost" (`wave-03-r2.md` §B3). R1's scoped run (43 passed, §B4) predates the pins landing (instrument-only tree) — consistent, not contradictory. Clippy **not** run by R2 (cargo slot held by another agent's release build, load ~11) — clippy evidence path is T1 (R2 §B3/Gate note 6). |
| `mc189-sim` | 96 | none (`git status`: no sim files touched) | **96** | Unchanged by inventory; execution UNVERIFIED pending T1. |
| `mc189-worldgen` | 64 run + 2 ignored (+23 example tests separate) | no code/test change (I4 = data files only) | 64 (unchanged) | R3 ran the `golden_capture` example capture only (exit 0, §A3) — not a crate test run. |
| All other crates | per Wave-2 §3 | none in `git status` except `mc189-render` (depth-mask reorder, no test added in diff) | unchanged | UNVERIFIED pending T1. |
| **Workspace total (16 crates)** | **491 run** | **+3** | **494 expected (491+3)** | **PENDING T1.** Gate item 2 (≥491 reconciled, zero lost) is *expected* met by inventory arithmetic; it is not *certified* until T1 (+ Verifier gate) runs. D1 did not re-grep-count `#[test]`s this wave — baseline arithmetic is carried from `wave-02-log.md` §3 + the +3 diff-verified pins. |

Example tests remain outside the workspace count (Wave-2 standing:
`golden_hash` 13 + `golden_capture` 10). Note for T1/Verifier: the
`glow_renderer.rs` depth-mask hunk (§1.1) and the `play.rs` I3+I5 hunks are
all in the same uncommitted tree T1 must build — a T1 PASS implicitly covers
compilation of the glitch fix, but **not** its visual A/B verification
(that is GLITCHINV's, GAP G19).

## 5. Remaining / known items at log time

| # | Item | Owner | Evidence / status |
|---|---|---|---|
| 1 | **Border live PASS owed (quiet rerun).** One single-Cascade, load-labelled run of the *current* `tools/border_click_test.py` with the post-I3 binary and `--mouse-factor 1.0`; HUD-confirm `pos x ∈ [15,16)` before transcribing any tool PASS; evidence control break+place cleanly; else honest LIMIT-REACH/INTERFERENCE transcription. Closes gate item 4 on either outcome. | **T2** | Harness PASS as a tool, effect LIMIT-REACH (§3.6, R2 Gate notes 1–4). GAP G16. |
| 2 | **Bare clean-desktop certifying run owed.** No-competitor bare launch ≥5 windows/40 s with `certifying_clean_desktop=true`, or clean FAIL + integrator-signed exception, or labelled BLOCKED rollover to Wave 4 (gate item 7 options). The existing labelled competitor-present PASS certifies nothing. | **T2** (run) / **integrator** (exception signature) | §3.6 (R3 gate caveat). GAP G16. |
| 3 | **Depth-mask fix verification owed.** GLITCHINV A/B verdict in-tree (before/after adjudication on the *current* working-tree code, incl. which binary each capture ran); until then Critical #1 is "fix present, verification pending" (§1.1/§3.7) and must not be summarised as Fixed anywhere (KD/TODO/PROGRESS). | **GLITCHINV** (+ integrator acceptance) | Fix diff-verified by D1; session A/B dirs exist, verdict absent. GAP G19. |
| 4 | **Restated-bound certification runs owed.** PERF1 (runbook-as-written execution) + PERF2 (independent repeat, fresh idle-control floor, debug D1 walk, G6 `stream_ms_total` ±5% band check, startup labelled-not-gated) on certifying loads (<2.0 before, <3.0 during, no competitor cascade **or cargo** — harness I8-M1 means PERF must cargo-check manually), classified by I7 with loads always passed (I7-M1), loaded-constancy checked (I8-M2 anomaly lesson). Idle telemetry reported; contended runs repeated, never averaged. | **PERF1 + PERF2** | Bound text + classifier ready (§3.1–3.2); no Wave-3 PERF file in-tree. GAP G17. |
| 5 | **T1 full-matrix verification owed** (workspace 494 expected, clippy incl. game crate R2 could not run, `fmt --check`, `gate.sh --quick`, new-pin enumeration). | **T1** | §4. GAP G15. |
| 6 | **Safety + Verifier owed.** Safety: public-tree `--history`, diff scan incl. `tools/*.py` + the out-of-template `glow_renderer.rs` hunk, frozen-format/API audit. Verifier: `gate.sh` **and** `gate.sh --release` both exit 0 on the settled tree, stage tables verbatim. | **Safety / Verifier** | Neither file in-tree. GAP G18. |
| 7 | **KD entries owed by D2** (all from citable in-tree sources — no invented text): (a) **KD#12 annotation** — bound restated, spec §5 pointer, waiver history retained, dual-form walk2 citation (§3.2); (b) **sensitivity calibration** — X11 2.000× slave+master duplication, halved helper, net 1.000, Wayland unchanged (source: `play.rs:437-451` comment + R2 §B2; the brief's "I3 §5" text is not an in-tree file, GAP G20; R2 Gate note 5 says a corrected constant needs no KD — D2/integrator decide KD-entry vs runbook-note, but the `--mouse-factor` default/docs update is owed either way); (c) **+32 attribution** — external activation-break remesh, clean A/B identical, H1/H2/H3 rejected, historical activated-legacy intermediates artefact-prone (source: R1 §B2–B3; brief's "I5 §4" likewise not in-tree); (d) **glitch-hunt tickets** #1–#4 + minors KD#12-style once GLITCHHUNT supplies the minors in-tree (§3.7) — #1 annotated "fix in working tree, verification pending", never Fixed early; (e) **`DEBUG_VERTS` runbook row** — `CASCADE_STREAM_DEBUG_VERTS=1` (+ `CASCADE_STREAM_BUDGET=1` prerequisite) in runbook §3 env table (R1 §A3 note); (f) **TODO** Wave-2 gate bullet → closed (PASS-WITH-WAIVER, `a045cfc`) + new Wave-3 section; **PROGRESS** Wave-3 row (integrator). KD#11/#7/#8/#9 unchanged per spec §D2. | **D2** (+ integrator for PROGRESS row) | No Wave-3 KD/TODO text in-tree (D1 grep-verified). GAP G21. |
| 8 | **Verdict-harvest completeness.** In-tree now: S1 spec, R1–R4. Missing in-tree verdict files: T1, T2, PERF1, PERF2, Safety, Verifier, GLITCHHUNT, GLITCHINV (each spec §2.5 requires the owned report *before* reporting done — session-only verdicts do not count). Implementer (I1–I8) reports were never required as files by spec §2.5; their evidence lives in `/tmp/opencode/w3*` + reviewer summaries — harvestable only via R1–R4 (see GAP G20). | Respective agents; integrator last | §2 roster. GAPs G15–G20. |
| 9 | **Wave-2 closeout addendum owed (spec §8 D1 scope, outside this file).** Append to `docs/waves/wave-02-log.md`: banner flip IN PROGRESS → CLOSED/PASS-WITH-WAIVER ref `a045cfc`, verbatim transcription of Wave-2 R1–R4/RF3/T1/T2/Safety/Verifier verdicts from integrator-supplied session texts, unsupplied items marked `SESSION-ONLY-UNRECOVERABLE` (Wave-2 G13/G14 material), G6–G12 items listed closed-by-addendum or permanently session-only. At log time `wave-02-log.md` still reads IN PROGRESS (§1 header, D1-verified). This brief forbade editing it (ONLY `wave-03-log.md`), so the addendum remains owed by Wave-3 D1/integrator after this pass. | **D1 (addendum pass) / integrator** | GAP G22. |
| 10 | **Tickets carried from reviews** (all non-blocking, none silently dropped): I7-M1/M2/M3, I8-M1…M5 (§3.6); R2 notes (within-chunk steering residual hole is disclosed-in-tool + HUD-confirm rule; `--allow-competitor`-adjacent precapture-crosshair logging nit); R3 nits (bare_wake unreachable branch :634, `--min-windows` no lower bound — explicit-flag only, recorded); R1 notes (post-I3 +22 line-ref refresh at rebuild; historical +32-total vs live +16 gap). | Owners / T2 / PERF as noted per ticket | R1–R4 files (§2). I8-M1/M2 should be fixed or worked around (manual cargo check + loaded-column check) before any certifying claim (R4 §B4). |

## 6. Decisions log

1. **Restated bound replaces (never edits) the old text — jitter floor
   budgeted, cap re-derived not stretched (spec D-a, §5).** The Wave-1
   §5.6.4 bound (`max≤60`, `hitches==0`) is uncertifiable on this host:
   zero-work frames reach 59.5–61.8 ms (3/99 idle windows, incl. a `jobs=0`
   control) in Wave-2 PERF2, and KD#12 waived it on exactly that evidence.
   The restated §5 budgets the floor explicitly (idle excluded-but-reported
   G3 with HOST-ANOMALY >90 ms; streaming cap 75 = ~62 ms floor stack +
   ~14 ms job, observed worst 71.6) while staying ~4× below legacy
   straight-cross frames (329–370 ms), so regression detection is retained.
   Historical FAIL texts stand unedited; runbook §8.2 + KD#12 annotation
   carry the new text with a pointer back. Self-tripwire: a future idle
   control floor >65 ms forces integrator re-derivation — no silent
   stretching. G6 (`stream_ms_total` ±5% of the 5076–5255 ms Wave-2 band or
   explained) keeps timing drift visible under the new cap.
2. **Walk2 dual-form citation rule (R4 binding adjudication).** "71.6 ms /
   2 hitches — FAIL under the superseded wave-2 bound (PERF2 §5.1
   FAIL-stated, historical, unedited), PASS under restated §5 (G1≤75,
   G2≤2)". Rationale: spec §5 is the contract I7 encodes and derives its
   cap from walk2's 71.6; §I7's "FAIL-G1/G2-historical-note" label is a
   drafting error its own gloss contradicts; classifier applying current
   rules with raw numbers shown is the correct behaviour. Any future
   re-citation of a pre-Wave-3 run follows the same dual form (old verdict
   under old bound + verdict under §5 with loads), never a silent rewrite
   in either direction.
3. **Mouse factor is backend-dependent and host-measured (I3 outcome (a)).**
   Nominal 0.0023 rad/raw-count on both backends; X11 halved because this
   host's X server delivers slave+master RawMotion copies to winit's root
   selection (2.000× measured on XTest **and** evdev/uinput, warp-null,
   ppp=1.0). Wayland branch untouched (no pair mechanism; unmeasurable on
   this X11-only host — spec §3 cut). The factor therefore lives behind the
   existing `wayland_backend()` split as a measured host/stack constant,
   not a universal sensitivity change: on a hypothetical X11 host without
   dual delivery the halving would under-turn 2×, which is why the
   calibration record (§5 item 7b) must state host, injection paths and
   warp A/B, and why hardware-mouse recalibration remains honestly out of
   wave scope (spec §3). Pitch clamp stays at the call site; helper stays
   unclamped and pinned.
4. **Dump probe retained, gated, additive (I5).** `CASCADE_STREAM_DEBUG_VERTS=1`
   per-chunk settle dumps stay in-tree default-off (pure insertion, existing
   probe formats untouched, inert when unset) for Waves 6–15 use, even
   though they proved no pump fix: evidence instrumentation that names
   culprit chunks is wave infrastructure, not debris. The temporary mouse
   instrument, by contrast, was removed before landing (measurement scaffolding
   vs retained probe is the distinction: the dump is env-gated product-tree
   diagnostics with a named future consumer). Its runbook §3 row is owed
   (§5) so the gate is discoverable.
5. **LIMIT / BLOCKED / INCONCLUSIVE-contended are valid terminal verdicts,
   not failures to hide (spec §I2/§5/§9/§10).** Border automation-LIMIT
   closes gate item 4 as honestly as an effect-confirmed PASS would;
   bare-wake `BLOCKED-WINDOW-STATE` rolls to Wave 4 labelled; contended
   perf runs are INCONCLUSIVE-contended (never PASS/FAIL) and repeated,
   never averaged with clean runs. R2's rejection of runs 4/5's tool PASSes
   and R4's refusal to call the contended fps smoke certifying are the
   worked examples: a verdict that overclaims its evidence class
   (`PASS-border-exercised` without HUD confirmation, a labelled bare PASS
   read as clean certification) is a defect this wave explicitly guards
   against in-tool (docstring/caveat prints) and in-review.
6. **Carried spec decisions (unchanged this wave):** D-b mouse outcome is
   measurement-led (fix *or* document — landed as fix); D-c goldens complete
   to 11 with frozen `GENERATOR_LABEL` (bumping would invalidate the 3
   committed baselines for zero signal); D-d evidence-in-tree rule binding
   for every non-implementer role from Wave 3 on. Cuts honoured (§3): no
   atlas-decode mitigation code (renderer scope), no probe-format change
   for the bound (reader-side classification instead), no Wayland sensitivity
   work, no full runbook line-ref rewrite, no real-hardware mouse calibration.

## 7. Wave 4 readiness checklist

Readiness means readiness to close Wave 3 and open plan Wave 4 (still inside
the Waves 1–5 Foundation phase, `docs/PLAN_100_WAVES.md:57-62`; the phase
exit — one command builds/tests the whole repo clean — is *not* yet met:
Verifier's dual `gate.sh` runs are pending). Wave 4 must not jump the phase
gate, and must carry forward: FNV spec v1 + ChunkGolden v1 (now 11/11 files,
frozen label), restated §5 bound + I7 classifier semantics, `look_delta`
backend split, gated DEBUG_VERTS dump, streaming queue semantics incl.
C5-superseded retain, and the never-delete KD rule.

Still required before Wave 4 (all unchecked at log time unless noted):

- [ ] **T1/T2 landed in-tree** (`wave-03-t1.md`: 494 reconciled or honestly
      failed, clippy/fmt/`gate.sh --quick`; `wave-03-t2.md`: quiet border
      rerun with `--mouse-factor 1.0` + HUD-confirm, spawn control, bound
      walks, golden capture-twice/corruption, binary exits, `STREAM_JOBS`
      garbage).
- [ ] **PERF1+PERF2 certification:** restated §5 bound certified or honestly
      failed on certifying (load-labelled, cargo-checked) runs; fresh idle
      floor; debug D1; G6 band check; idle telemetry in-tree.
- [ ] **Bare wake disposition in-tree:** certifying clean PASS, or clean
      FAIL, or integrator-signed exception, or labelled BLOCKED rollover —
      one of the four, signed. (Gate item 7.)
- [ ] **GLITCHINV verdict in-tree** for Critical #1 (depth-mask fix
      verified or ticketed with KD#12-style record); GLITCHHUNT minors list
      supplied in-tree and ticketed by D2. No silent carry of the
      `glow_renderer.rs` hunk.
- [ ] **D2 landed:** KD#12 restated annotation (dual-form walk2), sensitivity
      calibration record + `--mouse-factor` doc/default fix, +32 external-break
      KD annotation, glitch tickets #1–#4+minors, `DEBUG_VERTS` runbook §3 row,
      TODO Wave-2-closed + Wave-3 section, PROGRESS Wave-3 row drafted for
      integrator. KD#10 (`ChangeGameMode`) explicitly unchanged — still
      **Wave 61+** multiplayer scope (`KNOWN_DIFFERENCES.md:28`), not Wave-4
      work.
- [ ] **Safety + Verifier:** public-tree/history PASS; `gate.sh` +
      `gate.sh --release` both exit 0 with stage tables in-tree; banner
      flips only then.
- [ ] **Wave-2 closeout addendum** appended to `wave-02-log.md` (banner flip
      + verbatim verdict harvest / `SESSION-ONLY-UNRECOVERABLE` marks) —
      spec §8 D1 scope, GAP G22.
- [ ] **Integrator:** independent rebuild + retest (plan gate #5), tally
      reconciled (template 21 + GLITCHHUNT/GLITCHINV + any F agents; cf.
      GAP G23), countersign; only then Wave 4 launches.

**Renderer-phase (Waves 6–15) transition items seeded by GLITCHHUNT** —
ticketed now, *designed* in the renderer phase, not pulled into Wave 4
foundation scope ahead of the Waves 1–5 exit:

- **Important #2 — atlas filter flip-flop / no-gutter:** lands in the
  Waves 6–15 *mipmap policy* + per-chunk GPU hardening work
  (`PLAN_100_WAVES.md:64-69`); needs GLITCHHUNT's mechanism/repro text
  in-tree first (currently PROGRESS one-liner only, §3.7).
- **Important #3 — translucent insertion-order:** lands in *transparency
  sorting* (Waves 6–15); same evidence prerequisite.
- **Important #4 — unbounded retention / eviction:** the frozen Wave-2
  "no eviction" guardrail ends in renderer-phase *per-chunk GPU buffers
  hardening*; eviction policy (what to drop, when, at what cost to the
  settle oracle) is a renderer-wave design decision, ticketed here so
  Wave 4 does not re-litigate it ad hoc.
- **Critical #1 — depth_mask/clear-order:** *not* a Waves 6–15 transition
  item if GLITCHINV verifies it in Wave 3 (one-line reorder, §1.1); it
  becomes one only if verification fails, in which case it is carried as a
  ticketed Critical with KD#12-style record — never as silent debt.
- The DEBUG_VERTS dump (§3.4) and the screenshot-diff harness (Waves 6–15
  exit) are the measurement bridge: glitch evidence from Wave 3's session
  captures should be re-expressed as reproducible screenshot-diff scenes
  when the renderer phase opens, not carried as `/tmp` screenshots.

Already in place (IN-TREE VERIFIED unless noted): spec (S1); runbook §8.2
restated bound (I1, R1-verified); border/bare/classifier/fps tools (I2/I6/I7/I8,
R2/R3/R4-verified as tools); mouse fix + pins (I3, R2-verified, scoped test
run); gated verts dump (I5, R1-verified); 11/11 goldens (I4, R3 recapture-
verified); R1–R4 verdicts in-tree; depth-mask reorder in working tree
(GLITCHINV fix present, verification pending).

## Appendix — evidence snapshot (2026-12-14, D1 read-only checks)

- Docs read in full: `docs/waves/wave-03-spec.md`, `wave-03-r1.md`,
  `wave-03-r2.md`, `wave-03-r3.md`, `wave-03-r4.md`,
  `docs/waves/wave-02-log.md`, `docs/PROGRESS.md`,
  `KNOWN_DIFFERENCES.md` (#12 at :39, #10 at :28),
  `docs/waves/wave-02-perf2.md` (§5/§5.6.4-application at :277-372, floor
  evidence §§3–4 cited therein), `docs/PLAN_100_WAVES.md` (phases :57-70).
  Code read/grepped: `play.rs` mouse helper/call-site/gate/pins + full
  `git diff -p`; `glow_renderer.rs` `begin_frame` (:885-928), layer-state
  depth-mask writer (:683), filter block (:639-663), full `git diff -p`;
  `git status --short` / `git log --oneline -2` (HEAD `3771c3c` on `a045cfc`).
  Session existence checked (not adjudicated): `/tmp/opencode/glitch/`
  (incl. `after6/`, `before6b/`), `w3mouse/`, `w3i5/`, `w3border/`, `w3bare/`,
  `w3fps/` listings. No cargo run, no live game run, no commit by D1; the
  only file written is this log.
- Evidence gaps found by D1 (Wave-2 G6–G14 stand as recorded in
  `wave-02-log.md` Appendix; their Wave-3 transcription is GAP G22):
  - **G15** — No T1 report in-tree: workspace 494 (game 46 = 43+3, sim 96)
    is expected-by-arithmetic + R1/R2 scoped runs only; clippy/fmt/
    `gate.sh --quick`/full workspace execution UNVERIFIED (R2 explicitly
    did not run clippy). Gate item 2 unsigned.
  - **G16** — No T2 report in-tree: quiet border rerun (final-form harness,
    `--mouse-factor 1.0`, HUD `pos x∈[15,16)`, control place-back) and
    certifying clean-desktop bare run both owed. Border stands
    LIMIT-REACH; bare stands labelled-non-certifying. Gate items 4/7
    closable only via T2's report or signed exception.
  - **G17** — No PERF1/PERF2 Wave-3 reports in-tree: restated §5 bound not
    yet certified on any fresh Wave-3 run; fresh idle-control floor, debug
    D1, and G6 `stream_ms_total` band check all owed. Walk2 PASS-new is a
    reclassification of Wave-2 data (R4), not a Wave-3 certification.
  - **G18** — No Safety report and no Verifier dual-gate (`gate.sh` +
    `--release`) stage tables in-tree; exit item 1 UNVERIFIED. Banner
    remains IN PROGRESS.
  - **G19** — No GLITCHHUNT/GLITCHINV verdict files in-tree: Critical #1's
    fix is diff-verified in the working tree but its A/B verification is
    session-only; Important #2/#3/#4 mechanism texts and the entire minors
    list are unverifiable from in-tree files (PROGRESS one-liner only).
    Nothing glitch-related may be summarised as Fixed until this closes.
  - **G20** — No I3/I5 implementer report files in-tree: the integrator
    brief's "I3 §5" calibration text and "I5 §4" attribution text could not
    be read or transcribed by D1 (no such files exist; `docs/waves/` holds
    spec + R1–R4 only). Citable substitutes used here: `play.rs:437-451`
    comment + pins (I3), R1 §B2–B3 + gated dump (I5). D2 (§5 item 7) must
    source its KD texts from those, or the missing sections must be landed
    in-tree by their owners/integrator.
  - **G21** — D2 not landed: KD#12 restated annotation, sensitivity/+32/glitch
    KD entries, `DEBUG_VERTS` runbook §3 row, TODO Wave-3 section all absent
    (D1 grep-verified: no `Wave 3`/`DEBUG_VERTS` in `TODO.md`, KD still ends
    at Wave-2 #11/#12); PROGRESS has no Wave-3 gate row.
  - **G22** — Wave-2 closeout addendum not landed: `wave-02-log.md` banner
    still IN PROGRESS at log time; verbatim Wave-2 verdict harvest +
    `SESSION-ONLY-UNRECOVERABLE` marks (Wave-2 G13/G14) are spec-§8 D1 scope
    outside this file's ONLY-file brief. Wave-2 gaps G6–G14 are therefore
    neither closed nor re-adjudicated by this log.
  - **G23** — Plan-tally breakdown unverifiable: PROGRESS reads 63/2100
    (integrator-owned); 48+15 arithmetic is consistent with S1+I1–I8+R1–R4+
    GLITCHHUNT+GLITCHINV but no in-tree ledger proves which agents the count
    includes (D1/T/PERF/D2/Safety/Verifier pending at snapshot). Final
    tally is the integrator's at gate time.
  None of these were filled by invention; each is assigned an owner in
  §2/§5/§7, and anything D1 could not verify from files is flagged above —
  chiefly the GLITCHHUNT minors/mechanisms (G19), the I3 §5/I5 §4 texts
  (G20), and all T1/T2/PERF/Safety/Verifier execution claims (G15–G18).
