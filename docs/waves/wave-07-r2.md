# Wave 7 — Reviewer R2 verdict (I3 horse extent + I4 fluids sim)

- **Role/scope:** R2 per `docs/waves/wave-07-spec.md` §12 ("R2 I3+I4"),
  auditing I3 (§6) and I4 (§7) against the frozen types (§3). Read
  spec §R2/§I3/§I4 first. Read-only audit; this file is the only
  write; no commits.
- **Tree audited:** HEAD `40120c8` + the uncommitted Wave-7 batch
  (I3 horse/cow hunks and the new `crates/mc189-sim/src/fluids.rs`
  present). Horse diff measured with `git diff` vs HEAD.
- **Method:** full read of both diffs; builder-application-order read
  in `model.rs`; independent Python bbox recomputation from the
  part tables (corners → `Rz*Ry*Rx` about pivot); line-by-line
  rule audit of `fluids.rs`; targeted greps; gates below.

## Gate results (this audit; `CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`)

| Command | Result |
|---|---|
| `cargo test -p mc189-render w6_arbiter_zero_pose_extents_pinned` | **1 passed** (extent pin, `model_horse_wolf_ocelot.rs:1371`) |
| `cargo test -p mc189-render horse` | **12 passed, 0 failed** |
| `cargo test -p mc189-sim fluids` | **17 passed, 0 failed** (249 lib tests filtered out) |
| `cargo test -p mc189-sim` (full) | **lib 266 passed** (= 249 pre-existing + 17 fluids), integration animals 8 + wave5 18 + wave6 11 = 37; **303 total, 0 failed** |
| `cargo clippy -p mc189-sim --all-targets -- -D warnings` | **clean, exit 0** |

---

## A) I3 — Horse extent, evidence-gated (§6): **PASS** (one minor doc slip, A2b)

### A1. Diff confinement: offsets/pivots/rotation ONLY — PASS

Every changed numeric code line in
`model_horse_wolf_ocelot.rs` is an `offset` (pb arg 2, fn at
`:190-212`), a `pivot` (arg 5), or the tail `rotation` (arg 6).
`size` (arg 3), `tex_offset` (arg 4), id, mirror, layer and texture
appear only as unchanged context lines in all hunks. The complete
list of geometry changes (core `horse_model`, `:360-497`):

| Part | Changed | Unchanged (context in diff) |
|---|---|---|
| Cranium (`PART_HEAD`) | offset z 16→19, pivot z 18→21 (`:362,:365`) | size [10,5,7], tex [0,0] |
| Neck (`PART_HEAD`) | offset z 11→14, pivot z 15→18 (`:376,:379`) | size [8,8,8], tex [0,12] |
| Muzzle (`PART_SNOUT`) | offset z 19→22, pivot z 22→25 (`:389,:392`) | size [8,14,6], tex [24,18] |
| Mane (`PART_MANE`) | offset y 24→27, z 12→15; pivot y 30→33, z 14→17 (`:404,:407`) | size [4,12,4], tex [58,4] |
| Ear L/R | offset z 15→18, pivot z 15.5→18.5 (`:418,:421,:429,:432`), y unchanged | sizes, tex, mirrors |
| Tail (`PART_TAIL`) | rotation Rx 0.35→0.55 (`:493`); pivot [0,16,−13] unchanged | offset/size/tex |
| Body, 4 legs | **no lines changed** | — |

Remaining hunks are comments/module docs (`:110-181`), the W7 doc
section, and the extent-pin values (`:1404-1422`). No wolf/ocelot
pb lines touched; no part added/removed (overlay duplication at
`:499-519` clones `core`, so counts are unchanged by construction).
All moved parts are in the §6 permitted set
(cranium/neck/muzzle/mane/ears/tail); bounds respected exactly:
tail ΔRx +0.2, mane Δy +3 (≤+4), head-group Δz +3 (= bound).

