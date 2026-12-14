# Wave 2 (Foundation hardening cont.) — Specifier Briefs I1–I8, R1–R4, T1–T2, PERF1–PERF2, D1–D2, Safety, Verifier

Plan: `docs/PLAN_100_WAVES.md` template (21 agents/wave, §30-54), Waves 1-5 phase.
Base: Wave 1 committed `5e31f3f`, gate PASS, 470 tests (`docs/PROGRESS.md`).
This file is the Specifier's **only** deliverable. No agent commits; no edits outside owned files.
All cargo: `TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2 … -j 2 --offline`, one cargo process machine-wide.
Load-bearing input: `docs/waves/wave-01-perf2.md` §5 (streaming) — I1 implements it verbatim except §3 clarifications.

## 1. Tree snapshot at spec time (2026-12-14, HEAD `5e31f3f`) — re-verify at launch

- `git status`: only ` M docs/PROGRESS.md` (integrator-owned, pre-existing; no agent edits it, plan §218).
- Tests: Wave-1 gate **470 run**; specifier `--list` = 476 incl. 5 ignored (worldgen×2, gui/anvil/launcher×1).
  T1/V1 recount run/ignored explicitly — never copy 470 blindly.
- `play.rs` (901 lines): `WorldAdapter` :55-61; `raycast_voxel`/`BlockHit` :67-136; `light_chunk` :303-313;
  `prepare_chunk_at` :315-322; `ensure_chunks` :328-375; `PlayApp` :446-468; `new` :471-514 (sync 49-chunk
  `ensure_chunks(0,0)` :481-487; spawn `height_at(8,8)` :489); `prepare_chunk` :516-526; `reprepare_block`
  :530-548; `step_player` :550-588 (adapter :575,:585); fps probe :602-632 (`CASCADE_FPS_LOG` :510);
  streaming call :722-728; raycast call :734-739 (`REACH=6`); fog 40→90 :777-782; draw :784-787;
  `run()` :872-901 (`ViewportBuilder` :873-876, no active/visible). Zero tests in play.rs.
- `voxel.rs` (348 lines): `VoxelWorld{pub store}` :13-15; `load_chunk` :26-39; `is_loaded/set_block/block`
  :41-58; `BlockWorld` impl :67-71; private `fill_sky_light_from_heightmap` :81-93; `RayHit{pos,normal,dist}`
  :95-106; `raycast` :115-210; 6 tests. Public signatures frozen (§2).
- **Dedupe parity traps (both impls read):** (a) Light — play fills `clamp(h,0,256)..256` (raw heightmap 0 →
  lit 0..256); voxel fill treats raw 0 as 63, else `raw.min(256)`. Agree raw 1..256; generated chunks store
  `effective_top+1` (`terrain.rs:581-585`), so raw 0 is hand-made-only. (b) Raycast — play starting-voxel
  normal always `[0,1,0]`; voxel dominant-axis-negated. Both lowest-axis ties, `-step` face normals. Play
  lacks finiteness/overflow guards voxel has. Eye-in-air finite rays (only gameplay case) must agree — I2 proves it.
- `main.rs`: allows :21-29 (`panorama` dead_code; `panorama_gl` dead_code+2 clippy; `voxel` dead_code+
  `manual_range_contains`); policy comment :8-20 (panorama→Waves 26-35, voxel→play dedupe). `real_main`
  :331-351 only `--help/--version`. **Verified live:** `--help/--version`→0, `-h/-V/--bogus`→2. USAGE :40-55.
- `inventory.rs` (sim): `#[allow(clippy::manual_div_ceil)] click` :439; `(count+1)/2` :523-525 + overflow
  comment; `count:u8` :15; `split`=`min(count)` :91-103; existing pin count-5 only (`right_pickup_half…` :1240).
- Orphans: **8 crate `target/` dirs remain**, ~3.1 GB (anvil 84M, audio 114M, game 1.3G, gui 217M, registry
  20M, render 1.1G, sim 148M, testutil 57M, rechecked). Root `target/` intact; `.gitignore` covers `target/`
  (status already clean of them); `local-assets/` present, never touch.
