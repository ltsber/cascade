# Wave 5 — Verifier report (independent final verification)

- **Role:** Final Verifier of Wave 5, independent live re-execution.
  Read-only on code; **only this file written**. No commit.
- **Repo:** `/home/ltsber/minecraft-1.8.9-rust`, HEAD
  `d924ce5ba5e1f91e3e176eb129cfe70490ada347`
  (`docs: wave 4 gate signature PASS-WITH-EXCEPTIONS, progress rows`)
  plus the uncommitted Wave-5 tree (32 files before this report, §5).
- **Environment for every cargo run:** `CARGO_BUILD_JOBS=2`, `-j 2`,
  `TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`
  (gate.sh also exports `CARGO_NET_OFFLINE=true` and clamps jobs to ≤2).
  Toolchain: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`,
  `cargo 1.99.1 (5f94df478 2026-08-27)`.
- **Read in full before running:** `docs/waves/wave-05-spec.md` (§14
  exit gate :712-727, §5/§11.2 bound + pin rule, §7.3, §15 R-7),
  `wave-05-t1.md`, `wave-05-t2.md`, `wave-05-perf1.md`,
  `wave-05-perf2.md`; plus (for the §14.4 mapping) `wave-05-r1.md`,
  `wave-05-r2.md`, `wave-05-r3.md`, `wave-05-r4.md`, `wave-05-log.md`
  (D1), `wave-05-animals.md` (I8-doc/DOCFIX), runbook §8.2, and
  `docs/waves/wave-04-verifier.md` as the format precedent.
- **Logs (outside repo):** `/tmp/opencode/wave05-verifier/`
  (`gate-default.log`, `gate-release.log`, each `.exit` wall record,
  `golden_hash.log`, `golden_capture.log`,
  `would_stage_before.txt`, metadata scan output in-session).
- **Competitors:** Cascade pids **50795** and **202963**
  (`./target/release/cascade`) were present before, during and after
  the gate runs and at verification close (10:04 IST). This verifier
  never activated, raised, clicked, screenshotted or signalled them.
  They are irrelevant to the gate (no window is opened by gate
  smokes) and fatal to bound certification (§3.2) — exactly as in
  PERF1/PERF2-W5. Settings state at close: `~/.config/cascade`
  absent, no `./cascade-settings.json` (the PERF pin was restored by
  PERF1/PERF2 and is still absent).

## 1. Gate runs — live, both profiles exit 0

| Run | Command | Exit | Wall (external) | Gate-reported total |
|---|---|---:|---:|---:|
| Default | `env CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp ./scripts/gate.sh` (09:55:17–09:56:32 +05:30) | **0** | 75 s | `total=1m14s` |
| Release | `… ./scripts/gate.sh --release` (09:56:41–10:01:36 +05:30) | **0** | 295 s | `total=4m55s` |

Verbatim SUMMARY blocks from the live logs:

```text
==================================================================
SUMMARY  (mode=default jobs=2 total=1m14s)
STAGE                  RESULT     TIME  DETAIL
---------------------- ------ --------  ------
preflight              PASS         0s  cargo 1.99.1
fmt                    PASS         6s  cargo fmt --all --check
fmt-fallback           SKIP         0s  no non-member crates
build                  PASS        17s  cargo build --workspace --offline -j 2
test                   PASS        35s  cargo test --workspace --offline -j 2
clippy                 PASS        15s  cargo clippy --workspace --all-targets -- -D warnings
test-fallback          SKIP         0s  no non-member crates
clippy-fallback        SKIP         0s  no non-member crates
public-tree            PASS         1s  python3 tools/check_public_tree.py --history
smoke-launcher         PASS         0s  CASCADE_LAUNCHER_SMOKE=1 target/debug/cascade-launcher
smoke-game             PASS         0s  --help/--version exit 0 (target/debug/cascade)
---------------------- ------ --------  ------
passed=8 failed=0 skipped=3
==================================================================
gate.sh: GATE PASS
```

```text
==================================================================
SUMMARY  (mode=--release jobs=2 total=4m55s)
STAGE                  RESULT     TIME  DETAIL
---------------------- ------ --------  ------
preflight              PASS         0s  cargo 1.99.1
fmt                    PASS         3s  cargo fmt --all --check
fmt-fallback           SKIP         0s  no non-member crates
build                  PASS         4s  cargo build --workspace --offline -j 2
test                   PASS        23s  cargo test --workspace --offline -j 2
clippy                 PASS         1s  cargo clippy --workspace --all-targets -- -D warnings
test-fallback          SKIP         1s  no non-member crates
clippy-fallback        SKIP         0s  no non-member crates
public-tree            PASS         0s  python3 tools/check_public_tree.py --history
smoke-launcher         PASS         0s  CASCADE_LAUNCHER_SMOKE=1 target/debug/cascade-launcher
smoke-game             PASS         0s  --help/--version exit 0 (target/debug/cascade)
release-game-help      PASS      4m23s  release build + cascade --help exit 0 (target/release/cascade)
---------------------- ------ --------  ------
passed=9 failed=0 skipped=3
==================================================================
gate.sh: GATE PASS
```

Release stage detail (verbatim from log): `Compiling mc189-sim …`,
`Compiling mc189-game …`,
`Finished release profile [optimized] target(s) in 4m 21s`, then
release `cascade --help` exit 0 with `Usage:` present. (This rebuild
touched only `target/`; sources and `git status` are unchanged —
32 files before this report, §5. The PERF1/PERF2 binary hashes in
§3.2 predate this rebuild; their oracle identities are frame/job
accounting, not hash-dependent.)

Example tests (outside the workspace count, run separately by this
verifier, 16 s combined, both exit 0):

| Example | Command essence | Result |
|---|---|---|
| `golden_hash` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_hash` | **13 passed, 0 failed** |
| `golden_capture` | `cargo test -j 2 --offline -p mc189-worldgen --example golden_capture` | **10 passed, 0 failed** |