### A2. Kept moves, rejected candidates, evidence in docs — PASS with one minor slip

Module W7 section (`:110-172`) records before/after for every
candidate, in spec order:

- **(a) Tail Rx 0.35→0.55 — kept, PASS.** Claims verified by
  independent recomputation (A3): min-z −14.841278→−15.517011,
  side 1.107→1.125 standalone, front unchanged. Rejected
  candidates recorded with numbers: "Rx −0.2" (i.e. Δ−0.2 →
  Rx 0.15) worsens min-z to −14.09 (recomputed −14.092138 ✓;
  note the doc's "−0.2" is a delta — absolute Rx −0.2 would give
  −14.28, so the printed −14.09 resolves the reading);
  Rz ±0.2 leaves extent unchanged — proved two ways: builder
  order is `Rz*Ry*Rx` (`model.rs:358-360`) and `rot_z`
  preserves z (`model.rs:351-355`), so min/max-z are exactly
  Rz-invariant (python confirms identical values at Rz 1.15/1.55).
  Honest basis stated: no texture face discriminates Rx; dock
  pivot stays embedded in the body rear (z−13 inside body ±14).
- **(b) Mane +3px y — kept as part of package; ears +y rejected —
  PASS with minor doc slip.** Mane +3: height 36→39, front
  .556→.513 ✓. Ears rejection evidence is sound: ear bases sit
  at y29 exactly on the cranium top (y 24..29), and ear tops
  (34) drive no extent under the mane top (36 before, 39 after),
  so +y would only break the seat — recorded at `:142-145`
  and at the ear rows (`:413-415`). Mane-neck joint after +3:
  mane bottom 27 still embeds 2px into the neck top (29),
  consistent with the mane south-face-0% attachment evidence
  claimed at `:146-148`; the cols62-65 rows0-3 texel argument
  is hedged ("consistent with — not proof of"), which is the
  correct epistemic label.
  **Minor slip (non-load-bearing):** `:139-141` says "side
  1.125→1.022 (−7.7% rel)". The endpoints mix two bases:
  1.125 is after-(a); 1.022 = 39.84/39 uses the *before* depth.
  Correct readings: standalone-from-before 1.107→1.022, or
  after-(a) 1.125→1.039 (= 40.517/39). Both are −7.7% rel
  (the ×36/39 scaling), so the recorded conclusion — fails the
  <2% other-aspect rule standalone, kept only in the package —
  is unaffected. Recommend a one-number comment fix by the
  integrator/doc pass (1.125→1.039 in that clause, or
  1.107→1.022); geometry, pin and package arithmetic unaffected.
- **(c) Neck/cranium/muzzle +3px z, mane/ears carried — PASS.**
  Muzzle front 25→28 recomputed (A3 driver). Seat preservation
  claims check out in world coordinates: cranium world z
  16..23 (local 19..26 under Ry(π) about pivot z21), neck
  14..22, mane 15..19 and ears 18..19 stay inside the depth
  span and inside their neighbours' footprints. Cost honestly
  recorded (`:157-160`): neck-body 3px embed becomes a
  face-touch at z14 (body front face), no gap — verified:
  neck world z 14..22 vs body z ±14.

### A3. Extents recomputed independently — PASS

Builder order read: geometry = corners of
`offset..offset+size`, then base rotation
`piv + Rz*Ry*Rx(p − piv)` (`model.rs:728-731`), then
`pose_point` (`:732`). At the pin's default pose every later
stage is identity: head yaw/pitch 0, `head_scale` 1.0 skipped
(`model.rs:437-453`), `body_pitch` 0 skipped (`:469-474`),
leg swing/tail wag 0. My Python bbox applies exactly that
pipeline to all 12 core boxes, before (diff reversed) and after:

