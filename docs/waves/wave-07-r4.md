# Wave 7 R4 — I7+I8 play.rs integration audit (spec §10/§11, §12 R4)

- **Scope:** `crates/mc189-game/src/play.rs` Wave-7 hunks (eviction,
  fluid hook + demo, void guard, two-pass draw, atlas gutter), plus
  the I7-owned halves it consumes (`voxel.rs` fluid cache/`unload_chunk`,
  `mc189-world` `loaded_positions`) and the `glow_renderer.rs` draw-split
  call contract read-only. Spec: `docs/waves/wave-07-spec.md` §10 (I7),
  §11 (I8), §12 R4 line ("play confinement, env-off pins, evict order +
  oracle reasoning, zero-draw void, one-reprepare-per-chunk batching,
  demo gating, two-pass order").
- **Tree audited:** uncommitted Wave-7 working tree vs HEAD `40120c8`
  (on W6 `9c753c7`). R4 wrote only this file; no commit, no code edits.

## Evidence limits (read first)

- **No I7/I8 final report exists in tree or logs.** `docs/waves/` has
  only `wave-07-spec.md`, `wave-07-r1.md`, `wave-07-r2.md` (no i7/i8
  report); `/tmp/opencode/i7w7*` does not exist. This audit is therefore
  code-in-tree + unit tests + the surviving live logs below. Older
  `/tmp/opencode/i7w5*`, `i7-*.log`, `r4-*.log` are prior waves and were
  excluded.
- **Surviving W7 live logs used:** `/tmp/opencode/i7live/`
  - `a.log` — flow-demo boot, `cascade-flow: tick=0 writes=4` then
    killed (1 line only).
  - `a2.log` + `a2_t0.png`/`a2_t18.png` — flow demo live: ticks
    0,5,…,95 (water period only), writes 4–38, chunks 1–3;
    `a2_t18.png` viewed: demo water visibly spread over the spawn
    terrain, no missingno. Atlas line present, no canvas size.
  - `b.log` — walk attempt killed after the frame-120 probes
    (fps=1.0, contended); never reached the frame-180 teleport.
    **No evict/settled-final/void lines.**
  - `c.log` — rd=2 walk attempt whose settings file was overwritten
    by the game's own save to rd=5 mid-run (harness artefact, not a
    code finding): settled lines `loaded==prepared`, pending 0 every
    time, **0 `cascade-evict:` lines as of 14:12**. The run
    (`run_c.sh`, own pid 785709) was still in flight at audit end and
    was not touched by R4.
