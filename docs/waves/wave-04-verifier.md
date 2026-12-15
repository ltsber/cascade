# Wave 4 — Verifier report (independent final verification)

- **Verifier:** Final Verifier of Wave 4, independent (no self-certification,
  no integrator rebuild substituted). Read-only on code; the only in-tree
  write is this file. No commit.
- **Repo:** `/home/ltsber/minecraft-1.8.9-rust`, HEAD
  `d7a8f491a516e1306b44e0e596e04046f8a2feb3`
  (`feat(wave3-fix+wave4): swim/eat/hand/HUD/settings, animal framework+models`),
  identical to `origin/HEAD` and `origin/refs/heads/main` (§5).
- **Sources read first:** `docs/waves/wave-04-spec.md` §5/§9/§11/§15,
  `wave-04-t1.md`, `wave-04-t2.md`, `wave-04-perf1.md`, `wave-04-perf2.md`
  (plus `wave-04-r1.md`/`r2.md`/`r4.md`/`log.md` for the binding,
  Batch-C-condition and live-capture items).
- **Environment for every cargo run:** `CARGO_BUILD_JOBS=2`, `-j 2` (gate
  default, capped at 2), `TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`.
  Toolchain seen by the gate: `cargo 1.99.1`.
- **Logs (outside repo):** `/tmp/opencode/wave04-verifier/`
  (`gate-default.log`, `gate-release.log`, `metadata.json`,
  `addn.txt`, `seed_compare.diff`).

## Verdict up front

> **Wave 4 gate: PASS-WITH-EXCEPTIONS** — `scripts/gate.sh` and
> `scripts/gate.sh --release` both exit 0 live on HEAD `d7a8f49` plus the
> uncommitted tree (§1); 693 tests pass in both runs, zero lost (§2);
> headless species scenarios, the R2 Batch-C condition, and the R1
> binding item are closed (§3). Restated-bound certification (§3.2) is
> **BLOCKED-EXCEPTION**: PERF1 and PERF2 both ran with competitor Cascade
> pid **50795 present throughout** (this verifier observed it still
> present at verification close), so no certifying run exists; the
> radius-6 default re-baseline doc update is owed (§4). §15.3 live
> evidence is PARTIAL-PASS (wander/swim PASS, tempt PARTIAL,
> baby/graze visuals and live panic NOT VERIFIED — no hurt path in
> Wave 4; §3.4). This is **not** a clean PASS and claims **no**
> restated-bound certification on Wave-4 evidence; absent integrator
> signature on the §4 exceptions and owed reruns, the verdict reverts
> to **FAIL — stay open**.

## 1. Gate runs (live, this verifier)

Commands, run sequentially in the repo root:

```text
CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp ./scripts/gate.sh
  → exit 0, wall 148 s
CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp ./scripts/gate.sh --release
  → exit 0, wall 265 s
```

### 1.1 Default mode — verbatim summary (exit 0, gate total 2m28s)

```text
==================================================================
SUMMARY  (mode=default jobs=2 total=2m28s)
STAGE                  RESULT     TIME  DETAIL
---------------------- ------ --------  ------
preflight              PASS         0s  cargo 1.99.1
fmt                    PASS         4s  cargo fmt --all --check
fmt-fallback           SKIP         0s  no non-member crates
build                  PASS        45s  cargo build --workspace --offline -j 2
test                   PASS      1m06s  cargo test --workspace --offline -j 2
clippy                 PASS        30s  cargo clippy --workspace --all-targets -- -D warnings
test-fallback          SKIP         0s  no non-member crates
clippy-fallback        SKIP         0s  no non-member crates
public-tree            PASS         2s  python3 tools/check_public_tree.py --history
smoke-launcher         PASS         0s  CASCADE_LAUNCHER_SMOKE=1 target/debug/cascade-launcher
smoke-game             PASS         1s  --help/--version exit 0 (target/debug/cascade)
---------------------- ------ --------  ------
passed=8 failed=0 skipped=3
==================================================================
gate.sh: GATE PASS
```

### 1.2 Release mode — verbatim summary (exit 0, gate total 4m25s)