| | min | max | W×H×D | front W/H | side D/H |
|---|---|---|---|---|---|
| Before | [−10, 0, −14.841278] | [10, 36, 25] | 20×36×39.8413 | .555556 | 1.106702 |
| After | [−10, 0, −15.517011] | [10, 39, 28] | 20×39×43.5170 | .512821 | 1.115821 |

Matches the W6 pin (before), the updated pin (`:1414-1422`:
max-y 39, min-z −15.517011, max-z 28 — **test passes**, gate
table) and every doc number to 6 dp. Drivers: x = body ±10,
max-y = mane, min-z = tail, max-z = muzzle — as documented.
Tripwire arithmetic: 0.45×1.15 = **0.5175**; after-front
0.512821 < 0.5175 ✓ (+13.96% vs .45, inside ±15%; before
+23.46%). Package rule (§6): front strictly improves toward
.45, side moves +0.82% rel (<2%) and also toward 1.50 ✓.
Side remains honestly **OPEN-KD**, not silently skipped:
`:162-172` + pin comment `:1404-1410` state 1.50 needs depth
58.5 at h39 (recomputed 1.5×39) vs achieved 43.517 through the
HIGH-pinned body ±14 with sizes forbidden, the 1.50 table row
uncorroborated (W6-T2 screenshot ~1.15 ≈ Rust 1.11). That is
exactly the §6 shipped-subset outcome. Feet/body/leg pins
intact: body/leg rows untouched (A1), pin asserts feet y=0
for all species (`:1397`), 12/12 horse tests pass.

### A4. Cow ×1.35 stale line — PASS

`model_cow_chicken.rs:54-57` now reads "`head_scale` exists
(W6) but is carried at 1.0 for all species (no arbiter
support); uniform 0.5 only" — the §6 replacement text in
substance. Verified accurate: `PartPose::default()` emits
`head_scale: 1.0` (`model.rs:284`); both pose helpers emit
1.0 — `quadruped_pose` (`model.rs:1209`, the cow path) and
`chicken_pose` (`:1250`); grep across `mc189-render/src`
shows non-1.0 `head_scale` assignments only in tests
(`model.rs:2443,2462,2495,2556`). "Carried at 1.0 for all
species" is true of every production pose constructor.

**I3 overall: PASS** (§6 accept met: render pin + horse tests
green, feet/body/leg pins intact, overlay counts unchanged).
One minor comment-arithmetic slip in A2b to fix opportunistically;
it does not affect geometry, tests, or any conclusion.

---

## B) I4 — Fluid sim pure (§7): **PASS**

### B1. Frozen API signatures — PASS

`crates/mc189-sim/src/fluids.rs` (+ one `pub mod fluids;` line,
`lib.rs:22`) matches §3 exactly:
`WATER_TICK_PERIOD: u64 = 5` (`:67`), `LAVA_TICK_PERIOD: u64 = 30`
(`:69`), `FALLING_META: u8 = 8` (`:71`),
`FluidWrite { pub pos: (i32,i32,i32), pub state: BlockState }`
(`:86-89`; extra derives are additive),
`tick_fluids(access: &dyn Fn(i32,i32,i32)->BlockState, cells:
&[(i32,i32,i32)], tick: u64) -> Vec<FluidWrite>` (`:190-194`),
`fluid_family` → Some(8)/Some(10) (`:93-99`),
`is_fluid_state` (`:102-104`). Pin test
`api_constants_and_family_mapping` passes.

### B2. Snapshot, order, gating, spread-levels — PASS

- **Sorted dedup:** cells sorted x↑, z↑, y↓ (`:196-200`)
  then `dedup()` (`:201`); non-fluid cells skipped via
  `fluid_family` (`:211-213`). All reads go through `access`
  on the caller's snapshot (no mutation inside the fn) —
  one step per call, no chaining (test
  `one_step_snapshot_no_chain`).
- **Neighbour order +x,−x,+z,−z:** `SIDE_DIRS` (`:82`),
  used by feeder scan, interact scan and sideways writes.