- Goldens: no `tests/golden/`, `seeds.txt`, or `golden_capture.rs` (verified absent). Landed FNV dual pin:
  `golden_hash.rs` (domain `mc189-golden-hash-v1`, `EMPTY=0xc00e37e738ae6104` :139) + independent
  `tests/golden_baselines.rs` (7 tests/6 pins) + `wave-01-golden-baselines.md`. testutil unused outside itself:
  `golden.rs` ChunkGolden v1, `seeds.rs` REGISTRY 11 (@:319-332), `sha256_domain` (`sha256.rs:93`).
  worldgen Cargo.toml has no dev-deps. `Chunk.sections` pub + `section()` (`world/lib.rs:137,168`) — capture feasible.
- `gate.sh`: jobs≤2 clamp, TMPDIR default, offline, exit 0/1/2, fallback SKIP-no-non-members; smoke-game
  `--help/--version` only. Nobody owns gate.sh in Wave 2.
- I5 deps (pinned, read in registry): eframe/egui-winit 0.29.1, winit 0.30.13. `ViewportBuilder::with_active`
  exists but is **Unsupported on X11/Wayland** (egui `viewport.rs:401`, winit `window.rs:431`) — alone it won't
  fix the stall. `ViewportCommand::Focus`→`focus_window()` (egui-winit `lib.rs:1467`). `request_repaint()` at
  play :593 schedules only the *next* frame; PERF2 §1.2 stall = first `RedrawRequested` never arrives.
- PERF2 baselines: rel idle 59.9-60.0 FPS (vsync cap), dbg 58.6; 49/49 chunks, `vertices~369012`; sync startup
  residue ~1.22s rel/~7.92s dbg post-atlas; gen ~8.5/~45ms, prepare ~16/~116ms per chunk; straight cross ~284ms/~1.94s.

## 2. Frozen invariants (all agents)

1. **FNV spec v1 frozen** (domain, order, EMPTY pin; `golden_hash.rs` + `golden_baselines.rs` untouched;
   seed42 r2 debug/release diff-empty, SHA `5cf47cac…`). **ChunkGolden v1 + `sha256_domain` frozen** (testutil src untouched).
2. **No f64-order change** in noise/worldgen/sim; no fast-math. Only deliberate behavior changes: I3 at
   `count==255`, I2's two degenerate alignments, I5 wake levers, I7 `-h/-V` spellings. All else bit-identical.
3. **MSRV 1.74:** `is_ok_and` (1.70) and unsigned `div_ceil` (1.73) OK; `is_none_or` (1.82) forbidden.
4. **Public APIs frozen:** `VoxelWorld`/`RayHit`/`raycast`, `Inventory::click`, `Chunk/ChunkStore`.
   I2 may change only private `fill_sky_light_from_heightmap` (to play semantics; R2 flags it).
5. **Streaming guardrails (PERF2 §5.4):** play.rs only (I1); no threads; no eviction; `LOAD_RADIUS`/fog/`REACH`/
   physics unchanged; settled meshes pure fn of (chunk, neighbours, atlas) — order must not affect settled result.