```text
==================================================================
SUMMARY  (mode=--release jobs=2 total=4m25s)
STAGE                  RESULT     TIME  DETAIL
---------------------- ------ --------  ------
preflight              PASS         0s  cargo 1.99.1
fmt                    PASS         4s  cargo fmt --all --check
fmt-fallback           SKIP         0s  no non-member crates
build                  PASS         9s  cargo build --workspace --offline -j 2
test                   PASS        22s  cargo test --workspace --offline -j 2
clippy                 PASS         1s  cargo clippy --workspace --all-targets -- -D warnings
test-fallback          SKIP         0s  no non-member crates
clippy-fallback        SKIP         0s  no non-member crates
public-tree            PASS         1s  python3 tools/check_public_tree.py --history
smoke-launcher         PASS         0s  CASCADE_LAUNCHER_SMOKE=1 target/debug/cascade-launcher
smoke-game             PASS         0s  --help/--version exit 0 (target/debug/cascade)
release-game-help      PASS      3m48s  release build + cascade --help exit 0 (target/release/cascade)
---------------------- ------ --------  ------
passed=9 failed=0 skipped=3
==================================================================
gate.sh: GATE PASS
```

Release stage detail: `cargo build --release -p mc189-game` finished in
3m47s inside the stage; the rebuilt `target/release/cascade --help`
printed Usage and exited 0.

## 2. Test-count reconciliation — 693 exact in both runs, zero lost