## 2. Test-count reconciliation — 693 floor → 803 actual, zero lost

Recounted from **both** live gate logs (identical counts): summing
every `test result: ok. N passed; 0 failed; …` line per binary gives
**803 passed, 0 failed, 6 ignored** in each run. Per-crate aggregate
(lib + integration binaries), Wave-4 end-tree floor
(`wave-04-t1.md`/`wave-04-verifier.md`: 693) vs this verification:

| Crate | Wave-4 floor | Wave-5 expected (T1) | This verifier (both gates) |
|---|---:|---:|---:|
| `mc189-core` | 9 | 9 | 9 |
| `mc189-java-math` | 9 | 9 | 9 (0 unit + 9 `random_oracle`) |
| `mc189-nbt` | 4 | 4 | 4 |
| `mc189-world` | 18 | 18 | 18 |
| `mc189-worldgen` | 64 | 64 | 64 (57 unit + 7 `golden_baselines`; 2 of the 6 ignored) |
| `mc189-protocol47` | 38 | 38 | 38 |
| `mc189-assets` | 30 | 30 | 30 (25 unit + 5 `fixture_install`) |
| `cascade-launcher` | 53 | 53 | 53 (51 unit + 2 `launcher_logic`; 1 ignored) |
| `mc189-render` | 68 | 98 (R1) | **98** |
| `mc189-sim` | 177 | 229 as-executed (T1) | **247** (221 lib + 8 `tests/animals.rs` + **18 `tests/animals_wave5.rs`**) |
| `mc189-game` | 127 | 137 (R4) | **137** |
| `mc189-gui` | 29 | 29 | 29 (1 ignored) |
| `mc189-anvil` | 12 | 12 | 12 (1 ignored) |
| `mc189-registry` | 8 | 8 | 8 |
| `mc189-testutil` | 20 | 20 | 20 |
| `mc189-audio` | 27 | 27 | 27 |
| **Total** | **693** | 785 as-executed + 18 Batch-C = **803** | **803 passed, 0 failed, 6 ignored** |

Net **+110** over the 693 floor (render +30, sim +70 = +52 as-executed
+18 Batch-C, game +10), **zero lost**: every crate is ≥ its Wave-4
count and the three changed crates are strictly up. This confirms
exactly the settled-tree figure T1 labelled post-drift and D1/G36
left pending the Verifier recount — **G36 is now closed by this
recount** (both gate profiles, live). T1's as-executed stage table
(785 on the start snapshot, fmt + workspace clippy clean including
the former `seed_compare` blockers) is superseded only in that the
18-test Batch-C file had landed after its stage 2; its supplementary
rounds (`02b`/`02c` sim 247, `04c` sim clippy PASS after the author's
`if_same_then_else` fix at `animals_wave5.rs:107`) are consistent
with both live gate runs here (fmt PASS, clippy `-D warnings` PASS
workspace-wide in both).

## 3. Exit-gate items (spec §14 — all required; integrator signs)

Spec §14 exact list (:714-727): (1) `gate.sh` exit 0 default +
`--release`, clippy `-D warnings` clean on render/sim/game;
(2) tests ≥693 + new, zero lost, §7.3 headless scenarios green
(T2, ≥2 seeds); (3) live evidence — `CASCADE_SPAWN_ANIMALS2=1`
rabbit/horse/donkey/wolf/ocelot/bat wandering (T2 screenshots),
squid = headless pool + labelled live attempt, W4 showcase
regression shot, env-off unchanged, runbook §8.2 G4
parameterization in-tree (§11.2); (4) R1–R4 PASS (or fix +
re-review), PERF numbers recorded, D1/D2/Safety artifacts in-tree,
`check_public_tree.py --history` PASS. The bound-certification
question (§5 rule via runbook §8.2, §15 R-7) is assessed as its own
row because §14.4's "PERF numbers recorded" does not by itself
certify it, and PERF1/PERF2 were tasked to attempt it.