6. No commits/network/sudo/parallel cargo; raw chunk data never committed. **No auto mouse-capture on launch** (I5).
7. **Standard scoped commands** (every code implementer, in the integrator's cargo window):
   `TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p <crate>`;
   `… cargo clippy --offline -j 2 -p <crate> --all-targets -- -D warnings`;
   `cargo fmt -p <crate>` then confirm diff confined to owned files (`git diff --stat` + `git status --short`).
   A scoped run that passes on unowned files you didn't touch is not evidence — report only your crate's result.
   Baseline counts to quote in reports: game 24, sim 94, worldgen 57+2 ignored (+7 golden_baselines, +13 example tests
   via `--example golden_hash` only), testutil 20 (Wave-1 log §3; recount if your brief adds tests).

## 3. Sequencing & clarifications (binding)

- **Phase 0:** integrator quiescence + §1 re-verify, announce cargo windows.
- **Batch A (parallel, disjoint):** I3 (sim), I4 (shell), I6 (worldgen example + `tests/golden/*`),
  I8 (runbook from this spec's env table; I1 deviation = I1 defect, I8 doesn't chase it).
- **Batch B (serialized on play.rs): I1 → I2 → I5.** Never concurrent; each step's tests+clippy green before next.
  I1's recorded walk numbers are I2's parity oracle (R2/T2 check drift *between* steps). I2 refactors I1's pump.
- **I7 after I2** (main.rs); may parallel I5 (disjoint), sharing the cargo queue.
- Then R1–R4 → owner fixes + re-review → T1–T2 → PERF1–PERF2 → D1–D2 + Safety → Verifier → integrator rebuild.
- **Clarifications to PERF2 §5** (follow; log deviations, never silent):
  - **C1** Centre change: `pending_prepare.retain(desired)` too (PERF2 mandates gen-retain only; unmeshed
    out-of-square chunks re-queue on revisit — safe, saves jobs).
  - **C2** `CASCADE_STREAM_JOBS`: None/empty/non-numeric→1, `"0"`→legacy-unlimited, `1..=8` as-is, `>8`→8.
    Pure `parse_stream_jobs(Option<String>)->usize`, unit-tested (§4/I1).
  - **C3** Settled-line totals are cumulative since start — separate counters from per-window resets.
  - **C4** Walk height: target `height_at`; `>0→h+2.0`, `==0→74.0` (spawn fallback :490-493); `fly=true`, `vel=0`.
  - **C5** Clear `pending_reprepare` on rebuild iff Chebyshev(old centre, pc)>1 (PERF2 §5.4.7 adopted).

**Ownership at a glance (disjoint except the serialized play.rs/main.rs chains in §3):**

| Agent | Owns | Notes |
|---|---|---|
| I1 | `play.rs` | streaming/probe/walk/startup; first on play.rs |
| I2 | `play.rs`, `voxel.rs`, `main.rs` voxel-allow lines only | after I1; dedupe parity oracle = I1 numbers |
| I3 | `crates/mc189-sim/src/inventory.rs` | code + same-file tests; KD text is D2's |
| I4 | nothing tracked (8 dir deletions) | shell-only, explicit paths |
| I5 | `play.rs` `run()`/wake lines | after I2; never concurrent with I1/I2 |
| I6 | new `golden_capture.rs`, worldgen dev-dep line, new `tests/golden/*` | FNV files read-only |
| I7 | `crates/mc189-game/src/main.rs` | after I2; allows audit + `-h/-V` |
| I8 | new `docs/waves/wave-02-fps-runbook.md` | docs-only, parallel-safe |

## 4. Implementers I1–I8

### I1 — Streaming budget in play.rs (PERF2 §5.4–5.6) · Owns `crates/mc189-game/src/play.rs` ONLY
- **Fields** (after `prepared` :449, §5.4.1): `pending_gen` (desired, not in store), `pending_prepare`
  (in store, unmeshed), `pending_reprepare` (meshed border neighbours, lowest priority) — all nearest-first
  (asc sq. distance to `stream_center`, ties `(dz,dx)`, **i64** widening, `contains` dedup); `stream_center`;
  `stream_jobs` (C2); `stream_log`; probe counters (per-window max/hitches/jobs/stream_ms + C3 cumulative
  totals + monotonic `frame_count:u64` — `probe_frames` resets/120, don't reuse for scripting).
- **Rebuild** (only when `pc!=stream_center`, §5.4.2+C1/C5): desired=7×7; gen retain-desired + add missing +
  sort; prepare retain-desired + add loaded-unmeshed (`chunk_meshes.is_none()`) + sort; reprepare retain/clear + sort.
- **Pump** (replaces `ensure_chunks` at :722, same order — after ticks, before break/place; budget=`stream_jobs`,
  0→`usize::MAX`): priority **prepare > generate > reprepare**, 1 job each. Gen = `generate_chunk`+`light_chunk`
  +`insert_chunk`, sorted-insert into `pending_prepare`, enqueue meshed 8-neighbours (not pending-prepare) to
  `pending_reprepare`. **No `neighbours_loaded` gate** (settled result converges via gen-scan reprepares, §5.1c).
  Delete `ensure_chunks` + free `prepare_chunk_at` (:315).
- **`prepare_chunk_now(pos)`** (§5.4.6 shared edit path) = `prepare_chunk` (:516) + remove pos from both pending
  queues + push `prepared` iff first successful mesh. Pump prepares and `reprepare_block` (:530, **immediate,
  unbudgeted**, guard :544 kept) both call it — edits appear same frame, edited chunk never lingers queued.
  `prepared` push-on-mesh (not at generation) is the only semantics timing change; draw loop unchanged.
- **Startup** (§5.4.4): sync gen+light **only (0,0)** (~8.5/~45ms); other 48→`pending_gen`, centre→`pending_prepare`,
  `prepared` empty. Spawn `height_at(8,8)` needs exactly the centre. Legacy JOBS=0 drains on first update (freeze
  shifts one frame — accepted, settled identical). No collision-blocking on unloaded chunks (transient air, as today's edge).
- **Draw/fog/teleport (§5.4.5/5.4.7):** pending chunks are absent from `prepared` → holes show fog clear colour;
  reprepare-pending chunks keep drawing their previous mesh (preferred to a hole). Nearest-first keeps holes
  peripheral; a straight cross settles ~21 jobs (~0.35s rel). Do **not** shrink `LOAD_RADIUS` or raise fog to hide
  holes. Teleports: rebuild drops out-of-square pending gens; loaded out-of-square chunks stay (no eviction);
  queue order is a pure function of (player chunk path, budget) — determinism preserved, all on the update thread.
- **Probe** (`CASCADE_STREAM_BUDGET=1`, exact `"1"` like :510): per-frame `raw_secs` (:596)→max/hitches(>50ms);
  `Instant` around pump; every 120 frames after `cascade-fps`:
  `cascade-stream: frames=120 max_ms=… hitches>50ms=… jobs=… stream_ms=… pending_gen=… pending_prep=… pending_reprep=… loaded=… prepared=…`;
  on queues empty-transition: `cascade-stream-settled: at_frame=… loaded=… prepared=… vertices_desired=… jobs_total=… stream_ms_total=…`
  (`vertices_desired`=vertex sum :609-619 filtered to current 7×7).
- **Walk** (`CASCADE_STREAM_WALK=1`, before player tick): at frames 180/420/660/900 teleport
  `(1,0)→(2,0)→(3,3)→(6,3)` per C4 (ungenerated target intended). Probe/walk never exit process.
  Pure helpers (sort/desired/neighbours8/`parse_stream_jobs`) + play.rs unit tests, no GL: sort incl. teleport
  coords; parse table None→1 `"0"`→0 `"1"`→1 `"8"`→8 `"9"`→8 `"abc"/"-1"/""`→1; dedup/sorted-insert.
- **Commands:** `cargo test -p mc189-game`; clippy `-D warnings` game crate; fmt confined to play.rs.
  Matrix (activation per PERF2 §1.2; pre-first-teleport windows excluded): rel+dbg × {JOBS=0, default 1, =2}
  with `BUDGET=1 WALK=1 FPS_LOG=1 timeout 60`.
- **Accept (PERF2 §5.6.4 — gate):** budgeted **rel post-teleport `max_ms≤60`, `hitches>50ms=0`**; **dbg
  `max_ms≤250`, no frame ≥500ms**; legacy reproduces ≥200ms rel/≥1.5s dbg (validates probe); **A/B settled
  `vertices_desired` equal** at (6,3) (+equal loaded/prepared, then 2× `jobs=0` windows); manual break/place
  incl. border visible same frame, chunk absent from queues next stream line; seed42 r2 diff-empty. Misses are
  findings — don't silently turn knobs. Record matrix (profile×mode×max_ms×settle jobs/frames) for the log.

### I2 — Voxel dedupe (after I1) · Owns `play.rs`, `voxel.rs`, `main.rs` (voxel allow :27-29 ONLY)
- `store:ChunkStore`→`world:VoxelWorld` (renderer `&world.store`, HUD `world.store.len()`, spawn `height_at`).
  Route via API: pump gen→`world.load_chunk`, `is_loaded/block/set_block` (break :745, place :761 via `world.set_block`).
  **Delete** `WorldAdapter`, `raycast_voxel`+`BlockHit`, `light_chunk` from play.rs; `step_player` passes `&world`
  to `move_entity`/`tick` (bind `let w=&self.world` if borrowck needs it). Break/place use `voxel::raycast(&world,…REACH)`
  → `RayHit{pos,normal}` (ignore `dist`); call-site guards unchanged.
- **Light (trap a):** private voxel fill := play semantics — `start=raw.min(256)`, **no** 63-case (raw0→0..256),
  comment play-parity. Pins: raw0 sky(y=0)=15; raw64 sky below 64 =0 (extend `load_chunk_generates…` :318).
- **Raycast (trap b):** adopt `voxel::raycast` wholesale. Differential test (normal-air down/level/diagonal/tie,
  zero/NaN/huge-dir, max_dist edge, inside-stone): normal finite cases **exact**; only diffs allowed = start-normal
  (up vs dominant) + finiteness guards, each pinned+commented deliberate. Any normal-case diff = STOP + report.
- `main.rs`: remove `#[allow(dead_code)]` on `mod voxel` (:27); remove `manual_range_contains` (:28) only if I2
  fixes voxel test warnings (clippy proves), else keep+report for I7. No other main.rs/panorama edits.
- **Accept:** tests+clippy green **without** voxel dead_code (proves methods live via play — route through them,
  never re-add allow); grep `WorldAdapter|raycast_voxel|fn light_chunk` in play.rs empty; post-I2 walk settled
  `vertices_desired` == I1-recorded (both modes); spawn FNV pin unchanged. R2 verifies per-function fate.

### I3 — Inventory 255 fix (KD#7) · Owns `crates/mc189-sim/src/inventory.rs` ONLY (KD text = D2)
- **Decision: correct take, documented CHANGE.** `(count+1)/2` (:525)→`count.div_ceil(2)` (u8, MSRV 1.73).
  Comment states: *change at 255 only* — old u8 overflow (debug panic/release wrap→`split(0)` no-op); new take
  **128**, remain **127**; 0..254 identical. Remove `#[allow(manual_div_ceil)]` (:439) iff clippy clean without it.
- **Pins:** `right_pickup_half_ceil_255` (255+empty cursor→cursor128/slot127, no debug panic); sweep
  0/1/2/3/254/255→ceil/floor (0→None). Existing count-5 test (:1240) untouched.
- **Accept:** sim tests (94+new) + clippy zero; R3 hand-derives 128/127. KD#7→Fixed record is D2's (never delete entries).

### I4 — Orphan `target/` deletion (shell-only) · Owns NO tracked file; 8 dirs ONLY
- Exact list, `test -d`+`du` each first, abort-report if mismatch: `crates/mc189-{anvil,audio,game,gui,registry,render,sim,testutil}/target`
  (~3.1GB, §1). **Never** root `target/`, `local-assets/`, any `src/`; explicit quoted paths, no globs.
- Sequence: before — `cargo metadata --offline --no-deps` OK + root `cascade --help`→0. Delete listed only.
  After — 8× absent, root `target/` present, metadata+`--help` still OK, `git status` clean of them (also `ls`-verify).
  Report before/after `du`. No build needed; no concurrent cargo during deletion.

### I5 — Focus/wake polish (after I2) · Owns `play.rs` `run()` + wake lines in `new()/update()` ONLY
- Context: PERF2 §1.2 frameless stall; :593 `request_repaint` can't fire pre-first-frame. `with_active` X11-unsupported.
- **Measure ladder** (bare `DISPLAY=:0 CASCADE_FPS_LOG=1 timeout 40 ./target/release/cascade`, NO xdotool; count
  fps windows; label load): **L0** post-I1/I2 baseline → **L1** `with_active(true).with_visible(true)` in `run()` →
  **L2** `cc.egui_ctx.request_repaint()` in `new()` → **L3** one `ViewportCommand::Focus` in `new()` (document
  focus-steal; **never** auto-grab cursor). Land minimal set reaching ≥5 windows/40s bare (release).
- If none works: land L1+L2 best-effort, document remainder (runbook harness normative), D2 opens KD — integrator
  signs exception; I5 doesn't self-certify. No `main.rs/gate.sh` edits; capture/Escape logic untouched.
- **Accept:** lever table (L0–L3×windows×load) in log; bare PASS or signed exception; activated run unchanged (~60 rel).

### I6 — Golden adoption: COMPLEMENT FNV pin · Owns NEW `examples/golden_capture.rs`, worldgen `Cargo.toml` (dev-dep line ONLY), NEW `tests/golden/{seeds.txt,<slug>_dim0.golden.txt×3}`
- **Decision: complement, never supersede.** FNV dual pin (§1) is landed/cross-checked/gated; replacing it with
  unimplemented SHA code destroys evidence. ChunkGolden adds per-section hashes + presence_mask + 7 fenced hashes
  Waves 16-25 need. FNV untouched; on conflict FNV wins.
- **Frozen definition** (Wave-1 §I6): from `generate_chunk(seed,false)` as-is; scan y/z/x `(id,meta)` (absent=air);
  `terrain/chunk/storage_hash`=`sha256_domain("mc189/chunk/{terrain,chunk,storage}",…)` same stream fenced by domain;
  `biome_hash` 256 raw bytes z*16+x; `heightmap_hash` 256×u16LE; `section_hash` per allocated section (absent→no line);
  `presence_mask` bit y⇔`section(y).is_some()`; `features/structures_hash`=`sha256_domain(domain,&[])` (never copy terrain).
  **New freeze: single-part streams** (`parts=&[bytes]`) — example header states streams/domains/part-rule verbatim
  (R3 recomputes one chunk from it); pin empty-chunk SHA values in example tests.
- **Do:** `seeds.txt`=11 REGISTRY lines verbatim (:319-332; users new-world `-4731273322343239275`,
  fps-test-cr `3364116392406593341`, fps-test-world `-3369461037977538742`); CLI `--seeds-file … --user-only`
  (+`--seed`), deterministic z,x order, canonical writer, `generator default-candidate-wave02` (**candidate, not vanilla**),
  dim0, radius-1 cross (5 chunks/file). Add `[dev-dependencies] mc189-testutil={path=…}` only.
  Never edit `golden_hash.rs`/`golden_baselines.rs`/testutil src/worldgen src.
- **Accept:** seeds parse==REGISTRY(11); 3 files parse via `ChunkGolden::from_file`; capture twice→`diff -r` empty;
  FNV pins + seed42 r2 diff unchanged; clippy `--all-targets` incl. example green.
- Example unit tests (run via `--example golden_capture`, like golden_hash's suite): empty-chunk SHA pins for all
  seven hashes + one generated chunk recomputed in-test from the header spec; `--user-only` file set == 3 seeds ×
  5 cross chunks. If the byte-stream definition proves ambiguous mid-implementation, STOP and report to the
  integrator before pinning baselines (an invented stream baked into files is worse than a delayed I6).

### I7 — main.rs allow audit + `-h/-V` (after I2) · Owns `crates/mc189-game/src/main.rs` ONLY
- **Audit** (rewrite comment :8-20 to match; allows only at `mod` decls): `panorama`+`panorama_gl` dead_code (+2 clippy)
  **keep** (Waves 26-35 caller); `voxel` dead_code **gone via I2** (verify); `manual_range_contains` per I2 outcome
  (else keep+comment+follow-up; I7 doesn't edit voxel.rs). Each kept allow states its removal condition.
- **CLI (implement):** `"-h"`≡`--help`, `"-V"`≡`--version` (same stdout/exit0; USAGE shows both). All else preserved:
  `--bogus/-x`→2, `--play -h`→usage error, `--help extra`→print+0 (don't "fix" arg-ignore here). Tiny pure helpers
  `is_help_flag/is_version_flag` + unit tests (incl. `"-help"`,`"--HELP"`,`""` negatives). Binary proof = T2.
- **Accept:** game tests (24+new) + clippy green under final allow set; audit table in report. No other main.rs change.

### I8 — Runbook (docs-only) · Owns NEW `docs/waves/wave-02-fps-runbook.md` ONLY
- Self-contained (PERF executes as written; Wave-1 G2 must not recur): debug+release build cmds; probe semantics
  (`cascade-fps` 120-frame lines, discard w1, median excl. w1, vsync ceiling, `loaded/prepared/vertices~` post-streaming
  meanings, `cascade-stream(-settled)` glossary); env table (`FPS_LOG`, `STREAM_JOBS` 0/1/2..8-default1-clamp,
  `STREAM_BUDGET`, `STREAM_WALK`, `CASCADE_ASSETS`, launcher smoke); **activation caveat** (PERF2 §1.2 wmctrl/xdotool
  sequence inlined — don't depend on `/tmp/perf_audit2/harness.py` persisting; bare expectation per I5 outcome);
  stationary+walk procedure, settle reading, load labelling, sha256/host recording, numbers-only rule. No measurement by I8.

## 5. Reviewers R1–R4 (read-only + scoped cargo; verdicts transcribed by D1 — no Wave-1 G4 gaps)

- **R1→I1+I5:** PERF2 §5 fidelity (queues/priority/`prepare_chunk_now`/startup/C1-C5); **probe A/B evidence**
  (bounds, legacy-validates-probe, `vertices_desired` equality, `jobs=0` idle, edit immediacy); helper tests pin
  behavior; I5 lever honesty (bare logs, minimal lever, no auto-capture).
- **R2→I2+I7:** per-function fate grep (no play duplicates left); light raw0 + raycast differential (normal exact,
  degenerate diffs only as spec'd); post-I2 settled == I1 baseline; voxel signatures unchanged (fill change flagged);
  clippy without voxel dead_code; I7 audit table + flag tests, no other main.rs drift.
- **R3→I3+I6:** hand-derive 255→128/127 + sweep; allow-removal proven by clippy run; independently recompute one
  chunk's 7 SHA hashes from I6 header; seeds==REGISTRY; determinism; candidate labelling; FNV files untouched;
  **MSRV audit of all Wave-2 diffs** (no `is_none_or`/post-1.74 APIs).
- **R4→I4+I8:** deletion exactness (paths, root/local-assets intact, metadata+`--help` after); runbook executable
  as written (PERF confirms); I4 edited no tracked file, I8 no code.
- FAIL→ticket to owner→fix in owned files→same reviewer re-reviews.

## 6. Testers T1–T2 (independent; try to break it; sequential cargo)

- **T1 full matrix:** build/test/clippy `--workspace -j2 --offline`, `fmt --check`, `gate.sh --quick`.
  Per-crate run/ignored vs §1 (470/5); enumerate new pins (inv×2, play helpers, voxel differential/fill,
  capture tests, flag tests); total **≥470 run, zero lost**. Failure→owner ticket; T1 fixes nothing.
- **T2 streaming/parity/adversarial:** independent walk A/B (rel+dbg×JOBS0/default) vs bounds + **I1-recorded**
  settled values (cross-I2 parity); 255 pin (debug tripwire + release spot-run); `-h/-V/--help/--version`→0,
  `--bogus`→2; capture twice diff-empty + corrupted-golden rejection (temp copy); FNV `--self-check`/empty-hash
  `0xc00e…6104`/seed42 diff; orphans absent + root `--help`; gate bad-flag→2; public-tree OK;
  `STREAM_JOBS` garbage (`abc/-1/999`) clamped, no panic.

## 7. Perf PERF1–PERF2 (measure only; >5% regression explained/reverted)

- **PERF1** (executes I8 runbook): rel+dbg idle medians vs PERF2 (59.9/60.0, 58.6) — no settled-state tax;
  walk matrix (max_ms/settle/jobs) + edit-immediacy timing. Tables into log via D1.
- **PERF2:** independent repeat (cold/warm, load-labelled); startup progression — atlas→first-frame residue
  collapses ~1.22s/~7.92s → centre-only (~9/~45ms) + fill evidence; bare vs activated labelled, never averaged;
  worldgen spot-check unchanged (seed42 ~8.5/~45ms, hashes identical dbg/rel).

## 8. Docs D1–D2, Safety, Verifier

- **D1→NEW `docs/waves/wave-02-log.md` only:** per-agent table (brief/files/commands/result/deviations incl.
  C1-C5 as applied), probe/perf/test tables verbatim, I5 lever table, count reconciliation, links.
- **D2→`TODO.md`+`KNOWN_DIFFERENCES.md` only:** KD#7→**Fixed** (128/127 pin; entry retained); KD#8 voxel part→Fixed
  annotation, panorama part stays Open; KD#9→**Fixed**; KD#10 unchanged (Wave 61+); new KD #11+ only if evidenced
  (I5 remainder, streaming-fill transients) with severity+pin; TODO struck with pointers; PROGRESS row drafted in log.
- **Safety (read-only):** `check_public_tree.py --history` PASS re-run; scan diff/new files (no assets/secrets/raw
  dumps/network in scripts); formats frozen; no API break w/o sign-off; deletion left no tracked change; no agent commits.
- **Verifier (fixes nothing):** full `scripts/gate.sh` default mode on settled tree, stage table verbatim,
  PASS⇔exit 0; go/no-go to integrator (who rebuilds independently, plan gate #5).

## 9. Exit gate (all required; integrator signs — no self-certification)

1. `gate.sh` exit 0. 2. Workspace test/clippy/fmt green, ≥470 run reconciled, zero lost.
3. **Streaming:** rel post-teleport `max_ms≤60`+`hitches=0`; dbg `≤250`, none ≥500; legacy validates probe;
   A/B settled `vertices_desired` equal; idle `jobs=0`. 4. Startup centre-only (PERF2 evidence).
5. **Parity:** differential/fill pins green; voxel dead_code gone; post-I2 settled == I1 baseline.
6. **255:** 128/127 pin green dbg+rel; KD#7 closed. 7. **Hygiene:** 8 dirs gone, root/local-assets intact.
8. **Wake:** bare PASS or integrator-signed exception + runbook normative. 9. **Goldens:** seeds(11)==REGISTRY,
   3 baselines parse/reproduce, FNV unchanged. 10. **CLI/runbook:** `-h/-V`→0, `--bogus`→2; audit merged; runbook PERF-run.
11. Public-tree OK; D1/D2 merged-ready; all R/T/PERF verdicts in-tree.

## 10. Risks & decisions

- **Serialization:** I1→I2→I5 on play.rs is the bottleneck (Batch A overlaps); I2 targets I1's pump, not Wave-1 code.
- **Contention flakiness:** PERF2 loads 5–14 swung atlas 0.19s→38s — runs load-labelled/repeated; breaches get clean
  repeats, never silent re-baselining. **Reprepare churn** (est. ≤~20 extra jobs) judged via `jobs_total`, not a gate alone.
- **I5 X11 risk:** `with_active` unsupported there (verified) — ladder + signed-exception path prevent false PASS.
- **I6 segmentation** is a new freeze — header spec + R3 recompute + empty pins precede trusting baselines.
- **Decisions:** D-a serialize I1→I2→I5 (parity-oracle chain); D-b I7 absorbs CLI work, I8=runbook;
  D-c goldens complement-not-supersede; D-d panorama allows stay (Waves 26-35); D-e 255 fix is documented change;
  D-f no eviction/threads/fog changes, no auto-capture — Wave 2 removes freezes, not features.