Recounted independently from my two gate logs (sum of every cargo
`test result: ok. N passed` line): **693 passed, 0 failed, 6 ignored**
in the default run and **693 passed, 0 failed, 6 ignored** in the
release run. This is exactly T1's expected end-tree total
(685 at T1's stage-2 snapshot + Batch-C `tests/animals.rs` 8 = **693**);
no delta to investigate. Ignored accounting matches T1: 5 non-doc
(launcher 1, anvil 1, gui 1, worldgen 2) + 1 `mc189-render` doc-test = 6.
Example tests (`golden_hash` 13 + `golden_capture` 10) are outside the
693, as in T1/Wave 3.

| Crate | Passed (both my runs) | T1 end-tree expected |
|---|---:|---:|
| `cascade-launcher` | 53 (51 unit + 2 `launcher_logic`, 1 ignored) | 53 |
| `mc189-anvil` | 12 (1 ignored) | 12 |
| `mc189-assets` | 30 (25 unit + 5 `fixture_install`) | 30 |
| `mc189-audio` | 27 | 27 |
| `mc189-core` | 9 | 9 |
| `mc189-game` | 127 | 127 |
| `mc189-gui` | 29 (1 ignored) | 29 |
| `mc189-java-math` | 9 (0 unit + 9 `random_oracle`) | 9 |
| `mc189-nbt` | 4 | 4 |
| `mc189-protocol47` | 38 | 38 |
| `mc189-registry` | 8 | 8 |
| `mc189-render` | 68 (incl. the 4 FIXBIND tests) | 68 |
| `mc189-sim` | **177** (169 unit + 8 `tests/animals.rs`) | 177 |
| `mc189-testutil` | 20 | 20 |
| `mc189-world` | 18 | 18 |
| `mc189-worldgen` | 64 (57 unit + 7 `golden_baselines`, 2 ignored) | 64 |
| **Total** | **693 passed, 0 failed** | **693** |

Vs the Wave-3 baseline 494: +199 net (T1's +191 to 685, plus Batch-C 8),
zero lost — spec §15.2 floor (≥491 + new) exceeded with the full
per-crate reconciliation above.

**T1's two FAIL stages are cured on this tree** (verified in both gate
runs: `fmt PASS`, `clippy PASS`):

- Stage 1 fmt (17 hunks, 4 files) and Stage 4 clippy (the two
  `seed_compare.rs` errors) were fixed by the integrator's uncommitted
  changes now in the would-stage set (§5). Diff-verified:
  `seed_compare.rs` `peak.is_none_or(...)` → `map_or(true, ...)`
  (MSRV-1.74-compatible, clearing `clippy::incompatible_msrv`) and
  `peaks.sort_by(|a,b| b.0.cmp(&a.0))` →
  `peaks.sort_by_key(|p| std::cmp::Reverse(p.0))`
  (clearing `clippy::unnecessary_sort_by`), plus fmt rewraps;
  `survival.rs`/`inventory.rs`/sim `lib.rs` are fmt-only rewraps
  (e.g. the `FOOD_TABLE` entries expanded to multi-line form, values
  unchanged). No other clippy warnings workspace-wide
  (`--all-targets -D warnings` clean in both runs).

## 3. Exit-gate items (spec §15, as briefed)

| # | Item | Assessment |
|---|---|---|
| 1 | `gate.sh` + `gate.sh --release` exit 0 | **PASS** — both exit 0 live (§1); fmt/clippy `-D warnings` clean on render/sim/game within the workspace clippy stage |
| 2 | Restated bound certification (§5 rule via §11) | **BLOCKED-EXCEPTION** — PERF1 + PERF2 both BLOCKED-BY-COMPETITOR (50795 throughout); RD=3-pin oracle reproduced exact by PERF2; radius-6 re-baseline owed (§3.2, §4) |
| 3 | Headless species scenarios (§6/§15.2) | **PASS** — T2 Batch-C 8/8; reproduced 8/8 in both my gate runs (§3.3, §3.5) |
| 4 | Live capture, 4 species wandering (§15.3) | **PASS-WITH-EXCEPTIONS (PARTIAL-PASS)** — FIXDRAW animals visible; T2 wander/swim PASS, tempt PARTIAL, panic/graze live NOT VERIFIED, no hurt path (§3.4) |
| 5 | R2 condition (Batch-C tests) | **PASS (closed)** — `crates/mc189-sim/tests/animals.rs` landed by T2; exists and passes in my runs (§3.5) |
| 6 | R1 binding FAIL item (§15.3 visuals) | **PASS (closed, functional)** — FIXBIND landed + FIXDRAW draws visible end-to-end (§3.6) |

Spec §15.4 mapping: R1–R4 are closed functionally as itemised in
§3.5/§3.6 (formal R1/R4 re-review sign-off files are not in-tree —
integrator paperwork at commit, §4.4); PERF numbers are recorded
(bound certification itself is item 2, blocked); D1 log is in-tree,
D2 is the modified `TODO.md`/`KNOWN_DIFFERENCES.md` in the would-stage
set, and `check_public_tree.py --history` PASSes inside both gate runs
(no standalone Safety file — the gate stage is the evidence);
`check_public_tree` PASS is also §15.4's explicit check.

### 3.1 Gate exit (item 1) — PASS

Both gate modes exit 0 on the settled tree as found (§1): default
148 s wall, release 265 s wall. All 8/9 non-skip stages PASS in each
run, including fmt, workspace clippy `-D warnings`, public-tree, and
the launcher/game smokes. This also discharges spec §15.1's clippy
clause for `mc189-render`/`mc189-sim`/`mc189-game` (workspace
`--all-targets` is a superset of the three scoped runs).

### 3.2 Restated bound certification (item 2) — BLOCKED-EXCEPTION

Both independent perf auditors returned the same verdict, for the
same external reason, in different sessions/poll windows:

- **PERF1** (`wave-04-perf1.md`): BLOCKED-BY-COMPETITOR — NOT-CERTIFIED.
  31 polls over 607 s; Cascade pid **50795 present at every poll**
  (69207 additionally at polls 00–02), load1 range 4.17–13.29, never
  <2, so no competitor-free + load1<2 window ever occurred. All four
  runs (release walk, idle control, animal walk/idle) ran with 50795
  present before/during/after and classify
  `VERDICT: INCONCLUSIVE-contended` (exit 2). Animal delta contended:
  matched-window median FPS walk Δ 0.0 (0.0%), idle Δ +0.3 (+1.0%);
  hitch attribution to animal tick INCONCLUSIVE (no µs/entity probe
  exists in-tree; chunk streaming byte-identical ±animals).
- **PERF2** (`wave-04-perf2.md`): BLOCKED-BY-COMPETITOR — NOT-CERTIFIED
  (independent repeat). 25 polls over 482 s; **50795 present at every
  poll** (load1 fell to 0.68 late, competitor never left); transient
  cargo never present. One RD=3 diagnostic walk + RD=3 idle + one
  default radius-6 idle, all competitor-present, all
  INCONCLUSIVE-contended at the §5 gate. **The RD=3 pin works and the
  radius-3 oracle is reproduced exactly on the current tree** — idle
  settle `loaded=49 vertices_desired=369012`, walk settles all five
  centres exact (`49/142/369012/142 … 109/967/282072/345`),
  pin verified by the `settings loaded from …` line and the
  `loaded=49` settle. Default-settings (rd 12 → radius 6 via
  `min(clamp(rd,2,32),6)`) idle settle reproduced byte-identically to
  PERF1: `at_frame=502 loaded=169 vertices_desired=1137728
  jobs_total=502` — the oracle discrepancy is radius labelling, not
  code drift.
- This verifier additionally observed pid **50795 still alive** at
  verification close (`pgrep -a -x cascade` → `50795
  ./target/release/cascade`, elapsed 57:32), i.e. the blocking
  condition persisted through verification itself. It was never
  activated, screenshotted, or signalled by this verifier either.

Under §5's certifying definition (load1 <2.0 before, <3.0 during, no
competitor cascade/cargo; otherwise INCONCLUSIVE-contended, never
PASS/FAIL) **no run in Wave 4 certifies the bound, and no PASS is
claimed from any competitor run**. That is an external-window block,
not a code failure: the per-radius settle identities are exact on
both radii, and the contended FPS deltas show no >5% animal
regression. The item is therefore BLOCKED-EXCEPTION, recorded
independently for PERF1 and PERF2 (never averaged), with the owed
reruns in §4.1/§4.2.