- **Gating:** water acts iff `tick % 5 == 0`, lava iff
  `tick % 30 == 0` (`:214-219`); tick 0 satisfies both and
  the module doc says so (`:20-21`); test
  `period_gating_water_5_lava_30_tick0_boundary` pins 1/4/5
  for water, 5/29/30/0 for lava.
- **Spread-levels:** source (still id) and falling
  (flowing meta ≥8) are 0, else meta&7 (`:128-134`) — §7.

### B3. Blocked-below definition + settle feeders — PASS

`below_blocked = !below_air && !below_same` (`:234`; y=0 has
no below cell and counts blocked, `:221-225,:230-233`).
So: air below → not blocked (down/falling-ize path);
same-family below → not blocked (falling columns rest on
their own fluid, upper cells stay falling); solid or
world-bottom → blocked. Settle: falling + blocked →
`expected_level().unwrap_or(0).min(7)` (`:262-268`), where
feeders are above same-family spread-level (falling above
→ 0) and horizontal same-family spread-level+1 when ≤7
(`:139-168`) — §7 verbatim, including the y<255 guard on
the above-read (`:152`).

### B4. Decay retract + sideways survivors — PASS

Flowing non-falling + blocked-below: meta := min(feeders),
or AIR with `dying = true` when no feeder (`:276-287`);
still/source cells never self-transition (`:289` block
comment + no branch). Retraction over successive periods is
pinned by `decay_on_source_removal_retracts_over_periods`
(levels inflate 1→3 toward equilibrium, then die feeder-less).
Sideways only from surviving (non-dying) blocked-below cells
into AIR neighbours at snapshot spread-level+1 ≤ 7
(`:292-302`); flat-spread test pins Manhattan levels 1..7
with a hard stop at 7. A settled/decayed survivor spreads
at its *snapshot* spread-level — documented (`:47-49`) and
consistent with snapshot semantics.

### B5. Falling-ize, down, interaction, priority merge — PASS (documented simplifications noted)

- **Falling-ize:** flowing, non-falling, AIR below, no
  same-family above → self := meta 8, down-pour still emitted
  same tick (`:269-275`); suppressed-by-above case pinned.
- **Down:** AIR below → below := meta 8 (`:256-258`);
  sideways is structurally excluded there (below not blocked).
- **Interaction:** lava→water obsidian (49,0), water→lava
  stone (1,0) (`:239,:245`), down-target checked before
  sideways targets in SIDE_DIRS order. Two documented
  simplifications beyond the literal §7 text, both disclosed
  in the module doc (`:24-30`) and within §7's "simplified,
  KD" licence: (i) interact is **exclusive for the cell**
  (`continue` at `:250-253` — no down/self/sideways that
  tick), and (ii) only the first (down, else first sideways
  in neighbour order) other-fluid target converts per cell
  per tick. At tick%30 both families act on the same
  snapshot, so a contacting pair converts both cells — doc
  and test (`interaction_lava_into_water_tick30_mutual_snapshot`)
  agree. I record these as accepted-simplification notes for
  the integrator/KD register, not failures: §7 mandates the
  products and the priority merge, not per-cell exhaustiveness.