- **Hosts:** competitor pids 50795/202963 (spec §1#1, known) were
  running throughout; R4 never signals foreign pids.
- **Consequence:** live *flow* is corroborated by logs; live
  *eviction* and live *void* are **not observed** in any surviving log
  (no run in evidence drove those paths live). Those items rest on
  code + unit tests here; closing them live is T2/PERF territory
  (§12/§14), flagged per-item below.

## Gates run by R4 (jobs≤2, TMPDIR=/home/ltsber/.cache/mc189-tmp, --offline)

- `cargo test -p mc189-game` → **157 passed, 0 failed** (list count
  also 157). Baseline W6 game = 143 (spec §1). Delta = 13 I7/I8-new
  (below) + 1 I2 `hand::tests::hand_forward_extent_guard` (R1 scope,
  same crate). Zero lost by arithmetic vs the gated baseline.
- `cargo clippy -p mc189-game --all-targets -- -D warnings` → exit 0.
- `rustfmt --edition 2021 --check play.rs voxel.rs` → exit 0.
- Extra: `cargo test -p mc189-world loaded_positions_sorted_by_x_then_z`
  → 1 passed (the I7 world hunk's pin).

New I7/I8 test names (13): `play::eviction_candidates_margin_boundary_and_sort`,
`eviction_candidates_shrink_and_empty`,
`retain_pending_reprepare_prunes_unloaded_entries` (new; 2 older
retain tests updated to the new predicate signature),
`translucent_order_back_to_front_ties_and_centre`,
`voidfall_action_table`, `void_damage_is_absolute_and_draws_no_rng`,
`fluid_step_applies_writes_and_gates_water_period`,
`fluid_step_drops_writes_into_unloaded_chunks`,
`flow_demo_basin_placement`; `voxel::fluid_cells_scans_fluid_ids_only`,
`fluid_cells_rebuild_after_set_block_and_relight_edits`,
`unload_chunk_evicts_and_remarks_fluid_dirty`,
`fluid_cells_negative_chunks_use_floor_coordinates`.

## 1. Eviction — PASS (code+tests); live eviction line NOT OBSERVED

- **Predicate:** `EVICT_MARGIN=2` (play.rs:1987); `eviction_candidates`
  (2001-2015) keeps chunks with **Chebyshev** `max(|dx|,|dz|) >
  radius+2` — strictly greater, so distance exactly `radius+2`
  survives (hysteresis). i64-widened before abs (no i32 overflow),
  output `sort_unstable`+dedup = `(x,z)` ascending. Matches spec §10
  "(Chebyshev > radius+2, (x,z) asc)" and §3 signature exactly.
- **Order in `rebuild_stream_queues` (2819-2896),** centre/radius-change
  path only (early-return 2823 when both unchanged): (1) radius stored
  + desired computed (2822-2827); (2) evict loop over candidates —
  `world.unload_chunk` then `renderer.remove_chunk` (2848-2851;
  renderer side deletes GPU layers/handles, glow_renderer.rs:1010-1015)
  — then retain-out from `prepared`, `pending_reprepare`,
  `pending_gen`, `pending_prepare` (2852-2855) and one
  `cascade-evict:` log (2856-2864); (3) queue rebuild: gen retain+add,
  `retain_pending_reprepare(..., is_loaded)` (2878-2880),
  `stream_center` set (2881), prepare retain(desired)+loaded-unmeshed
  scan (2885-2893), nearest sorts. This is spec §10's order, with
  `pending_gen`/`pending_prepare` pruned a second time by the
  desired-retains. **F3/subset invariant restored twice:** direct
  retain-out (2853) plus the `is_loaded` predicate inside
  `retain_pending_reprepare` (2179), so `pending_reprepare ⊆ loaded`
  holds after every rebuild; doc rewritten accordingly (2142-2173,
  monotonic-growth wording removed).
- **Store side:** `VoxelWorld::unload_chunk` (voxel.rs:67-73) via
  `ChunkStore::remove_chunk`, `false` no-op if absent, marks fluid
  dirty only on actual removal. `loaded_positions` (world lib.rs:294-298)
  sorted, +test (passed, above).
- **Edit loss documented** at the fn (1995-2000: "eviction drops the
  chunk… edits, fluid writes and light repairs discarded… Waves
  52–61… documented KD#18 trade"), echoed at the call site (2836-2837)
  and in `unload_chunk` docs (voxel.rs:61-66). Frozen D-e honoured.
- **Animals/director in evicted chunks — NOT removed, by design.**
  The evict block deliberately has no animal step (2838-2843 comment:
  spec §10 has none). Walk bounds recompute on the *next*
  `tick_animals` from the post-eviction loaded-desired set
  (3220-3222 via `loaded_desired_chunk_list`, pump runs after the tick
  loop in the same frame, so ≤1 tick of stale bounds). Grounded
  animals over unloaded chunks read AIR, fall, and are caught by the
  void sweep (§3 below) → `Died` → existing id prune. Residual
  (spec-silent, minor): flying/aquatic kinds that never fall below
  −32 can persist in unloaded space indefinitely (no loaded check in
  the render path). Director needs no prune: `SpawnDirector` holds
  only its RNG (animal_spawn.rs:518-520) and recomputes eligible
  chunks from the freshly-passed list every tick (535-542).
  `animal_ids` prune already runs atop every `tick_animals` (3216).
- **Oracle reasoning holds:** `desired_vertices` still sums the
  desired square only (2962ff); settled-edge logic untouched
  (3936-3987). Eviction only drops non-desired (beyond-margin)
  reprepare entries; desired gen/prepare work is still queued before
  settle can fire. Live `c.log` settled lines show
  `loaded==prepared`, pending 0 at every teleport settle — but see
  Evidence limits: no `cascade-evict:` line was captured live, so the
  eviction *trigger* itself is unit-proven only (boundary/shrink/
  teleport-centre/negative-centre cases in the two tests, plus the
  predicate-prune test).
- **Tests:** the 3 play tests above + voxel unload test + world
  `loaded_positions` test. All pure-fn asserts as spec §10 Accept
  requires (boundary, shrink, predicate). PASS.

## 2. Fluid hook — PASS, with one MINOR residual + one spec-text note

- **Adapter/access (2043-2088):** `fluid_step` snapshots
  `world.fluid_cells().to_vec()`, calls `tick_fluids` with
  `&|x,y,z| world.block(BlockPos)` (2058-2062) *before* applying
  anything — true snapshot semantics (writes computed from the
  pre-tick world, then applied). `VoxelWorld::block` → store returns
  AIR for unloaded chunks and out-of-range y (world lib.rs:302-310),
  exactly the fluids caller contract ("air ⇒ a write may be emitted
  there and the caller drops/applies it", fluids.rs:10-17).
  Adapter drops writes into unloaded chunks (2067 `is_loaded` guard),
  pinned by `fluid_step_drops_writes_into_unloaded_chunks`.
- **Discovery (voxel.rs:20-109):** `fluid_cache`/`fluid_dirty`,
  init dirty=true (covers direct `store.insert_chunk` hand-builds);
  dirty marked on `load_chunk`, on successful `unload_chunk`, and on
  every successful `set_block`/`set_block_and_relight` — no prod path
  sets blocks bypassing `VoxelWorld` (grep: all prod inserts/edits go
  through those). Rebuild scans `loaded_positions` × ids 8..=11,
  y/z/x order, floor coordinates for negative chunks (all 4 voxel
  tests pass). Clean call = slice return. Cost bound: one full scan
  only when dirty (≤ loaded set, itself capped by eviction at
  Chebyshev radius+2 ⇒ ≤17²=289 chunks × 65 536 cells worst case at
  r=6, ≈19M cell reads; in practice dirty bursts are per
  load/edit/active-fluid-period, and fluid writes re-dirty once per
  active tick). Spec §15 flags the PERF diagnostic; not an R4 defect.
- **Write application order:** writes grouped by chunk in a
  `BTreeMap` (2063), applied via `set_block` (2076, spec §11 exact —
  *not* `set_block_and_relight`, which remains test-only
  `#[allow(dead_code)]`), **all writes land first**, then
  `step_fluids` calls one `reprepare_block(first_pos)` per affected
  chunk (3184-3193). `reprepare_block` (2984-3009) recomputes sky
  light for the chunk + border neighbours *before* `prepare_chunk_now`
  re-meshes. Order per tick: **writes → relight → mesh**, same tick. ✓
  One reprepare per affected chunk is enforced by construction
  (one `affected` entry per BTreeMap chunk, 2073-2085).
  *MINOR residual (spec-prescribed):* the anchor is the chunk's first
  applied write, and border-neighbour remeshing keys off that single
  pos's border flags (2988-2997). A batched write on a chunk border
  that is not the first pos can leave the neighbouring chunk's border
  faces stale until some other reprepare trigger. Code conforms to
  §11's literal batching; integrator/T2 may accept or follow up
  (per-side anchors). Visual-only staleness, no data loss.
- **Period gating:** `fluid_tick` starts 0, incremented once per
  `step_fluids` call *before* `fluid_step` (3181-3183) — including
  empty-cell ticks (early return is inside `fluid_step`, 2055-2057) —
  and passed as `tick_fluids`' `tick`. Water %5 / lava %30 gating
  lives in sim (fluids.rs:214-219). Live `a2.log` corroborates:
  flow lines only at ticks 0,5,…,95. (Efficiency note for PERF, not
  a defect: `tick_fluids` re-sorts cells every tick even off-period.)
- **Demo (§11):** env-exact-1 gates (`env_is_one`, 2583-2585);
  placement in `new()` after the centre sync-load (2519) via
  post-construction `reprepare_block` (2779-2784), log
  `cascade-flow-demo: basin placed` (live in a/a2 logs).
  `place_flow_demo` (2096-2109): stone floor y=gy−1, x 11..=14,
  z 6..=10; pillar (14, gy..=gy+2, 8); source at (14, gy+3, 8) —
  geometry exact vs spec, all inside chunk (0,0), single reprepare
  anchored on a floor cell. **Spec-text note:** §11 writes source
  "(8,0)", code places still-water (9,0) (2098, pinned by test).
  (8,0) flowing level-0 would *decay to AIR* under §7/sim rules
  (`is_source` = still id, fluids.rs:110-116; unsupported flowing
  decays), defeating the demo; (9,0) is the permanent source §7
  describes ("Sources never decay"). Code is semantically correct;
  the spec parenthetical is the inconsistency. MINOR/doc only.
  No lava demo source exists (spec asks for none). Live logs show
  the demo pouring and spreading (writes growing to 38/tick,
  chunks 1–3) — T2 judges the shot.
- **Pause freeze:** `step_fluids` runs inside the
  `while !screens_active && accumulator >= TICK_SECS` loop after
  `tick_animals` (3792-3796), so it freezes under screens (and
  `fluid_tick` does not advance while frozen); pose mode does not
  gate it (pose only zeroes input), per §11. ✓
- **Env-off parity:** with no envs, `fluid_step` still runs each tick
  over whatever fluids terrain generation contains (water bodies) —
  that is the §11 hook as specified ("env-off identical except pass
  split + eviction" refers to demo/log gating: demo off, flow log
  off, writes still simulated). No env-off behavioural surprise found.

## 3. Void guard — PASS (unit-pinned); live void NOT OBSERVED

- **Decision:** `VOID_FALL_Y=-32.0` (2124); `voidfall_action`
  (2132-2140): `y < -32` → Respawn (all modes); `-32 <= y < 0` →
  Damage unless `damage_immune`; else None; NaN → None. Boundary
  strict (`-32.0` damages), matching the animal sweep line.
- **Application** (`apply_void_guard`, 3150-3172), called immediately
  after `step_player` inside the gated 20 Hz loop (3717, 3725-3727):
  Damage = `apply_damage(4.0, OutOfWorld, DamageContext::default(),
  &mut eat_rng)`; absolute source skips the EPF roll
  (survival.rs:196-197, 348) — **zero RNG draws**, pinned by
  `void_damage_is_absolute_and_draws_no_rng` (`raw_seed` unchanged,
  health exactly −4, lethal floors at 0). Lethal void damage →
  respawn the same tick (3161-3162 path via `respawn_at_spawn`).
  Respawn (3130-3136): pos `[8.5, surface_y(8.5,8.5), 8.5]`, vel 0,
  `HealthState::new(20.0)`, `cascade-void:` log; `surface_y` falls
  back to 72 when (0,0) is unloaded/evicted (907-916), and the same
  frame's pump then re-centres streaming on (0,0). Creative/Spectator:
  Damage never, Respawn at −32 still — exactly spec §10, documented
  at 3145-3149.
- **Animal sweep:** end of `tick_animals` after the pose-anchor reset
  (3326-3340): `y < -32` → `hurt(9999)` + `cascade-void: animal …`
  log; death lands next tick and the existing `Died`-prune +
  `prune_animal_ids` clean the id (comment 3329-3332 accurate).
- **Tests:** `voidfall_action_table` (full table incl. immune band,
  −32.0 boundary, NaN, frozen constant) + zero-draw pin above.
  No surviving live log contains a `cascade-void` line (no evidence
  run drove the player/animal below y=0) — T2 must close live.

## 4. Two-pass draw — PASS

- **Order helper:** `translucent_order` (2024-2041): XZ-only dist²
  from camera to chunk centre `(cx*16+8, cz*16+8)`, descending;
  ties `(x,z)` ascending; `partial_cmp` None (NaN camera) degrades
  to Equal→tie-break, no panic. Spec §11 + §3 signature exact.
  Pinned by `translucent_order_back_to_front_ties_and_centre`
  (empty, inside-centre-last, exact ties, single).
- **Call site** (4006-4018): opaque pass over `prepared` in vec order
  via `draw_chunk_opaque`, then translucent pass over
  `translucent_order(&prepared, cam.pos)` via
  `draw_chunk_translucent`. Repo grep (game crate): these are the
  only chunk-draw call sites — no `draw_chunk(` remains in play.
- **Allocation:** one `to_vec` + sort per frame over ≤289 entries,
  dist² recomputed per comparison — bounded and trivial; the frozen
  §3 signature returns `Vec`, so this is spec-shaped. Acceptable.
- **No double-draw:** glow contract read-verified —
  `OPAQUE_CHUNK_LAYERS=[Solid,CutoutMipped,Cutout]`,
  `TRANSLUCENT_CHUNK_LAYERS=[Translucent]` (glow_renderer.rs:186-194);
  `Entity`/`Gui` alias the Solid slot (199-205) but appear in
  *neither* list, and `draw_chunk` (all four, 523-525) is unchanged
  for other callers. Solid is drawn exactly once (opaque pass).
- **Entities/hand after chunks, order preserved:** animals
  (`build_animal_meshes`, 4025) then hand `draw_mesh(.., Cutout)`
  (4069), then `present()` (4070). ✓

## 5. Gutter call — PASS at call site; canvas size NOT logged (NOTE)

- `load_atlas` builder: `AtlasBuilder::new(16, 4)
  .with_too_large_policy(FirstFrame).with_gutter(BLOCK_GUTTER)`
  (play.rs:1885-1887), `BLOCK_GUTTER` imported (23). Procedural
  fallback (`procedural_atlas`, 256²) stays gutterless per spec;
  entity atlas via `build_entity_atlas(dir, 128)` (1508) takes no
  gutter (D-d). ✓
- **Canvas size:** play logs only `cascade play: atlas built from
  {dir}` (1890) — **no dimensions are logged**, in code or in any
  surviving live log, so "expected 1024" cannot be confirmed from
  play evidence. The 512→1024 growth is an `atlas.rs` pow2/pitch
  property pinned on the R1 side
  (`gutter_canvas_grows_512_to_1024_and_gutter0_is_bit_identical`,
  synthetic tile set); production canvas is
  `next_pow2(ceil_sqrt(cells)*24)` and its actual value was not
  asserted or observed here. Spec §10 requires only the call, so
  this is an observability NOTE (a one-line size in the existing
  log would close it), not a conformance failure.

## Confinement check

Play.rs diff vs HEAD is confined to the spec items: imports (23, 51),
gutter (1881-1887), new helpers/consts (1982-2181), fields + env reads
(2407-2409, 2461-2471, 2583-2585, construction 2762-2764), demo
placement (2772-2784), eviction + retain predicate (2828-2880), void
fns (3125-3172), `step_fluids` (3174-3195), animal sweep (3326-3340),
tick call sites (3725-3727, 3793-3796), two-pass draw (4006-4018),
tests. Every deletion is a spec-directed replacement (old builder
line, old retain signature/doc, old `draw_chunk` call, health-doc
line, 3 updated retain test calls). `voxel.rs`/`mc189-world` hunks
are additive only. No `Cargo.toml` changes in tree.

## Overall verdict: PASS-WITH-EXCEPTIONS

Code conformance to spec §10/§11 is **PASS** on all five items —
eviction predicate/order/invariant, fluid adapter + cache + write
ordering + demo gating + pause freeze, void table + zero-draw,
two-pass order with no double-draw, gutter call site — with game
tests 157/157, clippy `-D warnings` clean, fmt clean.

Exceptions/residuals carried (none blocking R4; owners noted):

1. **Live eviction + live void unobserved** in surviving logs
   (evidence limits above) — T2/PERF must produce the
   `cascade-evict:` settled-bounded lines and a void line live;
   the in-flight `run_c.sh` had produced none as of 14:12.
2. **MINOR (fluid batching):** one-reprepare-per-chunk anchored on
   the first write can miss border-neighbour remesh for non-first
   border writes (spec-literal batching; §2).
3. **MINOR/doc:** spec §11 "(8,0)" vs code still-water (9,0) —
   code is the semantically correct source; fix the spec text (§2).
4. **NOTE (observability):** atlas canvas size is not logged;
   1024 unverified from play evidence (R1 pins the math) (§5).
5. **NOTE (spec-silent):** flying/aquatic animals in evicted chunks
   are never despawned by eviction; grounded ones die via the void
   sweep (§1).

R4 does not certify the wave gate: live items (1) and the §14 gate
remain with T2/PERF/Verifier.