### 3.3 Headless species scenarios (item 3) — PASS

T2's Batch-C file (§3.5) covers the §6/§15.2 scenarios through the
real `AnimalWorld` + `species_scheduler`, all PASS with measured
margins: wander (seed 42 net 28.95 blocks, seed 1234 net 41.70, 600
ticks grounded), graze (first pitch tick 257 on grass, never on
stone in 3000 ticks), tempt matrix per species (stops 1.75–2.00,
wrong-item controls seed-proof), panic (+10.5 blocks in the 30-tick
window, expiry exact), swim (surface band ±0.12 limit cycle, bed 4
below), baby (halved AABB, `FollowParent` inert proof by speed),
determinism (seeds 42/777 bit-identical after 600 ticks). The
remaining §15.2 list items not in Batch-C — spawn/settle per species,
1-block ledge jump, chicken egg event — are pinned by the sim lib
unit tests (`spawn_settles_on_ground`,
`one_block_ledge_jump_assist`, `egg_timer_fires_lay_egg_event`), all
green inside the 169 in both my gate runs. §15.2 is met.

### 3.4 Live capture (item 4) — PASS-WITH-EXCEPTIONS (PARTIAL-PASS)

Evidence (T2, real X display `:0`, own window only, never Xvfb;
integrator-owned competitor 50795/`0x05600003` never touched):

- **Animals are drawn, textured, and moving** — the FIXDRAW state:
  `play.rs:1543` `renderer.set_entity_atlas(image)`,
  `play.rs:1973` `draw_mesh(&mesh, RenderLayer::Entity)` per animal
  per frame (`build_animal_meshes` is now `&mut self`; no
  build-and-drop, no BLOCKED-ON-I2 log remains). Boot line in every
  T2 run: `spawned 5 showcase animals (ids [1..5], entity_atlas=true)`.
- **Wander live: PASS** — seed-7 cow changes position/orientation/leg
  pose across frames; probe `pig0` tick 595 `[31.4, 73.0, 42.0]` →
  tick 2896 `[80.9, 70.0, 34.6]`.
- **Swim live: PASS** — seeds 42/1234 ocean spawns float at the
  surface (probe y at surface, xz frozen in water — `Swim` gives no
  horizontal drive, recorded side-effect).
- **Species visibility: PARTIAL** — pig full body, chicken full side
  profile, cow multiple frames (body/legs/horns), sheep wool
  body+legs foreground but head consistently out of frame; no single
  frame shows all four cleanly. All four are drawn with
  textures/models; identification of the sheep rests on wool/legs.
- **Tempt live: PARTIAL-PASS** — seed-7 cow/sheep repeatedly converge
  on the player, consistent with tempt re-engagement, but not
  isolated quantitative proof live (probe logs only `pig0`, spawn
  offsets small). Headless tempt is exact (§3.3).
- **NOT VERIFIED live:** distinct baby-pig visual (tick-probed live,
  no claimable screenshot), graze head visual (sheep head out of
  frame in every clear shot), and **panic live — impossible by
  construction**: `play.rs` never calls `AnimalWorld::hurt` in
  Wave 4 (grep: no matches; a centred click produced no Hurt event).
  Headless panic/graze/baby PASS stands (§3.3); no live claim is made.