| # | Item (§14) | Assessment |
|---|---|---|
| 1 | `gate.sh` + `--release` exit 0; clippy clean | **PASS** — both exit 0 live (§1); workspace clippy `-D warnings` (superset of render/sim/game) PASS in both |
| 2a | Tests ≥693 + new, zero lost | **PASS** — 803, zero lost vs 693 (§2); examples 13+10 (§1) |
| 2b | §7.3 headless scenarios green | **PASS** — T2 Batch-C 18/18 reproduced 18/18 in both my gate runs (§3.3) |
| 2c | Restated bound certification (§5 rule) | **BLOCKED-EXCEPTION** — PERF1 + PERF2 both BLOCKED-BY-COMPETITOR (50795+202963 throughout); RD3 oracle exact in both, RD6 settle exact (PERF1); DOCFIX runbook parameterization landed (§3.2) |
| 3 | Live evidence (§14.3) | **PASS-WITH-EXCEPTIONS (PARTIAL-PASS)** — rabbit hop + bat flight PASS live; tempt/interact live frames not obtained by T2; wolf tame / ocelot / horse-coat / squid-visual / bat-hang LIMITs; panic/graze live NOT VERIFIED (§3.4) |
| 4a | R2 conditions C1–C3 | **PASS-WITH-EXCEPTIONS** — C1 functionally closed by T2 file (successor edit owed); C2 FIXKB landed + pinned; C3 deviation documented, integrator accept owed (§3.5) |
| 4b | R3/R4 minors | **PASS-WITH-EXCEPTIONS (non-blocking)** — corrected figures transcribed in animals.md/KD, in-code headers still owed; R4-1/R4-2 + G32 truncation owed (§3.5) |
| 4c | R1–R4, PERF, D1/D2/Safety, public-tree | **PASS-WITH-EXCEPTIONS** — R1 PASS; R2/R3/R4 as above; PERF recorded (certification blocked, row 2c); D1 log in-tree, D2 = modified TODO/KD, no standalone Safety file (gate stage is the evidence, W4 precedent); `check_public_tree --history` PASS in both gates (§3.6) |

### 3.1 Gate exit (item 1) — PASS

