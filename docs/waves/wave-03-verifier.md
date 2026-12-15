# Wave 3 — Final Verifier report

- **Role:** Final Verifier of Wave 3. Independent, read-only except this
  file; no edits, no commit. Fixes nothing; go/no-go to the integrator.
- **Repo / HEAD:** `/home/ltsber/minecraft-1.8.9-rust`, `main`,
  HEAD `b6d67c2f09af6dd8ef56172cb29139f7f88598a6`
  (`feat(wave3): runbook restatement, harness tools, mouse fix, depth-mask fix`).
- **Environment for every cargo run:**
  `TMPDIR=/home/ltsber/.cache/mc189-tmp`, `CARGO_BUILD_JOBS=2` / `-j 2`,
  `--offline` (gate.sh also exports `CARGO_NET_OFFLINE=true` and clamps jobs ≤2).
- **Read for this verdict:** `docs/waves/wave-03-spec.md` (§5 bound, §9 exit
  gate), `wave-03-log.md`, `wave-03-t1.md`, `wave-03-t2.md`,
  `wave-03-perf1.md`, `wave-03-perf2.md`, plus spot-checks of
  `KNOWN_DIFFERENCES.md` (#12–#19), `TODO.md`, `docs/PROGRESS.md`,
  `crates/mc189-game/src/play.rs`, `crates/mc189-render/src/glow_renderer.rs`.
- **Gate logs (session evidence, summaries transcribed verbatim below):**
  `/tmp/opencode/w3ver-gate-full.log`, `/tmp/opencode/w3ver-gate-release.log`.
- **Desktop state throughout verification:** the two pre-existing competitor
  Cascades were present before, during, and after both gate runs and at the
  final check (2026-12-14 ~21:54 IST, load1 11.50):
  pid **566205** and pid **732770** (`pgrep -ax cascade`). Neither was
  touched, activated, raised, clicked, or signalled by this verifier. This
  is the load-bearing environmental fact for §9.3/§9.7 below.

## 1. Gate runs (both live, this verifier)

### 1a. `./scripts/gate.sh` (FULL default) — exit 0

Verbatim summary from the run:

```
==================================================================
SUMMARY  (mode=default jobs=2 total=1m44s)
STAGE                  RESULT     TIME  DETAIL
---------------------- ------ --------  ------
preflight              PASS         1s  cargo 1.99.1
fmt                    PASS         5s  cargo fmt --all --check
fmt-fallback           SKIP         0s  no non-member crates
build                  PASS        18s  cargo build --workspace --offline -j 2
test                   PASS        53s  cargo test --workspace --offline -j 2
clippy                 PASS        25s  cargo clippy --workspace --all-targets -- -D warnings
test-fallback          SKIP         0s  no non-member crates
clippy-fallback        SKIP         0s  no non-member crates
public-tree            PASS         1s  python3 tools/check_public_tree.py --history
smoke-launcher         PASS         0s  CASCADE_LAUNCHER_SMOKE=1 target/debug/cascade-launcher
smoke-game             PASS         1s  --help/--version exit 0 (target/debug/cascade)
---------------------- ------ --------  ------
passed=8 failed=0 skipped=3
==================================================================
gate.sh: GATE PASS
```

Exit code: **0**.

### 1b. `./scripts/gate.sh --release` — exit 0 (first live run of this stage)

Spec §9.1/§8 require both forms live; the `release-game-help` stage had
never run live before (gate.sh header: "only lightly exercised"). This
verifier ran it to completion on the settled tree: release build of
`mc189-game` finished (`Finished release profile … in 36.25s`), then
`cascade --help` on `target/release/cascade` printed Usage and exited 0,
stage PASS (38s).

Verbatim summary from the run:

```
==================================================================
SUMMARY  (mode=--release jobs=2 total=3m04s)
STAGE                  RESULT     TIME  DETAIL
---------------------- ------ --------  ------
preflight              PASS         0s  cargo 1.99.1
fmt                    PASS         5s  cargo fmt --all --check
fmt-fallback           SKIP         1s  no non-member crates
build                  PASS        10s  cargo build --workspace --offline -j 2
test                   PASS      1m15s  cargo test --workspace --offline -j 2
clippy                 PASS        51s  cargo clippy --workspace --all-targets -- -D warnings
test-fallback          SKIP         0s  no non-member crates
clippy-fallback        SKIP         0s  no non-member crates
public-tree            PASS         2s  python3 tools/check_public_tree.py --history
smoke-launcher         PASS         1s  CASCADE_LAUNCHER_SMOKE=1 target/debug/cascade-launcher
smoke-game             PASS         0s  --help/--version exit 0 (target/debug/cascade)
release-game-help      PASS        38s  release build + cascade --help exit 0 (target/release/cascade)
---------------------- ------ --------  ------
passed=9 failed=0 skipped=3
==================================================================
gate.sh: GATE PASS
```

Exit code: **0**. The Wave-2 `--release` stage gap is closed by this run.

## 2. Test reconciliation — 494 workspace, zero lost

Summed independently from the `test result:` lines of this verifier's FULL
gate log (34 suites): **494 passed, 0 failed, 6 ignored** (ignored = the 5
non-doc ignores of the Wave-2 accounting — launcher 1, anvil 1, gui 1,
worldgen 2 — plus 1 `mc189-render` doc-test ignore, exactly as T1
reconciled). The `--release` gate log sums identically: **494 / 0 / 6**.

Per-crate run counts (this verifier's gate log, agreeing with
`wave-03-t1.md` §Stage 2): launcher 51+2 (`launcher_logic`) = 53, anvil 12,
assets 25+5 (`fixture_install`) = 30, audio 27, core 9, game **46**,
gui 29, java-math 0+9 (`random_oracle`) = 9, nbt 4, protocol47 38,
registry 8, render 31, sim 96, testutil 20, world 18, worldgen 57+7
(`golden_baselines`) = 64. Total **494** = Wave-2 baseline 491 + 3 new
`look_delta` pins (`play.rs:1418-1449`), **zero lost**. Example tests are
outside the 494, as in Wave 2.

Example forms, run by this verifier (not gate stages):

| Command | Result | Exit |
|---|---|---:|
| `cargo test --offline -j 2 -p mc189-worldgen --example golden_hash` | **13 passed, 0 failed** | 0 |
| `cargo test --offline -j 2 -p mc189-worldgen --example golden_capture` | **10 passed, 0 failed** | 0 |

## 3. Exit-gate assessment (spec §9, exact items)

| §9 item | Verdict | Evidence |
|---|---|---|
| 1. `gate.sh` **and** `gate.sh --release` exit 0 | **PASS** | §1 above: FULL 8/0/3 exit 0; `--release` 9/0/3 exit 0 incl. first live `release-game-help` PASS. |
| 2. Workspace test/clippy/fmt green; ≥491 reconciled, zero lost | **PASS** | Gate fmt/build/test/clippy PASS in both runs; 494 reconciled (§2), =491+3 pins, T1 independently 494. |
| 3. Restated bound (§5) certified or honestly failed by PERF1+PERF2 on certifying runs; idle reported | **BLOCKED-EXCEPTION** | Neither auditor certified. PERF1: **INCONCLUSIVE-contended — NOT CERTIFIED** (420 s poll to load1<2 reached 1.96, release walk load-clean 1.80/≤2.40, but competitors 566205+732770 present before/during/after every run; raw classifier FAIL G1 worst 100.0 ms/G2 30 recorded as non-certifying diagnostic; idle G3 PASS, no HOST-ANOMALY). PERF2: **BLOCKED-BY-COMPETITOR — NOT CERTIFIED** (31 polls/605 s, competitor-free+load1<2 never occurred; one diagnostic release walk raw G1 119.9 ms/G2 30 + idle G3 UNKNOWN-LOAD; debug not run). T2 walks likewise INCONCLUSIVE-contended (before 3.80/3.94, during 5.16/4.46, competitor-present). Per §5, contended ⇒ INCONCLUSIVE, never PASS/FAIL. Idle telemetry was reported by all three. **Settled oracle exact everywhere** (369012/326624/303104/276472/282072, `at_frame` 142/205/445/742/967, `jobs_total` 142/168/194/277/345 in PERF1, PERF2, T2, both profiles) — that is oracle correctness, not bound certification. |
| 4. Border: effect confirmed or honest LIMIT | **PASS** | T2 **PASS-border**: HUD `pos 15.1 72.8 8.5` (x∈[15,16), edge column) in aim+break shots; break +16 verts, place-back −16 exact restore, `pending_after=0`, `loaded=49` throughout (no chunk-cross confound); spawn control break +32 PASS (control place-back LIMIT-no-effect in that run — noted, does not negate the border item; the same place mechanic worked twice in fly mode). Neighbour-chunk attribution remains structural (`reprepare_block`), as I2/R2 honestly state; the probe proves the effect. |
| 5. Mouse: factor measured + decided | **PASS** | I3 outcome (a): delivered motion exactly 2.000× (XTest + evdev, warp on/off null A/B, `ppp=1.0`); fix `look_delta` (`play.rs:448-451`, X11 half-scale, Wayland unchanged, call site :929) + 3 pins; KD#13 Fixed; T2 spot-check 100 px → yaw 0.0°→13.2° = 0.230 rad (net 1.000×). No unresolved 2× folklore. |
| 6. +32: mechanism named; equality restored or KD disposition | **PASS** | R1/I5 clean A/B identical 245/245 per-chunk rows (all 5 centres, both modes); live repro +16 in chunk (0,0) attributed to external/activation break; H1/H2/H3 rejected; no pump fix (none proven); disposition KD#14 Closed-attributed, gated per-chunk dump retained (`CASCADE_STREAM_DEBUG_VERTS`, `play.rs:1068` gate, verified present). |
| 7. Wake: clean PASS or clean FAIL + signed exception; BLOCKED rolls to Wave 4 | **BLOCKED-EXCEPTION** | T2 strict certifying run: **BLOCKED-WINDOW-STATE, exit 2**, not launched (566205 + 732770 pre-existing). Diagnostic `--allow-competitor` run: tool PASS, 12 windows/40 s, but `certifying_clean_desktop=False` — explicitly non-certifying, not used as a PASS. I6/R3 labelled run likewise non-certifying. A certifying PASS was impossible without touching protected foreign windows, which no agent may do. Spec path is labelled rollover, §4 below. |
| 8. Goldens: 11 baselines parse/reproduce; FNV untouched | **PASS** | 11 `*_dim0.golden.txt` files present in-tree (ls-verified); T1 recapture 11/11 byte-identical, R3 independent recapture 11/11; example tests 13+10 PASS by this verifier (§2); HEAD diff adds the 8 new golden files only, no FNV/ChunkGolden spec files touched (`GENERATOR_LABEL` frozen). |
| 9. Public-tree/history OK; all verdicts in-tree; D1/D2 merged-ready; wave-02 addendum landed | **BLOCKED-EXCEPTION (docs debt)** | Public-tree: PASS in both gate runs (`check_public_tree.py --history`) and §5 scan below. In-tree verdicts now: S1, R1–R4, T1, T2, PERF1, PERF2 (untracked, §5), D1 log + D2 (KD/TODO) landed in HEAD `b6d67c2`, and this verifier file. **Still missing in-tree:** (i) the Wave-2 closeout addendum appended to `docs/waves/wave-02-log.md` (banner there still reads IN PROGRESS; TODO's Wave-2 closure is not the addendum), (ii) a standalone Safety report file (Safety ran session-side per the integrator brief — FAIL on the old PROGRESS line, since reworded; my §5 re-scan corroborates the substance, but no `wave-03-safety.md` exists), (iii) a standalone GLITCHINV file (see extra item). The `wave-03-log.md` banner also still reads IN PROGRESS — a write-time snapshot predating T1/T2/PERF1/PERF2/D2/verifier, superseded by those files; integrator flips it at commit. This is integrator-owned docs debt, not a code blocker, but §9.9 as written is **not** a clean PASS. |
| Extra (user-requested): depth-mask fix | **PASS** | Code verified by this verifier in the current tree: `gl.depth_mask(true)` at `glow_renderer.rs:906`, before `clear_color`/`clear(COLOR_BUFFER_BIT\|DEPTH_BUFFER_BIT)` in `begin_frame` (:885) — the exact reorder. KD#15 Status: **Fixed** (Wave 3, 2026-12-14): "Live A/B proven by GLITCHINV: 73% hole frames pre-fix (purist revert, same play.rs) → 0/55 post-fix"; HEAD `b6d67c2` message likewise ("73% holed frames -> 0, proven A/B"). Honesty note: no standalone GLITCHINV report file is in-tree (`wave-03-log.md` §1.1/§3.7, written before D2, still says verification PENDING; A/B session material under `/tmp/opencode/glitch/` exists) — the citable in-tree pointers are KD#15 + the commit message + the code reorder above. |

## 4. Competitor-blocked items: exception assessment

**Question:** do §9.3 (bound certification) and §9.7 (bare certification),
both blocked solely by competitor Cascades 566205 + 732770, justify
**PASS-WITH-EXCEPTIONS** (Wave-2 jitter-waiver precedent, KD#12), or must
the wave **FAIL-stay-open** until certifying reruns exist?

**Facts bearing on the decision:**

1. The blocker is persistent, documented at every poll, and outside code
   control. PERF1 polled 21×20 s to first reach load1<2 (1.96) and still
   had both competitors; PERF2 polled 31×/605 s and a competitor-free +
   load1<2 window **never occurred** (even at load1 1.17/1.54/1.64 the pair
   was present). T2, PERF1, PERF2, and this verifier all found the same two
   pids alive before/after every run; they were still alive at verifier
   close (~21:54, load1 11.50). Own-window FPS under contention is ~35–36
   vs the clean ~60 ceiling — three cascades share one 4-core host, so the
   raw contended breaches (release G1 100.0–119.9 ms / G2 30 hitches; debug
   D1 407.9–433.6 ms) cannot be attributed to the budgeted streaming path,
   and §5 correctly forbids calling them PASS **or** FAIL.
2. Everything that *can* be certified without a competitor-free desktop
   **is** certified: both gates exit 0 live (incl. first `--release`),
   494 tests reconciled, settle oracle exact at all five centres in both
   profiles across three independent auditors, border effect HUD-proven,
   mouse factor closed and spot-checked, +32 attributed, goldens 11/11,
   depth-mask reorder in tree. No code defect is waived by the proposed
   exceptions.
3. Supporting (not certifying) bound evidence exists from Waves 2–3:
   classifier validated (self-test 20/20, hand-checked windows in T2/
   PERF1/PERF2); Wave-2's clean walk2 reclassified PASS under restated §5
   in dual form (71.6 ms ≤75, 2 ≤2 hitches — R4 binding reading); the
   streaming pump is unchanged in Wave 3 (I5 proved no pump fix; this
   wave's `play.rs` changes are the mouse helper and the default-off dump
   probe). This is materially weaker than Wave 2, where clean runs existed
   and met intent — Wave 3 has **no** clean certifying run — so the
   exception must be labelled as such and must not borrow Wave-2's
   "intent met" language for Wave 3.
4. Agents are forbidden to touch the competitor windows (correctly: one is
   the user's, one the integrator's). Staying open until their owners close
   them makes the gate hostage to desktop state, not code state; the spec
   itself anticipates this for bare (§9.7 BLOCKED rolls forward labelled)
   and for contended runs (§5 INCONCLUSIVE, never PASS/FAIL).

**Judgement:** PASS-WITH-EXCEPTIONS is justified **only** as a signed,
labelled exception carrying exact owed reruns (below) as named Wave-4-first
tasks — following the KD#12 mould (history retained, waiver recorded,
future obligation stated), not as a silent pass. It is **not** justified as
a clean PASS, and the §5 bound / bare wake must nowhere be described as
certified on Wave-3 evidence. If the integrator is unwilling to sign the
exceptions and carry the reruns, the correct verdict reverts to
**FAIL — stay open** (see exact wording below). §9.9 docs debt follows the
same mould: integrator lands the wave-02 addendum + Safety summary (or
carries them as named debt) at commit; it does not block the code gate.

**Owed reruns (exact; owners: user closes 566205, integrator closes 732770
— agents must not kill foreign windows):**

1. Preconditions: both competitor windows closed by their owners; verify
   `pgrep -x cascade` empty, no Cascade in `wmctrl -l`, no cargo process;
   poll `/proc/loadavg` until load1 <2.0 before and <3.0 at every sample
   during (spec §5).
2. Bare, certifying: `DISPLAY=:0 python3 tools/bare_wake_check.py --label w3cert`
   (default strict, **no** `--allow-competitor`) → require exit 0, tool
   PASS ≥5 `cascade-fps` windows/40 s, `certifying_clean_desktop=true`.
3. Bound, certifying: `DISPLAY=:0 python3 tools/fps_harness.py --mode walk
   --timeout 90 --jobs 1 --stream-budget --label w3certrelwalk` then
   `python3 tools/stream_classify.py --profile release --load1 <max during>
   --load1-before <before> <err>` → require `VERDICT: PASS` (G1 ≤75 ms,
   G2 ≤2, G3 idle reported; hand-check one window vs raw line; G6 band
   check only on this certifying run). Plus idle control 60 s and, if load
   stays <3, debug walk 180 s classified `--profile debug` (D1 ≤250 ms, no
   frame ≥500 ms). One release walk (≤2 attempts; retries only for
   transient spikes, never averaged with contended runs).
4. Record results in-tree (new perf/bare report or addendum), then the
   integrator closes E1/E2 in KD#12-style annotation. Until step 4, the
   exceptions remain open and the bound/bare items remain **not certified**.

## 5. Tree / remote state

- **Workspace membership:** `cargo metadata --offline --no-deps` → **16
  members** (cascade-launcher, mc189-anvil, mc189-assets, mc189-audio,
  mc189-core, mc189-game, mc189-gui, mc189-java-math, mc189-nbt,
  mc189-protocol47, mc189-registry, mc189-render, mc189-sim,
  mc189-testutil, mc189-world, mc189-worldgen). Exit 0.
- **Would-stage set (`git add -n -A`, before this file): 5 files** —
  `docs/PROGRESS.md` (M), `docs/waves/wave-03-perf1.md`,
  `wave-03-perf2.md`, `wave-03-t1.md`, `wave-03-t2.md` (all untracked).
  Small docs-only set; no code, assets, or binaries. Including this
  verifier file the set is 6.
- **TEMP / forbidden scan over would-stage files:** word-boundary
  `\bTEMP\b` = **0** (also `\bTEMPORARY\b` = 0). Forbidden-token battery
  over the same 5 files, word-boundary: the purged external-project name
  (deliberately not reproduced in this report) = **0**, `Mojang` = 0,
  pre-rewrite hashes `a045cfc` / `5e31f3f` = 0 each.
- **PROGRESS reword verified:** `git diff docs/PROGRESS.md` shows the
  integrator's reworded line (stale "committed locally (not pushed)" +
  dead-hash text replaced by the PUBLIC/b6d67c2 line); the working-tree
  file contains none of the scanned tokens above. This corroborates the
  post-SAFETY-FAIL fix (no in-tree Safety file exists — §3 item 9).
- **Public-tree:** `check_public_tree.py --history` PASS in both gate runs.
- **Post-check tree drift (integrator attention):** after the §5 checks
  above and after both gate runs, one additional untracked file appeared
  that this verifier did **not** create:
  `crates/mc189-render/examples/check_atlas.rs` (mtime 2026-12-14
  21:54:40 +0530, 30 lines; word-boundary `\bTEMP\b`/forbidden battery = 0
  over it). `git add -n -A` at verifier close therefore lists **7** files
  (the 5 above + this verifier + that example). The gates in §1 ran on the
  tree **without** it; if the integrator stages it, `gate.sh` (clippy
  `--all-targets` covers examples) must be re-run on the tree including it
  before relying on §1. If it is scratch/probe material, exclude or delete
  it at commit instead. Either way this drift is outside this verifier's
  control and does not change the §9 assessments of the gated tree.
- **Remote:** `git ls-remote origin HEAD refs/heads/main` →
  `b6d67c2f09af6dd8ef56172cb29139f7f88598a6` for both, identical to local
  HEAD. HEAD has **not** advanced beyond `b6d67c2` (no newer wave-03 docs
  commits); all Wave-3 code/tool/golden/D1-log/R1–R4/D2 content is already
  in that pushed commit, and the remaining Wave-3 reports above are
  uncommitted working-tree state awaiting the integrator's commit.

## 6. Recommended gate verdict (exact wording)

> **Wave 3 gate: PASS-WITH-EXCEPTIONS** — `scripts/gate.sh` and
> `scripts/gate.sh --release` both exit 0 live on HEAD `b6d67c2`
> (Verifier, this report); test/clippy/fmt, border, mouse, +32, goldens,
> and depth-mask items PASS. Restated-bound certification (§9.3) and
> bare-wake certification (§9.7) are **BLOCKED-EXCEPTION**: competitor
> Cascades 566205 + 732770 (user/integrator-owned) were present throughout
> PERF1, PERF2, T2, and verification, so no certifying run exists; exact
> owed reruns are specified in §4 and are carried as Wave-4-first tasks.
> §9.9 docs debt (wave-02 addendum + in-tree Safety file) is integrator-
> owned and to be landed at commit. This is **not** a clean PASS and claims
> **no** §5-bound or bare-wake certification on Wave-3 evidence; absent
> integrator signature on these exceptions and reruns, the verdict reverts
> to **FAIL — stay open**.

Go/no-go to integrator: **GO-WITH-EXCEPTIONS as worded above** — commit may
proceed only with the exceptions signed/recorded (KD#12 mould) and the §4
reruns carried by name; the settled oracle, both gate exits, and all
non-blocked §9 items are certified by this verification.