§15.3 as written (4 species wandering near spawn with correct
textures/models, tempt follow logged, env-off unchanged) is therefore
substantially but not cleanly met: wandering + textures/models +
tempt-consistency are evidenced live on a real display, with the
baby/graze framing gaps and non-isolated live tempt carried as the
exception (§4.3). Env-off behaviour is evidenced by code
(`build_animal_meshes` early-returns when `!spawn_animals`, empty
`AnimalWorld`) and the gate smokes; no distinct env-off live capture
was filed by T2. One live defect observed by both T2 and PERF1 is
recorded for the integrator (§4.4): wanderers walk off the generated
terrain edge and fall forever (T2 seed 7: `pig0` y −7684 at kill;
PERF1 contended runs: same fall after leaving the 64-block cull).
No world-edge/floor guard exists in WanderLand (§5/R-5 scope) — a
ticket, not a §15.3 blocker for the wandering-near-spawn evidence.

### 3.5 R2 condition (item 5) — PASS (closed)

R2's B13 condition was that `crates/mc189-sim/tests/animals.rs` did
not exist (0 integration tests; I4 CONDITIONAL). T2 landed it, and
this verifier confirms independently:

- File exists: `crates/mc189-sim/tests/animals.rs`, 475 lines,
  18,339 B, 8 `#[test]` functions:
  `wander_pig_displaces_over_two_blocks_in_600_ticks`,
  `sheep_grazes_on_grass_never_on_stone`,
  `cow_tempt_follows_wheat_wrong_item_control`,
  `tempt_foods_approach_per_species`,
  `hurt_pig_panics_flees_attacker_and_expires`,
  `swim_pig_floats_in_surface_band_not_bed`,
  `baby_pig_halved_aabb_follow_parent_inert_wave4`,
  `determinism_same_seed_same_positions_after_600_ticks`.
- Passes in **both** my gate runs: `Running tests/animals.rs …
  test result: ok. 8 passed; 0 failed` (finished in 0.06 s),
  inside the sim total 169 + 8 = 177.

The §6 scenario matrix R2 transferred to T2 (pool-distance wander,
per-species tempt, panic distance, swim-afloat, baby wander,
graze-through-`AnimalWorld`, species-scheduler determinism) is now
executable tests, green. Condition closed.

### 3.6 R1 binding FAIL item (item 6) — PASS (closed, functional)

R1's FAIL (§B9) was that the spec §4 renderer binding did not exist:
no `set_entity_atlas`, no entity texture, `draw_mesh` always bound
the block atlas, and `play.rs` built-then-dropped every animal mesh.
R4 confirmed the renderer half landing mid-audit and prescribed the
exact `play.rs` wiring. On the current tree that wiring is present
and verified end-to-end:

- `Renderer::set_entity_atlas` default no-op (`lib.rs:599`), so all
  existing impls compile unchanged (pinned by
  `renderer_set_entity_atlas_default_is_noop`).
- `GlowRenderer.entity_texture` (`glow_renderer.rs:247`): NEAREST
  min/mag, **no mipmap**, invalid image keeps the previous texture
  (`set_entity_atlas` :816), deleted in `destroy()` (:659).
- `texture0_source` (:207–212): EntityAtlas iff
  `(RenderLayer::Entity, has_entity_texture)`, else block atlas;
  shared by both draw paths so every draw rebinds TEXTURE0 and chunk
  draws cannot leak the entity texture (3 `texture0_source_*` tests
  green inside render 68).
- `play.rs`: atlas uploaded once (`:1542–1544`), meshes submitted
  (`:1973`); ANIMALS-VISIBLE is proven live, not just in code —
  T2's real-display captures show textured, moving animals (§3.4),
  where R4's pre-fix live run showed terrain + hand and no animal
  pixels.

**Assessment: closed.** The binding failure that made §15.3
impossible by construction is gone; animals are textured and drawn.
The remaining §15.3 gaps (baby-pig distinct visual, sheep-head/graze
framing, non-isolated live tempt, live panic with no hurt path) are
capture-quality/scope items in §3.4, not binding failures — spec
§15.3 does not require live panic (panic is a §15.2 headless item,
PASS). No formal R1/R4 re-review file closes the paperwork in-tree;
the integrator should record the closure (§4.4) rather than leave
R1/R4 nominally FAIL.

## 4. Exceptions and owed reruns (conditions of the verdict)

The commit may proceed only with these recorded/signed (KD mould);
absent signature, §6's verdict reverts to FAIL — stay open.