Both modes exit 0 on the settled tree as found (§1): default 75 s
wall (gate total 1m14s; test stage 35 s), release 295 s wall (gate
total 4m55s, of which the release build/help stage is 4m23s). All
8/9 non-skip stages PASS in each run (fmt, build, test, clippy,
public-tree, launcher + game smokes; release adds
`release-game-help`). The three SKIP stages
(`fmt-fallback`/`test-fallback`/`clippy-fallback`: "no non-member
crates") are the gate's designed no-op when all crates are root
members (16/16, §5), identical in both runs.

### 3.2 Restated bound certification (item 2c) — BLOCKED-EXCEPTION

Both independent perf auditors returned the same verdict, for the
same external reason, in different sessions/poll windows:

- **PERF1** (`wave-05-perf1.md`): **BLOCKED-BY-COMPETITOR —
  NOT-CERTIFIED.** 25 polls over 483 s (09:24:39–09:32:43); pids
  **50795 and 202963 present at every poll** (cargo never), load1
  1.33–3.69, load1<2 only at polls 23–24 with both competitors
  still present — no competitor-free + load<2 window ever occurred.
  Four labelled diagnostics, all competitor-present, all
  `VERDICT: INCONCLUSIVE-contended` (classifier exit 2): RD=3 walk
  90 s (raw G1/G2 FAIL, G3 UNKNOWN-LOAD; load-before 0.95 was the
  only clean load gate met; during-max 3.04 ≥3), RD=3 idle control,
  RD=3 `ANIMALS2` idle, radius-6 default idle. Debug walk not run
  (competitor + walk load-during ≥3). **RD=3 pin verified**
  (full-defaults file, `settings loaded` line 5, `loaded=49`
  settles; pin restored absent→absent) and **radius-3 oracle
  reproduced exactly, all five centres**:
  `142/49/369012/142 … 967/109/282072/345`. **Radius-6 default
  settle reproduced exactly**: `at_frame=502 loaded=169
  vertices_desired=1137728 jobs_total=502`. Animal delta
  (contended pair, RD=3, jobs=1): idle FPS median excl. w1
  25.10 → 24.75 (**Δ −0.35, −1.4%**; mean −1.5%), settle
  byte-identical ±animals; hitch attribution to animal tick/mesh
  **INCONCLUSIVE** (no µs/entity probe in-tree; mesh stats
  discarded at `play.rs:3161` per PERF1).
- **PERF2** (`wave-05-perf2.md`): **BLOCKED-BY-COMPETITOR —
  NOT-CERTIFIED** (independent repeat). 31 polls over 604 s
  (09:40:43–09:50:48); **50795 + 202963 at every poll** (cargo
  never), load1 1.01–5.10, load1<2 only at polls 26–30 with both
  competitors still present. Exactly one labelled RD=3 diagnostic
  walk 90 s (competitor-present, load-during-max 4.53 ≥3):
  `VERDICT: INCONCLUSIVE-contended` (exit 2; raw G1/G2 FAIL,
  G3 PASS). **Radius-3 oracle reproduced exactly, independently**
  (same five rows as PERF1: `142/49/369012/142 …
  967/109/282072/345`). No idle control, radius-6 spot-check,
  debug walk or animal run in the blocked branch (radius-6 settle
  and the −1.4% animal delta cited from PERF1-W5 on identical
  binary/source hashes). Pin restored absent→absent.
- This verifier additionally observed both pids still alive at
  verification close (§5 preamble), untouched throughout.

**Runbook G4 parameterization (DOCFIX) — verified landed.** I read
`wave-02-fps-runbook.md` §8.2 directly: lines 542–595 now carry the
parameterized G4 — "parameterized by effective stream radius",
`r = min(clamp(render_distance, 2, 32), 6)`
(`effective_stream_radius`, `play.rs:526-528`; default rd 12 → r=6
at `screens_ui.rs:1272`), per-radius-only application (cross-radius
mismatch = labelling error/INCONCLUSIVE, exact own-radius match =
oracle-correctness only, not certification), the **r=3 table**
(spawn/idle `loaded=49, at_frame=142, vertices_desired=369012,
jobs_total=142`; centres `(1,0)=56/205/326624/168`,
`(2,0)=63/445/303104/194`, `(3,3)=88/742/276472/277`,
`(6,3)=109/967/282072/345`), the **r=6 default settle**
(`loaded=169, at_frame=502, vertices_desired=1137728,
jobs_total=502`, no fixed walk-centre table), the **pin-RD3
certification rule** (full-defaults settings file — minimal
`{"render_distance":3}` explicitly not equivalent — verified by the
`settings loaded` stderr line **and** a `loaded=49` spawn settle;
restore/remove the pin after the run), G6 restricted to r=3, and
the classifier-coverage sentence (`tools/stream_classify.py`
encodes G1–G3/D1 only; G4 hand-checked — no code change). This
closes the Wave-4-owed docs task (D1/G30 at log time, since landed
09:45:54 per PERF2 §1.1; KD#12 Wave-5 annotation agrees). It does
**not** certify anything by itself.

Under §5's certifying definition (load1 <2.0 before, <3.0 at every
sample during, no competitor cascade/cargo; otherwise
INCONCLUSIVE-contended, never PASS/FAIL) **no run in Wave 5
certifies the bound, and no PASS is claimed from any competitor
run**. That is an external-window block (four consecutive blocked
certifications across W4–W5 PERF1/PERF2, now with two persistent
competitors), not a code failure: both settle oracles are exact on
this tree and the contended animal delta shows no >5% regression.
Item 2c is therefore **BLOCKED-EXCEPTION**, recorded independently
for PERF1 and PERF2 (never averaged), with the owed reruns in §4.1.

### 3.3 Headless Batch-C scenarios (item 2b) — PASS

T2 landed `crates/mc189-sim/tests/animals_wave5.rs` (18 tests)
through the real `AnimalWorld` bridge + production
`species_scheduler`, all PASS with measured margins (T2 Part 1):
rabbit hop arc (191/197 airborne ticks, apex +0.83, net
3.86/6.74 blocks, seeds 42/1234), panic-flee ≥3 blocks/30t,
ahead-blocked pen turn-away; squid rise/sink (amplitude 6.72,
head max 71.67 < surface top 80, never surface-pinned; dry settle
exact); bat hang invariant (`y=69.1`, vel 0) → provoked flight
5.388 blocks/30t never below floor, re-hang at flight tick 118;
wolf prey kill in 50 ticks, seeded 3-bone tame (seed 2024, stream
replicated), sit-freeze 100t / follow to 2.80 in 24t, teleport
boundary exact at 32; ocelot flee vs sneak+fish approach (27t to
1.90), seeded morph variant 2 (seed 777); pig breeding
love→`Born` midpoint→cooldown 6000→`GrownUp` (continuous scale
0.5/0.75/1.0); live-parent follow at speed 1.25; killer bunny
9× `Attack{None}` (controls zero); horse 3×Bucked→Tamed (seed 6)
+ saddle/armor, graze pitch 0.85 at tick 257, foal draws 4/1
(seed 99); two-seed determinism bit-identical. Full sim suite
221+8+18 = 247, clippy clean, fmt clean (T2 commands; T1
supplementary rounds `02c`/`04c` agree).

**Reproduced by this verifier:** the 18-test binary
`tests/animals_wave5.rs` reports **18 passed, 0 failed** in *both*
live gate logs (default and `--release` test stages), and all 18
test names from the source file appear in the default gate log
(counted by this verifier, zero missing). Interact-outcome
coverage beyond the 18 (shear/milk/dye/precedence table) is inside
the 221-test sim lib suite, green in both runs. Item 2b is PASS,
including the ≥2-seed determinism scenario as landed (#18, seeds
42/777 run twice each in-test).

### 3.4 Live evidence (item 3) — PASS-WITH-EXCEPTIONS (PARTIAL-PASS)

Exact T2 labels (real X display `:0`, own pid-resolved windows
only; the two pre-existing user/integrator instances 50795/202963
never activated/screenshotted/clicked/signalled; 56 own-window
screenshots in `/tmp/opencode/t2w5/`, logs `/tmp/opencode/t2w5/run{A,B,C}.err`):

| Behaviour | Live verdict (T2) | Evidence |
|---|---|---|
| Rabbit visibility + hop | **PASS** | brown adult + white baby airborne mid-hop frame; inter-frame ledge/pose movement (`B_hop1..6`) |
| Bat flying | **PASS** | winged silhouette, two wing poses frames apart; distant speck tracked |
| Herd ticking (probe counts) | **PASS (log-level)** | `n=8`, `kinds=Bat=1,Squid=1,Wolf=1,Ocelot=1,Horse=1,Donkey=1,Rabbit=2` to tick 3465; ~10,000 animal ticks, zero event/interact lines, no despawn |
| Tempt / interact (live) | **PARTIAL / not obtained by T2** | zero `interact` lines in all T2 runs (wolf never framed — see below); R4 §A5 summary separately credits I7's own captures with horse/donkey tame PASS live (detail body missing, G32 — §3.6). Carried Wave-4 tempt PARTIAL is therefore only partly advanced |
| Horse coat / donkey close-up | **PARTIAL** | horse-family rear/body at frame edge only (Run A t0); coat/markings not identifiable |
| Squid visual | **PARTIAL / dry-LIMIT** | seed-7 spawn is dry land; dark blob located in fly sweeps, no close-up; swim evidence is the headless pool (T2 #4) per spec §7.3 |
| Wolf tame (bone attempt) | **LIMIT / NOT VERIFIED live** | wolf never visually located on seed 7 (ridge dispersion/occlusion), so the prepared `CASCADE_TEMPT_ITEM=352` RMB attempt was never aimed; headless tame/sit/follow/teleport exact (T2 #7–#9) |
| Ocelot | **NOT VERIFIED live** | never located in sweeps; flee/sneak/tame headless-proven (T2 #10–#11) |
| Bat hanging | **LIMIT / NOT VERIFIED live (by construction)** | showcase spawns bat +6 in open sky, nothing to hang from; hang snap/invariance/re-hang headless-proven (T2 #5) |
| Panic / graze (live) | **NOT VERIFIED live** | no live hurt→panic or grazing frame exists; both headless-proven (T2 #2 panic ≥3/30t, #16 graze pitch tick 257) — carried Wave-4 §15.3 remainder |

Also recorded by T2 (outside its write scope): no wolf predation
in ~10,000 seed-7 live ticks vs the 50-tick headless kill —
plausible steep-terrain stall (`move_towards` + 1-block jump-assist
vs multi-block faces, or rabbit panic 0.45 > wolf attack 0.30);
KD#28 carries it, no live-predation claim is made here. Env-off
behaviour is R4-verified by inspection (§A3: empty world
`tick_with_input`, pick always `None`, only artefact is the
spec-mandated pitch-128 atlas build with no draw) and the gate
smokes PASS; a dedicated W4-showcase regression *shot* is not in
the T2 evidence set (T2 ran ANIMALS2 only) — listed as owed in
§4.2. Runbook parameterization: landed, verified §3.2.

Item 3 as written ("shows rabbit/horse/donkey/wolf/ocelot/bat …
wandering") is therefore met only in part live: rabbit and bat
directly observed moving with correct models, herd probe counts
log-true, the rest headless-proven through the same bridge the
live build runs. **PASS-WITH-EXCEPTIONS (PARTIAL-PASS)**, matching
the Wave-4 §15.3 handling; the owed live retry is §4.2.

### 3.5 R2 conditions + R3/R4 minors (items 4a/4b)

**R2** (`wave-05-r2.md`, overall CONDITIONAL at review time):

- **C1 (Batch-C file) — functionally closed, successor edit owed.**
  `tests/animals_wave5.rs` landed by T2 (18/18, reproduced §3.3)
  covering every §7.3 scenario R2's B5 listed, including the
  horse-foal two-draw pin (R2 O4, T2 #17). The *second half* of C1
  — updating Wave-4's `baby_pig_halved_aabb_follow_parent_inert_wave4`
  (`tests/animals.rs:373`) to the live-parent scenario — was
  **not** done: T2's brief restricted writes to two files, the
  live-parent scenario instead landed as T2 #13
  (`baby_follows_live_parent_at_follow_parent_speed`,
  `animals_wave5.rs:848`, speed exactly 1.25), and the Wave-4 test
  still passes only because its baby has `parent_id=None`. T2
  flagged this for the integrator (accept #13 as successor or make
  the edit). Non-blocking paperwork; §14.2 evidence is complete
  via #13 + §3.3.
- **C2 (killer bunny, FIXKB) — closed in code + tests.** The
  spec-owned §6.1.2-vs-§7.2 contradiction is amended exactly as
  R2 required: additive `ctx.killer_bunny` flag (bridge-set only
  for Rabbit && variant 7 && named, `animals.rs:1169,1236-1242`),
  `KillerBunnyAttack` wrapper goal delegating to the unchanged
  `AttackOnCollide`, inserted at rabbit index 2 after Panic
  (rabbit row 11→12, HopMove 7→8; `animal_goals.rs:28,55-62,1185-1232,1304-1312,1412`),
  pinned by `killer_bunny_attack_engages_only_with_flag_and_target_no_rng`
  (`:2962`) and `scheduler_rabbit_killer_bunny_at_index_2_normal_rabbit_never`
  (`:3038`), both present in my live gate logs, plus T2 Batch-C
  #14 through the production scheduler (9× `Attack{None,1.0}`,
  controls zero) and KD#25 (Status: Fixed). Formal R2 re-review
  sign-off file is not in-tree (T2 #14 + R4 §A1 are the evidence,
  D1 §5 #12) — integrator paperwork, not a code finding.
- **C3 (bat floor clamp) — deviation documented; decision owed.**
  The spec's `floor+0.5 ≤ y` clamp has no ctx probe (§3.3 froze
  only `ceiling_dist`); the omission is stated in-code at
  `animal_goals.rs:42-48` (module header) and `:1068` (struct
  docs): ceiling side clamped (`vel_y ≤ ceiling_dist − 0.5`),
  descent bounded by ordinary bridge floor collision, symmetric
  clamp one line away if a `floor_dist` probe is added later.
  T2 #5 confirms "never below floor" headless through the Flight
  mover. R2 rated this CONDITIONAL (accept-as-KD or add probe);
  the documentation half is done, the integrator accept-or-fix
  decision is still owed and recorded in §4.3. Non-blocking.
- C4/O1–O6 (ocelot retaliation extension documented; tempt-close
  `Attack{None}` wart; attacker-position ambiguity = spec R-3;
  food-`Bucked` consume convention pinned by R4 §A4; HopMove
  expiry-tick launch) remain accept/document tickets for the
  integrator (D1 §5 #12). None affects counts or scenarios above.

**R3** (`wave-05-r3.md`: I5 PASS-WITH-EXCEPTIONS, I6
PASS-WITH-EXCEPTIONS; findings register all LOW):

- **R3-A1 rabbit 864→854/44 — transcribed corrected, header still
  owed.** In-code header still reads "covers 864/898 px"
  (`model_rabbit_squid_bat.rs:35`) and "34 opaque px in no unfold"
  (`:48`). The corrected figures (R3 PIL union recount
  **854/898 covered, 44 uncovered** — 10 bounding-corner px at
  rows 15/20/24) are transcribed in-tree at
  `wave-05-animals.md:198` + mismatch register M-2 (`:517`) and
  KD#24 (`KNOWN_DIFFERENCES.md:91`), each explicitly flagging the
  header correction as owed. R3's own disposition: "when
  convenient; no code/geometry change indicated."
- **R3-B1 chestnut 4620→4627 — same status.** Header still claims
  "All 7 horse coats are alpha-identical (4620 opaque px)"
  (`model_horse_wolf_ocelot.rs:27-28`); the correction (chestnut
  **4627 px, +7 at row 68 cols {2,3,4,51–54}**, outside every
  unfold, other six coats identical) is transcribed at
  `wave-05-animals.md:247,461,518` (M-3) and KD#24/KD#26
  (including the "18 files" = 15 top-level + 3 armor recursive
  wording nit). One-geometry decision unaffected.
- R3-B4 (seeded tests pin determinism/ranges, not golden draw
  sequences) is a test-strength nit for the next touch of those
  files (T2 #17/#7/#11 do pin exact replicated streams for the
  bridge-level rolls).

Classification: **LOW, non-blocking** — the corrected numbers are
in-tree in the reference/KD docs an integrator signature can cite;
the two one-line in-code header fixes remain owed (§4.3). They do
not block the gate and do not change any geometry, texture choice
or test.

**R4** (`wave-05-r4.md`: overall PASS-WITH-EXCEPTIONS (minor
only); I8 sounds PASS in scope — 36 distinct mapped names all
present in `sounds.json`, 8 sound tests green in my gate runs):

- **R4-1** (startup log prints raw unclamped
  `CASCADE_ANIMAL_VARIANT`; behaviour correct, log cosmetic) —
  still owed, noted in `wave-05-animals.md:354`. Non-blocking.
- **R4-2** (`animal_ids` stale entries for born-then-despawned
  babies; consumers filter through `animals.get(id)`, practical
  impact negligible) — still owed (prune or document).
  Non-blocking.
- **G32 truncation (D1-flagged, verifier-confirmed):**
  `wave-05-r4.md` on disk is 289 lines and ends mid-§A4
  ("…this sequencing lives in `e" + literal
  `...[truncated 7518 chars]` tail): the §A5 (live-capture audit)
  and §B1–B8 (sounds) bodies are **not readable in-tree**. The
  summary table + execution evidence support the
  PASS-WITH-EXCEPTIONS headline and §A1–A4 bodies are present and
  audited above; A5/B detail (incl. the horse/donkey-tame-live
  credit cited in §3.4 and the 36-name sounds audit) stands at
  summary level only. Re-landing the complete file is owed (§4.3).
  Paperwork exception, not a code defect — R4 §A1–A4 findings
  R4-1/R4-2 are the only R4 minors and both are LOW.

### 3.6 §14.4 mapping (R1–R4 / PERF / D1 / D2 / Safety)

- **R1 PASS** (atlas pitch-128, 42-sprite allowlist exact,
  blocks path bit-identical, model-core extensions, layer≥2 pin).
- **R2 CONDITIONAL → PASS-WITH-EXCEPTIONS** functionally (§3.5:
  C1/C2 closed in code, C3 documented; formal re-review +
  successor edit are integrator paperwork).
- **R3 PASS-WITH-EXCEPTIONS / R4 PASS-WITH-EXCEPTIONS** (§3.5,
  minors only + G32).
- **PERF numbers recorded**: PERF1 + PERF2 in-tree (§3.2) —
  certification itself is item 2c, BLOCKED-EXCEPTION. PERF2's
  file landed after D1/D2 write time, so `TODO.md:567-569`'s
  "PERF2 verdict — PENDING" bullet is stale at signature time
  (update it when signing; the file exists and is assessed above).
- **D1** log in-tree (`wave-05-log.md`, 915 lines; its G28/G30/G31/
  G36 pending items are closed or superseded as follows: G30
  runbook parameterization landed (§3.2), G31 `wave-05-animals.md`
  landed (35,815 B, read by this verifier), G36 recount closed
  (§2), G28 PERF2 landed / Safety+Verifier = this report +
  gate public-tree stage below).
- **D2** = modified `TODO.md` (+93 lines) / `KNOWN_DIFFERENCES.md`
  (+21 lines, KD#24–28) in the would-stage set — the Wave-4 D2
  mapping, no standalone D2 file.
- **Safety**: no standalone `wave-05-safety.md` in-tree (TODO
  still lists it pending at `TODO.md:570-572`);
  `check_public_tree.py --history` PASSes inside **both** live gate
  runs (§1) and the §5 scans over the would-stage set find no
  forbidden paths — the gate stage is the evidence (Wave-4
  precedent). §14.4's explicit public-tree check is met.
- **Integrator independent rebuild** (plan gate #5, spec §12):
  still owed at signature — this verifier's gate rebuilds
  (debug + release) are verification evidence, not the
  integrator's countersignature.

## 4. Owed reruns and integrator actions (conditions of the verdict)

### 4.1 Bound certification reruns (item 2c) — close competitor windows

1. Owners close Cascade pids **50795 and 202963** (auditors may
   not touch them); poll to competitor-free + load1 <2.0.
2. Pin RD=3 per runbook §8.2 (full-defaults settings file; verify
   `settings loaded` line **and** `loaded=49` spawn settle;
   record sha256/absence before/after; restore absent→absent).
3. One certifying 90 s release walk + `stream_classify.py`
   (CERTIFIED only on a certifying-condition classifier PASS —
   competitor-free, load-before <2, load-during <3 at every
   sample), RD=3 idle control, debug walk 180 s if load stays <3
   (D1/D2), bare/legacy G5 straight-cross, radius-6 spot-check,
   and a clean competitor-free 0-vs-8-animal pair (add a µs
   probe if hitch attribution is wanted — none exists in-tree).
Until such a run exists, "restated bound certified under §5" must
be recorded for Wave 5 as **BLOCKED-BY-COMPETITOR** for both PERF1
and PERF2. **No §5 certification is claimed by this report.**

### 4.2 Live retry (item 3)

On a flat/low-relief seed (or debug-spawn framing): wolf
tame/sit/collar live frame (bone attempt actually aimed), ocelot
close-up, horse-coat/markings close-up, bat hang (ceiling-fixture
spawn — the +6 open-sky showcase cannot hang by construction),
squid visual (water spawn/pool framing; dry seed-7 LIMIT stands),
live panic frame (hurt path) and graze frame, tempt-follow /
interact live frames, and a W4-showcase (`CASCADE_SPAWN_ANIMALS`)
regression shot. Each behaviour is headless-proven today; this
retry closes the live half only.

### 4.3 Paperwork / minor fixes owed at or before signature

- R3 one-line header fixes: rabbit 864/34 → **854/44**
  (`model_rabbit_squid_bat.rs:35,48`); horse "all 7 coats
  alpha-identical (4620)" → chestnut caveat **4627, +7 px row 68**
  (`model_horse_wolf_ocelot.rs:27-28`, plus the 18-file wording).
  Corrected figures already transcribed in animals.md M-2/M-3 +
  KD#24 — LOW, no geometry impact.
- R4 complete file re-landed (G32: §A5 + §B bodies); R4-1 variant
  log clamp; R4-2 `animal_ids` prune-or-document.
- `tests/animals.rs` follow-parent successor: accept T2 #13
  formally or edit `follow_parent_inert_wave4` to the live-parent
  scenario (C1 second half).
- R2 C3 decision recorded (accept collision-bounded descent as
  KD, or add `floor_dist` probe); C4/O1–O6 accept/document.
- `TODO.md` stale bullets refreshed at signature (PERF2 pending →
  landed BLOCKED; Safety pending → gate-stage evidence;
  Verifier pending → this report + gate wording).
- Integrator independent rebuild + tally + countersignature
  (plan gate #5). KD#22 (Wave-2 closeout addendum G22) remains
  carried docs debt outside this wave's gate.

## 5. Tree / remote state

- **Workspace membership:** `cargo metadata --offline --no-deps`
  exit 0 → **16 members** (cascade-launcher, mc189-anvil,
  mc189-assets, mc189-audio, mc189-core, mc189-game, mc189-gui,
  mc189-java-math, mc189-nbt, mc189-protocol47, mc189-registry,
  mc189-render, mc189-sim, mc189-testutil, mc189-world,
  mc189-worldgen).
- **Would-stage set (`git add -n -A`, before this file): 32 files**
  — 16 modified tracked: `KNOWN_DIFFERENCES.md`, `TODO.md`,
  `crates/mc189-game/src/play.rs`,
  `crates/mc189-render/src/{atlas,lib,model,model_pig_sheep}.rs`,
  `crates/mc189-sim/src/{animal_cow_chicken,animal_goals,animal_pig_sheep,animal_sounds,animals,entities,lib}.rs`,
  `docs/PROGRESS.md`, `docs/waves/wave-02-fps-runbook.md`
  (the last is the DOCFIX §8.2 edit; TODO/KD are D2);
  16 untracked: `crates/mc189-render/src/{model_horse_wolf_ocelot,model_rabbit_squid_bat}.rs`,
  `crates/mc189-sim/src/{animal_horse_wolf_ocelot,animal_rabbit_squid_bat}.rs`,
  `crates/mc189-sim/tests/animals_wave5.rs`,
  `docs/waves/wave-05-{animals,log,perf1,perf2,r1,r2,r3,r4,spec,t1,t2}.md`.
  No other files (this matches the brief's ~31-file expectation:
  the Safety/D2 docs set + `wave-05-perf2.md` + integrator fmt/
  dedupe fixes inside the modified sim/render files). Including
  this verifier file the set is **33**.
  `git diff --stat` (tracked): 16 files, 7647 insertions,
  913 deletions.
- **Forbidden scan over the would-stage set:** forbidden **paths**
  = **0** (no `local-assets/`, `assets/minecraft/`, `.local/`
  paths, no `.jar`/`.class`/`.mca`/`.mcr`/`.png`/`.ogg`, no
  `level.dat*`); `check_public_tree.py --history` PASSes in both
  gate runs. Runtime asset *path strings* in code/docs (existing
  pattern) are not committed assets. Word-boundary `\bTEMP\b` over
  full file contents = 3 hits, **all pre-existing at HEAD and
  unchanged** (`KNOWN_DIFFERENCES.md` 1 + `TODO.md` 2, the
  historical "per-crate TEMP `[workspace]` tables" prose —
  verified present in `HEAD:` copies, identical to the Wave-4
  verifier's accounting): **added-lines scan = 0**, untracked-new
  -files scan = **0**, `\bTEMPORARY\b` = **0** in all three — the
  new content is TEMP-clean. The brief's word-boundary
  `\bhorizon\b` scan (the h-token, token not reproduced beyond the
  brief's codename, per Wave-3/4 verifier precedent) = **0** over
  full contents (case-sensitive and case-insensitive), added
  lines, and untracked files alike. (This verifier file is
  excluded from those counts, as in Waves 3/4; its own
  scan-pattern literals would otherwise self-match.)
- **Remote:** `git ls-remote origin HEAD refs/heads/main` →
  `d924ce5ba5e1f91e3e176eb129cfe70490ada347` for both (exit 0),
  identical to local HEAD. HEAD has not advanced beyond `d924ce5`;
  the 32 files above (+ this verifier) are the uncommitted Wave-5
  working tree awaiting the integrator's commit. No commit was
  made by this verifier.
- **Competitor at verification close:** pids **50795 and 202963**
  (`./target/release/cascade`) still present; untouched.

## 6. Recommended gate verdict (exact wording)

> **Wave 5 gate: PASS-WITH-EXCEPTIONS** — `scripts/gate.sh` and
> `scripts/gate.sh --release` both exit 0 live on HEAD `d924ce5`
> plus the uncommitted Wave-5 tree (Verifier, this report; 803
> tests passed, 0 failed, 6 ignored in both runs, zero lost vs the
> 693 Wave-4 floor — render 98, sim 247 = 221+8+18 Batch-C, game
> 137; example tests `golden_hash` 13 / `golden_capture` 10);
> fmt/clippy/public-tree/smokes PASS. Headless §7.3 scenarios PASS
> (T2 Batch-C 18/18, reproduced 18/18 in both verifier gate runs);
> R2 C1 is functionally closed by `tests/animals_wave5.rs` (the
> `tests/animals.rs` successor edit remains owed to the
> integrator), C2 killer-bunny is fixed in code + tests (FIXKB
> `KillerBunnyAttack` at rabbit index 2, KD#25 Fixed), and C3's
> bat floor-clamp deviation is documented in-code (integrator
> accept-or-fix still owed). Restated-bound certification is
> **BLOCKED-EXCEPTION**: PERF1 and PERF2 both
> BLOCKED-BY-COMPETITOR — Cascade 50795 **and** 202963 present at
> every poll (483 s / 25 polls and 604 s / 31 polls) and still
> present at verification close — so no certifying run exists;
> both auditors reproduced the RD=3 oracle exactly (all five
> centres) and PERF1 reproduced the radius-6 settle
> (`502/169/1137728/502`) exactly, and the DOCFIX runbook §8.2 G4
> radius-parameterization is now in-tree (verified §3.2), so the
> owed work is the §4.1 reruns (close 50795+202963 →
> competitor-free + load1<2 poll → RD-pinned certifying release
> walk + classifier PASS + idle/debug/bare controls + clean
> 0-vs-8 pair). §14.3 live evidence is **PARTIAL-PASS** (rabbit
> hop PASS, bat flight PASS, herd probe PASS; tempt PARTIAL,
> horse PARTIAL; wolf tame / ocelot / horse-coat / squid-visual /
> bat-hang LIMITs; panic/graze live NOT VERIFIED — all
> headless-proven). R3/R4 minors are non-blocking: corrected
> rabbit (854/44) and chestnut (4627) figures are transcribed in
> `wave-05-animals.md`/KD with the in-code header fixes, R4-1/
> R4-2, the complete R4 file (G32 truncation), and the live retry
> (§4.2) still owed. This is **not** a clean PASS and claims
> **no** §5-bound certification on Wave-5 evidence; absent
> integrator signature on these exceptions and the §4 reruns,
> the verdict reverts to **FAIL — stay open**.

Go/no-go to integrator: **GO-WITH-EXCEPTIONS as worded above** —
commit may proceed only with the exceptions signed/recorded and
the §4 reruns carried by name (bound re-certification in a
competitor-free window; live-frame retry on a workable seed;
R3/R4 paperwork fixes). Both gate exits, the 803-test
reconciliation, the headless Batch-C scenarios, and the C1/C2
closures are certified by this verification.

Evidence: `/tmp/opencode/wave05-verifier/gate-default.log` +
`gate-release.log` (with `.exit` wall records), `golden_hash.log`,
`golden_capture.log`, `would_stage_before.txt`; in-tree
`wave-05-t1.md`, `wave-05-t2.md`, `wave-05-perf1.md`,
`wave-05-perf2.md`, `wave-05-r1.md`, `wave-05-r2.md` (C1–C3),
`wave-05-r3.md` (R3-A1/B1), `wave-05-r4.md` (R4-1/R4-2, G32),
`wave-05-log.md`, `wave-05-animals.md`, runbook §8.2 (`:542-595`).
No code was edited and nothing was committed by the Verifier; the
only in-tree write is this report.