- **Priority merge:** BTreeMap keyed by pos with
  INTERACT(0) < DOWN(1) < SELF settle/decay/falling-ize(2)
  < SIDE(3) (`:76-79`); `offer` replaces only on strictly
  lower prio number, so ties keep the earliest cell in
  sorted processing order (`:170-186`) — deterministic and
  documented (`:54-58`). Output collected from the map:
  sorted by (x,y,z), deduplicated (`:305-308`). Both
  priority tests pass (DOWN beats SIDE on a contested cell;
  INTERACT beats the target's own DECAY).

### B6. y0 guard / write range — PASS

Cells with y outside 0..=255 are skipped before any read
(`:207-209`); down/interact-down targets exist only when
y>0 (below is `None` at y=0, `:221-225`); sideways/self
writes reuse the validated cell y; above-reads guard y<255.
Hence every write has y∈0..=255. `y0_guard_no_writes_below_world`
pins the source-at-y0 spread, the unsupported-flowing decay
to exactly `BlockState::AIR`, and the range assertion.

### B7. Region-edge adapter contract — PASS

Module doc (`:10-17`) states the contract plainly: caller
supplies every fluid cell; `access` answers for any
neighbour including just outside the scanned region; outside
loaded chunks the adapter's answer decides (air → a write
may be emitted there for the caller to drop/apply grouped
by chunk; solid → flow stops). The pure fn claims no
chunk knowledge. Pinned by `region_edge_is_adapter_decided`
(solid-beyond blocks the x16 write, air-beyond emits it).

### B8. Determinism / HashMap judgement — PASS

Production code imports only `BTreeMap` (`:62`). Grep for
`HashMap|HashSet|rand|rng` in `fluids.rs` hits **only the
test module**: import `:313`, `type World = HashMap<…>`
`:315`. The test harness's `fluid_cells` does iterate
HashMap keys in arbitrary order — but `tick_fluids` sorts
and dedups `cells` before any processing (`:195-201`), all
merging/output goes through the BTreeMap, and `access` is a
pure lookup, so HashMap iteration order cannot reach the
output. Ties in `offer` resolve by the canonical sorted
order, not input order. No RNG anywhere in the module.
`determinism_twin_run_and_shuffled_cells` (two 12-period
runs equal; reversed cell list → identical `Vec`) passes.
**Judgement: deterministic; HashMap is test-scaffolding only
and order-neutralised by the sort.**

### B9. Mesher cross-read + spec test list — PASS

Mesher contract confirms no mesher edit was needed:
`fluid_cell_height` maps meta≥8 → 1.0 and level →
`1−(lvl+1)/9` (`mesher.rs:882-897`), matching sim writes
(falling meta 8 on the flowing id; levels 0..7; sources
never rewritten). Every §7-required scenario is present
among the 17 tests: down→settle→sideways
(`waterfall_down_then_bottom_settles_and_spreads`,
ticks 5/10/15/20 pinned exactly), levels 1..7 stop-at-7,
decay on source removal, falling-ize at edge, period
gating both fluids incl. tick 0, both interactions +
down-interaction, one-step/no-chain, determinism, y=0
guard, priority cases — plus extras (API constants,
settle-default-0, region edge, dedup/skip-nonfluid).

**I4 overall: PASS** (§7 accept met: sim fluids tests green,
clippy `-D warnings` clean on all sim targets). Notes for
the KD/integrator pass: interact exclusivity/one-target
(B5) is a documented simplification; region-edge writes are
the I8 caller's responsibility per B7.

---

## Summary

| Item | Verdict |
|---|---|
| I3 diff confinement — offsets/pivots/rotation only (A1) | **PASS** |
| I3 candidates kept/rejected + doc evidence (A2) | **PASS** (minor slip: `:140` side endpoint mixes bases; conclusion unchanged) |
| I3 extents recomputed, tripwire, OPEN-KD honesty (A3) | **PASS** (python bbox = pin = docs to 6dp; front .512821 < .5175) |
| I3 cow ×1.35 doc replacement (A4) | **PASS** |
| **I3 overall** | **PASS** |
| I4 frozen API (B1), snapshot/order/gating/spread (B2), blocked/settle (B3), decay/sideways (B4) | **PASS** |
| I4 falling-ize/down/interact/priority (B5) | **PASS** (interact exclusivity = documented simplification) |
| I4 y0 guard (B6), region-edge contract (B7), determinism (B8), mesher/tests (B9) | **PASS** |
| **I4 overall** | **PASS** |
| Gates: render pin 1/1 + horse 12/12; sim fluids 17/17, full sim 303/303; clippy sim `-D warnings` clean | PASS |