1. **Bound certification rerun (BLOCKED-EXCEPTION).** Close
   competitor Cascade **50795** by its owner (auditors/verifier may
   not touch it), then: poll to competitor-free + load1 <2.0; pin
   `render_distance=3` with the full-defaults settings file per
   `wave-04-perf2.md` §1.2 (a minimal `{"render_distance":3}` file
   is not equivalent), verify the pin two ways (the
   `settings loaded from …` stderr line **and** an idle/spawn settle
   at `loaded=49`); run the RD-pinned 90 s release walk
   (`--mode walk --timeout 90 --jobs 1 --stream-budget`) + classifier
   — PASS only on a certifying run (no competitor, load-before <2,
   load-during <3 at every sample) with classifier `VERDICT: PASS`;
   RD=3 idle control 60 s; debug walk 180 s if load stays <3 during;
   restore/remove the pin file (record before/after sha256 or
   absence); and a clean competitor-free 0-vs-5-animal pair
   (ideally with an animal tick/mesh µs probe, which does not exist
   in-tree today). Until such a run exists, gate item "restated
   bound certified under §5" stays BLOCKED-BY-COMPETITOR for both
   PERF1 and PERF2, standing independently.
2. **Runbook G4 radius parameterization (doc update owed).** Adopt
   `wave-04-perf2.md` §6's exact wording in `docs/waves/
   wave-02-fps-runbook.md` §8.2 (replacing the G4 bullet): G4 judged
   per-radius only — r=3 table (historical oracle, only when
   `render_distance=3` is pinned; reproduced exact in Wave 4), r=6
   default idle settle `loaded=169, vertices_desired=1137728`
   (`at_frame=502, jobs_total=502` contended) labelled diagnostic,
   never against the r=3 table; pin-RD3-for-certification rule with
   two-way verification; G6 band is r=3 only. Carry the same text
   into the Wave-5 spec §5 perf section. A settle mismatch against a
   different radius's table is a labelling error, not a FAIL; an
   exact match is oracle correctness only, not bound certification.
3. **Live-capture completion (only if a clean §15.3 is wanted).**
   Frame distinct captures: baby pig identifiable, sheep head with
   graze pitch visible, and an isolated quantitative tempt-follow
   live log (probe beyond `pig0`). Live panic must **not** be
   claimed in Wave 4 (no `hurt` path in `play.rs` by construction);
   it becomes claimable only when an interaction/hurt path lands
   (Wave 5+). Headless panic/graze/baby PASS already stands.
4. **Paperwork + defect tickets.** Record the functional closure of
   R1-B-binding and R4-A4 (FIXBIND + FIXDRAW) and R2-B13 (Batch-C
   landed) at commit — no re-review files exist in-tree. Ticket the
   terrain-edge fall defect (wanderers leave generated terrain and
   fall forever; T2/PERF1 observed): decide a guard or KD it as a
   finite-world limitation before Wave 5 showcase reuse.

## 5. Tree / remote state

- **Workspace membership:** `cargo metadata --offline --no-deps`
  exit 0 → **16 members** (cascade-launcher, mc189-anvil,
  mc189-assets, mc189-audio, mc189-core, mc189-game, mc189-gui,
  mc189-java-math, mc189-nbt, mc189-protocol47, mc189-registry,
  mc189-render, mc189-sim, mc189-testutil, mc189-world,
  mc189-worldgen).
- **Would-stage set (`git add -n -A`, before this file): 19 files** —
  9 modified tracked: `KNOWN_DIFFERENCES.md`, `TODO.md`,
  `crates/mc189-anvil/examples/seed_compare.rs` (integrator
  fmt+clippy fixes, §2), `crates/mc189-game/src/play.rs`
  (FIXBIND/FIXDRAW wiring), `crates/mc189-render/src/glow_renderer.rs`
  + `crates/mc189-render/src/lib.rs` (FIXBIND binding),
  `crates/mc189-sim/src/inventory.rs` + `crates/mc189-sim/src/lib.rs`
  + `crates/mc189-sim/src/survival.rs` (integrator fmt fixes, §2);
  10 untracked: `crates/mc189-sim/tests/animals.rs` (T2 Batch-C) and
  `docs/waves/wave-04-{log,perf1,perf2,r1,r2,r3,r4,t1,t2}.md`.
  No other files. Including this verifier file the set is **20**.
  `git diff --stat` (tracked): 9 files, 904 insertions, 147 deletions.
- **Forbidden scan over the would-stage set:** forbidden **paths**
  = **0** (no `local-assets/`, `assets/minecraft/`, `.local/` paths,
  no `.jar`/`.class`/`.mca`/`.mcr`/`.png`/`.ogg`, no `level.dat*`);
  `check_public_tree.py --history` PASSes in both gate runs.
  Runtime asset *path strings* in code/docs (existing pattern) are
  not committed assets. Word-boundary `\bTEMP\b` over full file
  contents = 3 hits, **all pre-existing at HEAD and unchanged**
  (`KNOWN_DIFFERENCES.md` 1 + `TODO.md` 2, the historical
  "per-crate TEMP `[workspace]` tables" prose): **added-lines
  scan = 0**, untracked-new-files scan = 0, `\bTEMPORARY\b` = 0 —
  the new content is TEMP-clean. The brief's word-boundary
  h-token scan (token deliberately not reproduced in this report,
  per Wave-3 verifier precedent) = **0** over full contents,
  added lines, and untracked files alike. (This verifier file is
  excluded from those counts, as in Wave 3; its own scan-pattern
  literals would otherwise self-match.)
- **Remote:** `git ls-remote origin HEAD refs/heads/main` →
  `d7a8f491a516e1306b44e0e596e04046f8a2feb3` for both, identical to
  local HEAD (exit 0). HEAD has not advanced beyond `d7a8f49`; the
  19 files above (+ this verifier) are uncommitted working-tree
  state awaiting the integrator's commit. No commit was made by
  this verifier.
- **Competitor at verification close:** pid 50795
  (`./target/release/cascade`) still present (§3.2); untouched.

## 6. Recommended gate verdict (exact wording)

> **Wave 4 gate: PASS-WITH-EXCEPTIONS** — `scripts/gate.sh` and
> `scripts/gate.sh --release` both exit 0 live on HEAD `d7a8f49`
> plus the uncommitted tree (Verifier, this report; 693 tests
> passed, 0 failed, 6 ignored in both runs, zero lost vs the 494
> baseline +191 Wave-4 +8 Batch-C); fmt/clippy/public-tree/smokes
> PASS, including the integrator's `seed_compare` MSRV/sort and
> sim fmt fixes that cure T1's stage-1/4 failures. Headless species
> scenarios PASS (T2 Batch-C 8/8, reproduced here); the R2 Batch-C
> condition is closed (`crates/mc189-sim/tests/animals.rs`); the R1
> binding FAIL is closed functionally (FIXBIND landed, FIXDRAW
> visible end-to-end live). Restated-bound certification is
> **BLOCKED-EXCEPTION**: PERF1 and PERF2 both BLOCKED-BY-COMPETITOR
> — Cascade 50795 present at every poll and around every run (and
> still present at verification close) — so no certifying run
> exists; PERF2's RD=3 pin reproduced the radius-3 oracle exactly
> (all five centres) and the radius-6 default settle
> (`169/1137728`) exactly vs PERF1, so the owed work is the §4
> reruns (close 50795 → competitor-free + load1<2 poll → RD-pinned
> release walk + classifier PASS + idle/debug controls + clean
> 0-vs-5 pair) and the runbook §8.2 G4 radius-parameterization doc
> update per `wave-04-perf2.md` §6. §15.3 live evidence is
> PARTIAL-PASS (wander/swim PASS live, tempt PARTIAL, baby/graze
> visuals and live panic NOT VERIFIED — no hurt path in Wave 4).
> This is **not** a clean PASS and claims **no** §5-bound
> certification on Wave-4 evidence; absent integrator signature on
> these exceptions and the §4 reruns, the verdict reverts to
> **FAIL — stay open**.

Go/no-go to integrator: **GO-WITH-EXCEPTIONS as worded above** —
commit may proceed only with the exceptions signed/recorded and
the §4 reruns carried by name (bound re-certification and the G4
radius-parameterization doc update as Wave-5-first tasks); both
gate exits, the 693-test reconciliation, the headless scenarios,
and the binding closure are certified by this verification.

Evidence: `/tmp/opencode/wave04-verifier/gate-default.log` +
`gate-release.log` (with `.exit` wall records), `metadata.json`,
`addn.txt`, `seed_compare.diff`; in-tree `wave-04-t1.md`,
`wave-04-t2.md`, `wave-04-perf1.md`, `wave-04-perf2.md`,
`wave-04-r1.md` §B9, `wave-04-r2.md` §B13, `wave-04-r4.md` §A4.
No code was edited and nothing was committed by the Verifier; the
only in-tree write is this report.
