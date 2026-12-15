# Wave 4 (Animals I) — Log

- **Wave:** 4 of 100. Scope per `docs/PLAN_100_WAVES.md:57-66` as quoted in
  the spec header: Waves 4–6 = all 1.8.9 animals in Rust including AI and
  runtime-loaded original models/textures; **Wave 4 = entity framework +
  model renderer (entity texture boxes) + pig/sheep/cow/chicken wander AI**.
  Waves 5/6 items are sketches only in this wave (`wave-04-spec.md` §§12–13).
- **Spec:** `docs/waves/wave-04-spec.md` (S1, §§0–16). I7 (`play.rs`) is
  Batch C and hard-gated on the in-flight Wave-3 FIXC2 hand work landing
  first (spec §0); Batches A–B never touch `play.rs`. No agent commits;
  no parallel cargo; `CARGO_BUILD_JOBS<=2`; offline (spec §0).
- **INTEGRATOR GATE SIGNATURE (2026-12-15): Wave 4 gate = PASS-WITH-EXCEPTIONS.**
  Both `gate.sh` and `gate.sh --release` exit 0 live (Verifier, wave-04-verifier.md);
  693 tests zero-lost. Headless species scenarios PASS (Batch-C 8/8); R1 binding
  closed functionally (FIXBIND+FIXDRAW, animals visible live). Bound certification
  BLOCKED-EXCEPTION (competitor 50795 throughout PERF1/PERF2; RD=3 oracle exact,
  radius-6 settle 169/1137728 exact) — owed: close competitor windows → RD-pinned
  certifying walks + runbook §8.2 G4 radius-parameterization (Wave-5-first).
  §15.3 live PARTIAL-PASS (wander/swim PASS; tempt PARTIAL; baby/graze visuals +
  live panic NOT VERIFIED, no hurt path in Wave 4). Not a clean PASS; no §5
  certification claimed. Absent this signature the verdict would be FAIL — stay open.
- **Review base cited by R1:** `d7a8f49 feat(wave3-fix+wave4): …`, diffed
  against parent `b6d67c2` (`wave-04-r1.md:3-8`). D1 performed no git audit
  in this pass; commit state of the Wave-4 tree at log time is therefore
  **not claimed** here.
- **Log date:** 2026-12-15 · **Author:** Docs Agent D1 (Wave 4)
- **Status at log time: IN PROGRESS — exit gate NOT met/written as passed.**
  R1 overall **FAIL** (renderer binding not implemented, §3.7); **FIXBIND**
  (the R1 fix agent) is **running** per the integrator brief; **R4 is
  PENDING** (no `wave-04-r4.md` in-tree); T1, T2, PERF1, PERF2, D2, Safety
  and Verifier are **PENDING** (no verdict files in-tree). The Batch-C
  integration file `crates/mc189-sim/tests/animals.rs` is owed (§3.8), and
  the I7 live capture of animals actually drawn (and wandering) is owed by
  T2 — currently impossible by construction until FIXBIND lands (§3.7/§5).
  Nothing in this log certifies integration; that is the Verifier's and
  then the integrator's independent rebuild (plan gate #5, spec §11).
  The banner stays **IN PROGRESS until the Verifier** runs the full gate
  on the settled tree (spec §15.1).

## How to read evidence in this log

| Tag | Meaning |
|---|---|
| `IN-TREE VERIFIED` | D1 read the named file in this pass (spec, `wave-04-r1/r2/r3.md`, `wave-04-animals.md`, `docs/PROGRESS.md`, `wave-03-log.md`, and the `docs/waves/` directory listing). No cargo, code audit beyond the reviewers' cited reads, or live game run was performed by D1 (brief: docs only, no cargo). |
| `AGENT-REPORTED` | Reported by the named reviewer in its in-tree verdict file (R1–R3), relayed via `docs/PROGRESS.md`, or supplied in the integrator brief for this log (FIXBIND running; game test count 127 at a Wave-3-fix-round point; X wedged at times / Xvfb acceptable if labelled). Not independently re-run by D1. |
| `UNVERIFIED` | No authoritative in-tree re-run yet. Workspace test totals are UNVERIFIED by D1 unless a reviewer file carries the scoped run (§4). |
| `PENDING` | Agent still running / verdict not yet in-tree at log time (FIXBIND, R4, T1, T2, PERF1, PERF2, D2, Safety, Verifier). |
| `GAP Gn` | Evidence expected on disk was not found / not present in the sources read at log time. Numbering continues from Wave 3 (**G15–G23**, `wave-03-log.md` Appendix): Wave-4 gaps start at **G24** (§5/Appendix). Wave-2 gap **G22** (closeout addendum) is **carried, still owed** — not re-adjudicated here (§5). |

## 1. Goal and exit gate

**Goal (spec header, §5–§10):** land the animal framework once — `AnimalWorld`
sim bridge over the frozen `collision::move_entity`, species goal schedulers,
a pixel-box model system with a second entity atlas, and pig/sheep/cow/
chicken models + behaviour — wired into `play.rs` behind env flags, with
drops/particles/audio/breeding explicitly deferred (§5 item 7, §10, §12–13).

**Exit gate (spec §15, all required; integrator signs — no
self-certification):**

1. `scripts/gate.sh` exit 0 on the settled tree (Verifier stage table
   in-tree); clippy `-D warnings` clean on `mc189-render`/`mc189-sim`/
   `mc189-game`. **Not met:** no Verifier file in-tree; clippy is
   reviewer-verified only for render+sim (§4), not game.
2. Test count **≥491 + new Wave-4 tests, zero lost** (spec §15.2, §11 T1),
   and the §6 headless species scenarios green on T2 re-run (≥2 seeds):
   spawn/settle, wander, tempt, panic, swim, ledge, baby scale, egg event,
   graze, determinism. **Not met as written:** 491 is the spec's floor from
   the Wave-2 reconciliation; the Wave-3 fix round raised per-crate counts
   after that floor was written (game 127, render 64+, sim 169+ at various
   points — §4), so T1 must reconcile zero-lost against the **pre-Wave-4
   settled-tree count**, not merely against 491. T1 verification is
   **PENDING**. The §6 scenarios are only partially covered headlessly —
   the Batch-C integration file that was to carry them does not exist
   (R2 §B13, §3.8/§5).
3. **Live evidence (spec §9 I7 accept, §15.3):** a
   `CASCADE_SPAWN_ANIMALS=1` run showing pig/sheep/cow/chicken (+baby pig)
   wandering near spawn with correct textures/models (screenshot filed by
   T2 in `docs/waves/wave-04-t2.md`); `CASCADE_TEMPT_ITEM=296` follow
   logged; env-off run unchanged from pre-Wave-4 behaviour. **Not met:**
   animals cannot be drawn at all until the §4 renderer binding lands
   (R1 §B9 FAIL; `play.rs` builds each mesh and drops it, §3.7/§3.9), so
   no wandering screenshot exists in-tree. Only the mesh-build path and
   headless/sim behaviour are evidenced so far.
4. R1–R4 PASS (or fix + re-review); PERF numbers recorded; D1/D2/Safety
   artifacts in-tree; `check_public_tree.py --history` PASS.
   **Not met:** R1 FAIL open (FIXBIND running, re-review owed), R4/PERF/
   Safety/Verifier/D2 pending; this log is D1 only.

Frozen invariants for the whole wave (spec §2): **F1** no Mojang assets
committed, textures runtime-only; **F2** `Vertex` 32B, existing `Renderer`
signatures, `Mesh`, block-atlas layout/behaviour, `can_despawn` RNG
contract, `MOB_TABLE` sizes, `move_entity` signature unchanged —
additive-only (default trait methods, new `AiContext` fields, new files);
**F3** no f64-order change in existing worldgen/noise/player paths;
**F4** MSRV 1.74 (`is_none_or` forbidden), no new deps, no threads;
**F5** one `JavaRandom` per `AnimalWorld`, seeded in constructor —
same seed+world ⇒ same walk; **F6** entity sampling `NEAREST`, no mip
chain; **F7** goal `speed` params are goal-native blocks/tick
displacement (walk ≈0.20–0.24, tempt ≈0.25, panic ≈0.33–0.38 are
RECALL-LOW candidates; tests assert direction/displacement, not exact
speed; existing goal structs/tests unchanged).

### 1.1 Banner truth-check: FIXBIND running, binding absent at review time

The load-bearing banner fact is R1's B-binding verdict (`wave-04-r1.md`
§B9): spec §4 requires `Renderer::set_entity_atlas` (default no-op),
a `GlowRenderer` entity texture on TEXTURE0 (NEAREST, no mipmap), per-draw
TEXTURE0 rebind by layer, keep-previous on invalid image, and deletion in
`destroy()`. R1 found **none of it implemented** at review base `d7a8f49`:
the `Renderer` trait has no `set_entity_atlas`, `glow_renderer.rs` has no
diff vs parent and only `atlas_texture`/`lightmap_texture`, `draw_mesh`
unconditionally binds the block atlas on TEXTURE0, and `play.rs` logs
`BLOCKED-ON-I2 … animal meshes built but not drawn` and drops each built
mesh. Per the integrator brief, **FIXBIND (fix agent) is running** to land
exactly that binding; D1 has no FIXBIND report in-tree to read. Banner
therefore reads: **model core + sim PASS at reviewer level; drawing path
IN PROGRESS via FIXBIND; R1 re-review of B-binding owed before any live
capture claim.** This log does not claim animals are visible in-game.

## 2. Agent roster

Scope/files-owned are from spec §§3–11. "Evidence pointer" = the in-tree
artefact or §3/§4 result. Reviewer verdicts link their owned files.

| Agent | Scope | Files owned | Status at log time | Evidence pointer |
|---|---|---|---|---|
| **S1** Specifier | Wave-4 spec: inventory §1, frozen invariants §2, I1–I8 briefs §§3–10, reviewers/testers/perf/docs §11, W5/W6 sketches §§12–13, sequencing §14, exit gate §15, risks §16 | `docs/waves/wave-04-spec.md` (only deliverable) | **Done** | Spec file on disk (586 lines, read in full by D1). |
| **I1** Entity atlas | Second atlas at pitch 64, 5-sprite allowlist, `Skip`+record oversize policy, soft-skip on missing files/dir, block path bit-identical | `crates/mc189-render/src/atlas.rs` ONLY | **Done; R1 PASS (§3.1)** | `wave-04-r1.md` §A1–A6 (signature, allowlist, soft-skip, oversize, block-path segment diff). |
| **I2** Model system + renderer binding | `model.rs` builder (`PartBox`/`PartPose`/`build_part_mesh`, §4 frozen types) + `set_entity_atlas`/TEXTURE0 binding in `glow_renderer.rs`/`lib.rs` | NEW `model.rs`, `glow_renderer.rs`, `lib.rs` (trait default method + `pub mod model;` only) | **Split: core PASS, binding FAIL** — builder/species tables PASS (R1 §B1–B8, R3); renderer binding **not implemented** at R1 review (R1 §B9) → **FIXBIND running** (§3.7) | [`wave-04-r1.md`](wave-04-r1.md) §B; [`wave-04-r3.md`](wave-04-r3.md) §C1–C3. |
| **I3** Sim entity framework | NEW `animals.rs` (`AnimalWorld`/`SpeciesParams`/`AnimalState`/`AnimalEvent`), bridge §5 (probes, temp-`PlayerBody` mirror, gravity/drag/jump, timers, despawn), additive `AiContext` fields | NEW `animals.rs`, additive `entities.rs` fields, `lib.rs` (`pub mod animals;`) | **Done; R2 PASS (§3.3)** | `wave-04-r2.md` §A1–A13 (entities.rs diff +10 lines insertions only; `can_despawn` byte-unchanged). |
| **I4** AI goals | `species_scheduler` factory + `WanderLand`/`IdleLook`/`Graze` (§6); Batch-C integration file `tests/animals.rs` | NEW `animal_goals.rs` + `lib.rs` line; Batch C: NEW `tests/animals.rs` | **Code done; CONDITIONAL** — goals PASS-WITH-NOTES (R2 §B1–B12), but `tests/animals.rs` **does not exist** (R2 §B13) → owed to T2 (§3.8) | `wave-04-r2.md` §B13 table (no `tests/` dir in `mc189-sim`; 0 integration tests run). |
| **I5** Pig + sheep | Render tables/pose (`model_pig_sheep.rs`), sim consts + `shear()` hook (`animal_pig_sheep.rs`); derivation gate §7 | NEW render + sim files (+ one `pub mod` line each) | **Done; R3 PASS (§3.5)** | `wave-04-r3.md` §A1–A5 (tables value-equal to `model.rs`; wool growth; shear once + regrow re-arm; graze chain). |
| **I6** Cow + chicken | Render tables/pose incl. wing flap + peck (`model_cow_chicken.rs`), sim consts + `debug_set_egg_timer` (`animal_cow_chicken.rs`); derivation gate §8 | NEW render + sim files (+ mod lines) | **Done; R3 PASS (§3.5)** | `wave-04-r3.md` §B1–B6 (flap falling-only; peck deterministic; egg hook, cow never; tail 0/260 transparent). |
| **I7** `play.rs` integration | Env flags (`CASCADE_SPAWN_ANIMALS`/`CASCADE_TEMPT_ITEM`/`CASCADE_ANIMALS_LOG`), showcase spawn, accumulator tick, entity-atlas load, per-frame mesh draws, 120-frame probe — Batch C, FIXC2 gate | `crates/mc189-game/src/play.rs` ONLY | **Partial / blocked** — spawn + scheduler install + atlas call + mesh build present in tree per R1/R2 reads, but every mesh is built-and-dropped (`BLOCKED-ON-I2`) until FIXBIND lands; live capture owed to T2 (§3.9) | `wave-04-r1.md` §B9 (`play.rs:1544-1562`, `:1976-1984`, atlas call `:817`); `wave-04-r2.md` §A13/§B8 (scheduler installed, cow tempt test). R4 pending. |
| **I8** Sounds + reference doc | `sound_name(kind,ev)` pure mapper (no audio, Wave 72 consumes) + species reference/runbook transcribing I5/I6 tables | NEW `animal_sounds.rs` (+lib line), `docs/waves/wave-04-animals.md` ONLY | **Initial deliverables in-tree; reconciliation PENDING R4** — `wave-04-animals.md` was compiled **before** I1–I7 landed in tree (its own header: candidate tables, resolved dims PENDING, M-2) and `animal_sounds.rs` is counted (4 tests) by R2 but its per-row names are not transcribed in the docs D1 read (§3.6) | `wave-04-animals.md` (408 lines; header + Mismatch Register M-1…M-7); R2 test-count line (`animal_sounds.rs` 4). R4 to re-diff vs I5/I6 code. |
| **FIXBIND** Fix agent (R1 FAIL round) | Implement §4 binding exactly as itemised by R1 §B9: default no-op `set_entity_atlas`; entity texture NEAREST/no-mipmap, keep-previous; per-draw TEXTURE0 rebind by layer (chunk path always block); `destroy()` deletes it; wire the two commented `play.rs` call sites | As scoped by integrator (the §4 binding surfaces + `play.rs` call sites) | **RUNNING** per integrator brief; **no report in-tree** read by D1. R1 re-review of B-binding owed on landing (§5) | Brief-supplied status; required-fix list `wave-04-r1.md` §B9 end + "Required actions for PASS". |
| **R1** Reviewer (I1+I2) | Block path diff-empty; soft-skip/pitch-64; marker UV table; TEXTURE0 leak argument; trait default | Read-only (+ scoped cargo); verdict → `wave-04-r1.md` | **Done: I1 PASS, I2 FAIL (binding only)** | [`wave-04-r1.md`](wave-04-r1.md) (383 lines). Render 64 passed (§4). |
| **R2** Reviewer (I3+I4) | Additive-only `entities.rs`; §5 numbers verbatim; `can_despawn` untouched; deg↔rad; priorities; probe rejection | Verdict → `wave-04-r2.md` | **Done: I3 PASS, I4 CONDITIONAL PASS** (Batch-C file missing) | [`wave-04-r2.md`](wave-04-r2.md) (621 lines). Sim 169 passed (§4). |
| **R3** Reviewer (I5+I6) | Derivation-gate tables; unfold fits or written resolution; independent alpha re-decode ≥1 part/species; wool present/absent; flap falling-only | Verdict → `wave-04-r3.md` | **Done: I5 PASS, I6 PASS** | [`wave-04-r3.md`](wave-04-r3.md) (290 lines). Independent PIL decode 2026-12-15 (§3.5). |
| **R4** Reviewer (I7+I8) | `play.rs` diff confined, FIXC2 gate, env-off unchanged, tick in existing accumulator; I8 tables vs I5/I6 code agree; sound names confidence-marked | Verdict → `wave-04-r4.md` | **PENDING** — no `wave-04-r4.md` in-tree (directory listing verified by D1) | §5 (incl. animals.md M-2 re-diff, GAP G25). |
| **T1** Tester (full matrix) | `gate.sh` + count reconciliation (≥491 baseline, zero lost, enumerate new Wave-4 tests) | → `wave-04-t1.md` | **PENDING** | §4 marks workspace recount **PENDING T1** (GAP G26). |
| **T2** Tester (live/adversarial) | 2-seed re-runs; wrong tempt item; 1-deep pool swim; chunk-edge animal; missing-assets boot; **live capture** (4 species + baby pig wandering, graze, tempt-follow) | → `wave-04-t2.md` | **PENDING** | Screenshots owed (§1 item 3); X reported wedged at times by brief, Xvfb acceptable **if labelled** (§5). |
| **PERF1 / PERF2** Perf auditors | Settled-scene FPS 0 vs 5 animals (release); mesh-build µs/entity; gate-duration delta; >5% regression explained or reverted | → `wave-04-perf1.md` / `wave-04-perf2.md` | **PENDING** (both) | No perf files in-tree. |
| **D1** Docs (= this log) | `docs/waves/wave-04-log.md` | This file only | **Running (this file)** | — |
| **D2** Docs | TODO/KD final: entity mipmaps off; baby hitbox approx; model dims pending W6 compare; no drops/particles; egg event-only; item-id consts pending registry; fullbright entities (spec §11) | `TODO.md` + `KNOWN_DIFFERENCES.md` (spec §11 scope) | **PENDING** | Owed list §5. Also carries Wave-2 addendum scope? No — see G22 carry (§5). |
| **Safety** auditor | `check_public_tree.py --history`; no assets in diff; F2 API audit | → `wave-04-safety.md` | **PENDING** | No safety file in-tree. |
| **Verifier** | `gate.sh` (default + `--release`) stage table verbatim → go/no-go; independent of integrator rebuild | → `wave-04-verifier.md` | **PENDING** | Banner stays IN PROGRESS until this lands (§1). |
| Integrator (main agent, not counted as a wave agent) | Sequencing/FIXC2 gate; FIXBIND spawn; independent rebuild/retest (plan gate #5); PROGRESS row + tally; commit decision; signs exceptions | — | **In progress** | `docs/PROGRESS.md` (17 lines read by D1) still carries the Wave-2 row as its latest wave-log entry; no Wave-4 gate row yet. |
| User-requested reviewers (Wave 4) | — | — | **None named in the sources D1 read** (spec §11 roster, R1–R3 headers, `wave-04-animals.md`, `PROGRESS.md` name no Wave-4 user-requested reviewer/investigator). Wave-3's GLITCHHUNT/GLITCHINV were Wave-3-scoped (`wave-03-log.md` §2) and are not carried as Wave-4 roster rows on this evidence. If the integrator spawned any, their verdicts/ledger entries are owed in-tree (GAP G27) — D1 invents no names. | Directory listing: no wave-04 glitch/user-reviewer file. |

**Plan-tally note:** `docs/PROGRESS.md:4` at D1's read still states the
pre-Wave-4 cumulative tally text (90/2100 with post-restart relaunches
narrated); it contains no Wave-4 launched-agent breakdown D1 could
reconcile (template 21 roles in spec §11 + S1 + FIXBIND + D1 itself + any
user-requested reviewers). Final tally is the integrator's at gate time
(GAP G27).

## 3. Results

### 3.1 Entity atlas (I1) — verified existing, R1 PASS

A **second, separate entity atlas** at tile pitch 64 (§6 Decision 1):
`build_entity_atlas(dir, tile_size)` with the frozen §3 signature reuses
the block atlas's root-finding, PNG decoder and packer; allowlist is
exactly the 5 Wave-4 sprites (`entity/chicken`, `entity/cow/cow`,
`entity/pig/pig`, `entity/sheep/sheep`, `entity/sheep/sheep_fur`, all
64×32; `pig_saddle` excluded to Wave 5). Oversize ⇒ `Skip`+recorded in
`skipped`, never `Error`/`FirstFrame`; missing dir/files ⇒ missingno-only
or partial atlas with `uv_rect` fallback — soft-skip, never a boot failure
(R1 §A1–A4; present-but-corrupt PNGs and >2048px PNGs still error in the
shared decoder, documented minor observations M3/M4). The block path is
**bit-identical**: R1 segment-diffed `find_textures_root`, the decode loop
and the pack tail against parent `b6d67c2` — pure extraction plus additive
code, `collect_category` refactor preserving name/path order; all
pre-existing block tests pass (R1 §A5). Module docs state the
NEAREST/no-mip deviation explicitly (R1 §A6); enforcement awaits the
binding (§3.7). Real-tree test soft-skips when the entity dir is absent
and asserts all 5 names at 64×32 when present (it took the present branch
in R1's run).

### 3.2 Model system (I2 core) — PASS; pixel derivation summary

`model.rs` lands the frozen §4 API verbatim (R1 §B1): `PartBox`
(9 fields, model-pixel ground-up space, origin feet-centre, +z front at
yaw 0), `PartPose` (`head_yaw/head_pitch/leg_swing[4]/wing_roll/
graze_pitch/scale`), and
`build_part_mesh(parts, pose, rects, atlas_w, atlas_h, tex_w, tex_h,
origin, yaw_deg, hurt)`. Box→mesh is 24 verts / 36 indices per box
(6 quads × 2 tris — spec §4's "12 idx" read as the only geometrically
correct interpretation, pinned by tests; R1 M5). Face-UV unfold table
matches spec term-for-term — top `(u+dz,v,dx,dz)`, bottom
`(u+dz+dx,v,dx,dz)`, west `(u,v+dz,dz,dy)`, north `(u+dz,v+dz,dx,dy)`,
east `(u+dz+dx,v+dz,dz,dy)`, south `(u+2dz+dx,v+dz,dx,dy)`; unfold
`w=2dx+2dz, h=dz+dy` — verified by a marker-texture test through the
half-texel inset + glow vertical flip, and independently recomputed by
R1/R3 with PIL over the runtime PNGs (R1 §B2/B6, R3 evidence table).
Rotation is `Rz·Ry·Rx` about each part pivot, then pose (head group,
leg swing about X, wing roll about Z), scale, then entity yaw
`wx=lx·cosY−lz·sinY; wz=lx·sinY+lz·cosY` (R1 §B3 hand-checked corners
match exactly). Shading baked to `Vertex.color`: +Y 255, −Y 128,
±Z 204, ±X 153; `hurt` ⇒ RGB×(1.0, 0.3, 0.3); `light=[15,15]`
fullbright (R1 §B8). `mirror=true` swaps east/west rects + flips u in
those faces only. Pose helpers: `quadruped_pose` diagonal gait
`sin(walk_phase)·0.65 rad` (FL/BR vs FR/BL), `chicken_pose` wing
`sin(tick·0.6)·0.9` **only while falling** plus a deterministic 150-tick
peck cycle (0.5 rad dip, R3 §B2/B3) (R1 §B4).

**Pixel-derivation summary (the §7/§8 gate, R1 §B6 + R3 independent
decode):** every part's unfold must fit 64×32 or the overflow/axis-swap
resolution is written down — no RECALL dressed as CONFIRMED. Resolved
examples: pig body `(10,16,8)@(28,8)` (spec candidate `(10,10,16)`
unfold 52×26 overflows — correctly rejected; resolved unfold 36×24
fills cols 28–63/rows 8–31, all faces 100% opaque); cow head
`(8,8,6)@(0,0)` (candidate 8³ faces only 75%); cow body
`(12,18,10)@(18,4)`; chicken beak at `(14,0)` (**not** `(14,4)` — that
rect is the wattle), wings at `(24,13)` (candidate `(0,22)` faces
0–16%). R3's sweep: pig has **0 opaque pixels outside claimed unfolds**
(of 1274); ≥1 part per species spot-checked at 100% face occupancy.
**LOW-confidence parts remaining** (labelled LOW in-code, deferred to
the Wave-6 screenshot arbiter — spec §8 gate, §7 Wave-6 item): **cow
udder** (slab placement tentative; R3 found 1 face-union-outside pink
pixel at (63,0)), **chicken legs** (5 pale-yellow pixels at
(36,3..=7) fit no box unfold — documented LOW/unmodelled), **sheep
2×6 strip** (12 face-union-outside pixels cols 50–51 rows 8–13,
explicitly unresolved/omitted; sheep ears likewise omitted for lack of
alpha support), pig snout LOW, cow horn tilt LOW. Duplication note:
species tables exist twice (`model.rs` canonical + the §7/§8-owned
files), pinned value-equal by `tables_match_model_rs` tests in both
(R1 §B5/M2, R3 §C2) — drift requires breaking a test; single-home
consolidation is a Wave-6 cleanup candidate.

### 3.3 Sim framework (I3) — R2 PASS

`animals.rs` implements §5 verbatim (R2 §A1): `AnimalKind {Pig, Sheep,
Cow, Chicken}` (spawn ids 90–93), `SpeciesParams` in spec field order
(sizes = `MOB_TABLE`/`mob_size`: pig 0.9×0.9, sheep/cow 0.9×1.3, chicken
0.4×0.7; health pig 10 / sheep 8 / cow 10 / chicken 4; foods pig
[391,392], sheep/cow [296], chicken [295,361,362]; `fall_clamp` chicken
0.12, others 0; `baby_scale` 0.5), `AnimalState` with every spec field
plus wrapper-only additive fields, `AnimalEvent {Hurt, Died, Ambient,
LayEgg, Shear}` exactly as spec'd, and `AnimalWorld::{new, spawn, hurt,
tick, render_states, len, get}` with frozen signatures.

**Bridge (R2 §A3–A12):** per tick — probes from pre-move pos/yaw
(`in_water` = any overlapped liquid; `standing_on_grass` = block below
feet id 2; `ahead_blocked` = solid-or-liquid 1.0 ahead of feet centre at
feet level, the §5 step-1 reading over its own "2-ahead" wording,
§6 Decision), ctx copies (tempt `target` iff held item ∈ foods;
`parent_pos=None`; `hurt_recently`/`attacker_pos` gated on the 30-tick
panic window), scheduler run, then vertical physics via a temp
`PlayerBody` mirror (deg→rad in, rad→deg out, exactly once each per
tick; `collision::move_entity` frozen, never forked): dry gravity
pre-move `vy=(vy−0.08)·0.98` with FIXA2 player constants **imported,
not redeclared**; chicken clamp `vy ≥ −0.12` pre-move and post-drag;
in-water `vy=vy·0.8−0.02`; `on_ground ⇒ vy=0`; 0.005 snap. Jump assist
arms one tick ahead (`collided_horizontally && on_ground &&` a MOVE
goal ran, plus a documented `!in_water` guard) and consumes next tick
as `vy=0.42` replacing gravity. `walk_phase += horiz_dist·5.2`.
Timers: hurt flash 10, panic 30; chicken egg
`6000+rng.next_int_bound(6000)` at spawn and reset. Death ⇒ `Died`
once, removed end of tick, no drops/particles (KD). **RNG contract
provably intact (R2 §A9/A10):** `can_despawn` byte-unchanged; exactly
one call per living animal per tick in spawn order; dead animals
consume no draw; single `JavaRandom` stream order is total
(spawn egg draws → per-animal goal draws → egg reset → despawn draw);
same-seed 200-tick determinism pinned bit-identical. Baby AABB scales
**both** width and height ×0.5 into the bridge (`eye=eff_h·0.85`);
stored `Entity.width/height/eye_height` remain adult values — callers
must use `effective_*` (R2 §A12 trap note). Events: `Hurt` queued to
next tick (lethal ⇒ `[Hurt, Died]`), `Shear` exactly once via the
§3.5 hook, `Ambient` defined but **never emitted** in Wave 4 (dead
variant, noted). `spawn()` starts with an empty scheduler by design —
installing `species_scheduler` is the caller's step (`play.rs` does;
R2 §A13).

### 3.4 Sim goals (I4) — priorities, RNG contract, rest-window; CONDITIONAL on Batch C

Factory `species_scheduler` reuses existing goals unchanged and expands
one `Tempt` per food (the existing struct holds a single food item).
Resulting priority tables (index 0 first; every index pinned by tests,
R2 §B1):

| Species | 0 | 1 | Tempt(s) | FollowParent | WanderLand | IdleLook | WatchClosest | Graze | Len |
|---|---|---|---|---|---|---|---|---|---|
| Cow | Swim | Panic | 296 @2 | 3 | 4 | 5 | 6 | — | 7 |
| Sheep | Swim | Panic | 296 @2 | 3 | 4 | 5 | 6 | 7 | 8 |
| Pig | Swim | Panic | 391 @2, 392 @3 | 4 | 5 | 6 | 7 | — | 8 |
| Chicken | Swim | Panic | 295 @2, 361 @3, 362 @4 | 5 | 6 | 7 | 8 | — | 9 |

Speeds: `Panic` at `params.panic_speed`; `Tempt` `stop_dist=2.0` with
speed overridden to `walk_speed·1.25` (an I4-derived candidate from
§2/F7's tempt ≈0.25, flagged for integrator confirmation, R2 §B2);
`WanderLand` at `walk_speed`. `Tempt` is **double-gated** (R2 §B8,
brief hypothesis refuted): the bridge sets `target` only for a species
food *and* `Tempt::can_use` re-checks `held_item == food_item`;
engages while `dist > 2.0`, rests in `(2.0−step, 2.0]` (spec "stops
≥1.5" satisfied). `Swim` reused at index 0 (`vel_y=0.12` stub;
bridge drag does the rest — pool-edge oscillation is spec risk R-6,
owned by T2, no end-to-end swim-afloat test yet, R2 §B9).
`FollowParent` correctly inert (`parent_pos=None` Wave 4) and
Wave-5-ready (R2 §B11).

**WanderLand rest-window adaptation (R2 §B4 — necessary, §6 Decision):**
the frozen `AiScheduler` ticks exactly one goal per tick, so a literal
§6.5 `can_use` (grounded+dry ≈ always true) would starve every LOOK
goal below it. WanderLand therefore alternates a 40–120-tick walking
bout with a 30–70-tick rest window (zero horizontal velocity), letting
`IdleLook`/`WatchClosest`/`Graze` run with the body still; dual-clock
expiry (absolute tick for scheduler callers, internal countdown for
direct-tick callers). `ahead_blocked` handling is turn-away-and-wait,
not candidate pre-validation — impossible through the frozen ctx (one
boolean for current yaw, no `BlockWorld`) — and stuck-detection
emulates `collided_horizontally` via commanded-move/XZ-unchanged ≤2
ticks (R2 §B5). `IdleLook`: 40–100-tick bouts writing
`head_yaw_add ∈ ±0.9`, `head_pitch ∈ ±0.35`, then an idle pause (R2
§B6). `Graze` (sheep only): pitch 0.85 on grass, 600-tick completion
cooldown, dual-clock gating — all pinned (R2 §B7); but its completion
latch is **unreachable in production** (factory boxes goals; no
downcast/accessor exists) and block mutation is impossible in-goal —
deferred/KD decision owed (§5). `WatchClosest` ordering is spec-exact,
but the bridge copies only other animals into `nearby_entities`, so it
can never look at the player in `AnimalWorld` (R2 §A3/B12 minor).
**Batch-C condition:** §3.8.

### 3.5 Species models I5/I6 — R3 PASS (wool, flap, egg, shear)

Shared tables (`model.rs` canonical, §7/§8 files value-pinned):
pig 7 parts, sheep 6 sheared / 8 unsheared, cow 9, chicken 8 — textures
exactly the §3.1 allowlist; sheep wool parts are the only `layer=1`
parts and the only `sheep_fur` parts (R1 §B5).

- **I5 pig/sheep (R3 §A):** **Wool growth semantics PASS** — `layer=1`
  grows geometry −1px offset / +2px size per axis (+1/side) while UVs
  are computed from the *stored* size (`face_rects` on stored dims):
  wool body stored = core dims on `sheep_fur`; wool head stored
  (6,6,6) ≠ core (6,6,8) (fur head measured 6,6,6) ⇒ grown geometry
  8×8×8. Vertex-pinned: core body px `[−4,12,−8]..[4,18,8]` vs wool
  `[−5,11,−9]..[5,19,9]`. `sheep_model(sheared=true)` omits both wool
  parts. **Shear hook PASS:** sheep-only, idempotent, exactly one
  `Shear` event via tick (`pending_shear` flag or `sheared` edge,
  neither can double-fire); regrowth (`sheared=false`) re-arms a later
  shear. **Graze chain PASS** end-to-end: goal constant 0.85 →
  `ctx.head_pitch` → state copy-back → render state → pose →
  head-pivot `rot_x` (vertex test: front-top corner drops >0.05 blocks;
  passing both pitch paths at once double-applies — documented hazard,
  the state convenience passes 0.0). **Pig ears absence PASS:** R3
  sweep found 0 opaque pixels outside pig unfolds (bbox and face-union)
  of 1274 — no ear rect exists; none emitted.
- **I6 cow/chicken (R3 §B):** **Wing flap PASS** — `wing_roll =
  sin(tick·0.6)·0.9` iff `falling` (`!on_ground && vel_y<0`), exactly 0
  grounded; mirrored pivots; grounded mesh equals rest mesh outside
  the peck window (wing vertices equal rest whenever grounded). **Peck
  PASS:** pure function of tick (150-tick cycle, 12-tick 0.5-rad dip —
  spec's "~every 60–180 ticks via tick hash" realised as a fixed cycle
  inside that range; dip length was unspecified). **Egg PASS:**
  `debug_set_egg_timer` → `LayEgg{id,pos}` next tick at 0 + reset to
  `[6000,12000)` from the world stream; cow never lays (timer never
  counts down). **Chicken tail absence PASS (§6 Decision):** cols
  38–63 rows 13–22 are 0/260 opaque (all rows 0/832) — no tail rect can
  exist; the only uncovered chicken pixels are the 5px col-36 line
  (LOW, unmodelled, §3.2).

Documented deviations accepted by R3 (§C1): pose helpers take primitive
fields instead of `&AnimalRenderState` (render must not depend on sim;
`play.rs` adapts at the call site — §4 froze only
`PartBox`/`PartPose`/`build_part_mesh`); baby head-ratio ×1.35 **not**
applied (uniform 0.5 scale only; builder has no head-group scale).
Clippy `too_many_arguments` allows (4 scoped, inline-justified: the
frozen `build_part_mesh` signature + three 9-field `pb` table helpers)
are justified, `-D warnings` clean (R3 §C3).

### 3.6 Sounds mapping (I8) — stub in tree, names unverified by D1

Spec §10 contract: `pub fn sound_name(kind, ev) -> Option<&'static str>`
in NEW `animal_sounds.rs`, mapping events to 1.8.9-era sound-event
names with **per-row RECALL confidence in the file table**, every
kind×event either mapped or explicitly `None` with reason; **no audio
playback** (Wave 72 consumes this; Wave-4 `animal_sounds` routing in
`play.rs` is log-line only, spec §9/`wave-04-animals.md` §7). Evidence
D1 could read: the spec contract, R2's count of **4 tests** in
`animal_sounds.rs`, and `wave-04-animals.md` §7 ("pure name-mapping
stub with per-row confidence; playback is Wave 72"). The actual
per-row names/confidences are **not transcribed** in the docs D1 read,
so this log lists no sound-name strings beyond the spec's own examples
(`entity.chicken.*` / `ambient.*` era names, RECALL) — R4 owns checking
the table against the code (GAP G25). `Ambient` events themselves are
never emitted by any Wave-4 path (R2 §A11), so ambient-row coverage is
currently dead surface awaiting a later wave.

### 3.7 R1 binding FAIL + FIXBIND in progress

R1 overall **FAIL** on one load-bearing missing piece (`wave-04-r1.md`
§B9, summarised §1.1): I1 PASS, I2 model core PASS in full (B1–B8:
frozen API, UV table, rotation math, pose helpers, species tables,
pixel spot-checks, wool growth, hurt/shading all verified, several by
independent recomputation), **I2 binding FAIL — not implemented**.
Required fix (R1 §B9 end): default no-op `set_entity_atlas` on the
`Renderer` trait; `GlowRenderer.entity_texture` with validate-
keep-previous NEAREST/no-mipmap upload mirroring `set_atlas`; in
`draw_mesh` bind entity-vs-block on TEXTURE0 by layer on **every** draw
(chunk path `draw_gpu_layer` always block — this is what makes the
rebind leak-proof, since every draw already rebinds both units);
`destroy()` deletes the entity texture; then wire the two already-
commented `play.rs` call sites. **FIXBIND is running** to land this
(brief-supplied; §2). Until it lands **and R1 re-reviews B-binding**,
no entity texture can be drawn, the exit-gate live capture (§1 item 3)
is impossible by construction, and T2/PERF live items cannot start
their drawing-dependent parts. Non-blocking R1 observations M1–M5
(pose-helper signature form — shared with R3 §C1; duplicated tables;
decoder-cap/corrupt-PNG boundary; non-directory path error; 24/36
index reading) are recorded in `wave-04-r1.md` and carried in §5.

### 3.8 R2 condition (Batch-C tests owed → T2)

R2: **I3 PASS; I4 CONDITIONAL PASS** (`wave-04-r2.md` §B13). The code
verifies at unit/scheduler level, but the §6 Batch-C deliverable
`crates/mc189-sim/tests/animals.rs` **does not exist** — `mc189-sim`
has no `tests/` directory at all and the suite runs 0 integration
tests. §6's Accept ("green incl. new file") and the §15.2 scenarios
therefore cannot be claimed literally. R2's scenario matrix (condensed;
full table in `wave-04-r2.md` §B13):

| §6 scenario | Status in tree at R2 review |
|---|---|
| Spawn-settle per species | ✅ unit (`animals.rs`, empty scheduler) |
| Wander >2 blocks/600 ticks, never ends in pool | ❌ goal-ctx probe only; `play.rs` wander test is >1 block/200 ticks on flat stone |
| Tempt per species + wrong-item control | ⚠️ pig bridge gating + per-species indices + cow end-to-end in `play.rs`; no per-species approach/stop matrix |
| Panic flees ≥3 blocks/100 ticks | ❌ goal-direct + scheduler expiry only; no bridge distance run |
| Swim afloat in surface band after 200 ticks | ❌ stub pin + no-Swim sink only; R-6 oscillation unproven either way |
| Ledge crossing | ✅ bridge (custom `WalkEast` goal, not the species scheduler) |
| Baby pig settles/wanders at halved AABB | ⚠️ settles + AABB dims ✅; wander at halved AABB ❌ |
| Chicken egg via `debug_set_egg_timer` | ✅ (both hook copies) |
| Sheep graze pitch on grass / never stone via render state | ❌ goal-direct only; no `AnimalWorld` run |
| Determinism ×2 seeds | ⚠️ same-seed bridge (old `Wander`) + goal-sequence divergence; no species-scheduler bridge determinism |

Per the integrator brief this deliverable is **owed to T2**: either the
Batch-C file lands, or its scenarios are formally transferred to T2
evidence with runs filed (§5). R2's other conditions for the integrator:
confirm KD the candidate numbers (rest 30–70, tempt speed factor 1.25,
turnaround semantics); decide Graze-latch production accessibility.

### 3.9 I7 `play.rs` integration — present but blocked (R4 pending)

What reviewers verified in-tree: entity atlas built beside `load_atlas`
at pitch 64 (`play.rs:817` per R1); `AnimalRenderState`→pose adaptation
at the call site (`play.rs:838-891`, R1 §B4); showcase spawn installs
`species_scheduler` and marks animals persistent (R2 §A13); meshes are
built against entity-atlas indices — then **dropped** with a
`BLOCKED-ON-I2` log because submitting them would sample the block
atlas (R1 §B9). End-to-end cow tempt is unit-covered in `play.rs`
(R2 §B8). What remains unverified/owed: the FIXC2 sequencing gate
(R4's check; R1's audit base is the `wave3-fix+wave4` commit `d7a8f49`,
but D1 did not audit the gate from files), env-off bit-identity, tick
inside the existing accumulator with no second timer, the 120-frame
`cascade-animals:` probe as T2 evidence, and — after FIXBIND — actual
draws + the §15.3 live captures. Env-var semantics as specified/spec'd
in `wave-04-animals.md` §4 (`CASCADE_SPAWN_ANIMALS=1`,
`CASCADE_TEMPT_ITEM=<id>` parse-fail⇒None, `CASCADE_ANIMALS_LOG=1`;
that doc's "pending in tree" stamps predate the later tree state its
own M-register anticipated — R4 to reconcile, §5/G25).

## 4. Test counts (T1 verification PENDING — not claimed run by D1)

D1 ran **no cargo** (brief). Counts below are reviewer-reported scoped
runs from the in-tree verdict files, plus one brief-supplied count.
**No workspace total is claimed**: the scoped numbers come from
different crates/runs at different points (notably across the Wave-3
fix round), and summing them into a workspace figure would require
per-crate baselines D1 did not read. T1's full recount on the settled
tree is **PENDING** (spec §15.2 zero-lost reconciliation).

| Crate / scope | Latest sourced count | Evidence status |
|---|---:|---|
| `mc189-render` (full crate) | **64 passed, 0 failed** | R1 run (`--offline`): 64 = 13 atlas + 16 model + 6 `model_pig_sheep` + 8 `model_cow_chicken` + 10 mesher + 7 lib + 4 glow_renderer; R3 independently re-ran full render+sim suites: 64 render passed. Filtered `atlas` run: 14 passed (13 `atlas::tests` incl. 4 entity-atlas tests + `atlas_validate`). Clippy `-D warnings`: **clean** (R1, R3). |
| `mc189-sim` (full crate) | **169 passed, 0 failed** | R2 run (`--offline`): "running 169 tests … 169 passed" (**0 integration tests** — no `tests/` dir, §3.8); R3 full-suite run agrees (169 sim). Scoped: `animal_pig_sheep` 3 passed, `animal_cow_chicken` 5 passed (R3); R2 counted in-file tests incl. `animal_sounds.rs` 4. Clippy `-D warnings`: **clean** (R2, R3). |
| `mc189-game` | **127 at a Wave-3-fix-round point** (brief-supplied) | **Not sourced in R1–R3**: no game-crate total appears in the verdict files D1 read (R2 cites individual `play.rs` tests — cow tempt, wander — without a crate total). 127 is therefore recorded as an integrator-brief point count, **UNVERIFIED by D1**, and may already be superseded by Wave-4 `play.rs` tests (showcase spawn/tick/tempt, `surface_y`/env-parse helpers per spec §9). Game clippy evidence: none in R1–R3 — owed to T1. |
| Workspace (16 crates) | **PENDING T1 recount** | Spec floor is **≥491 + new Wave-4 tests, zero lost** (§15.2; 491 = Wave-2 reconciled baseline per `wave-03-log.md` §4). Because the Wave-3 fix round raised counts beyond that floor (game 127 / render 64+ / sim 169+ at various points), T1 must reconcile against the pre-Wave-4 settled count it establishes, enumerate the new Wave-4 tests, and report the delta — D1 does not pre-compute it. |

Reviewer cargo discipline (all runs): `CARGO_BUILD_JOBS=2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline` (R1/R2/R3 headers).

## 5. Remaining / known items at log time

| # | Item | Owner | Evidence / status |
|---|---|---|---|
| 1 | **FIXBIND landing + R1 re-review.** Land the §4 binding exactly as itemised in R1 §B9 (trait default, entity texture NEAREST/no-mip keep-previous, per-draw TEXTURE0 rebind by layer, `destroy()`, wire `play.rs` call sites), then R1 re-reviews B-binding + call sites. Until then: no animal draws, no live capture, exit item 3 impossible. | **FIXBIND** → **R1** re-review | R1 FAIL §3.7; FIXBIND running (brief). GAP G24. |
| 2 | **I7 live capture owed.** Release run `CASCADE_SPAWN_ANIMALS=1 CASCADE_ANIMALS_LOG=1 CASCADE_TEMPT_ITEM=296` with screenshots showing pig/sheep/cow/chicken (+baby pig) **wandering**, sheep graze, tempt-follow; env-off control unchanged; per-shot species/pose/yaw/env recorded (`wave-04-animals.md` §5 checklist). Brief-supplied environment note: the X display has been wedged at times — **Xvfb captures are acceptable if labelled as such** (never transcribed as bare-desktop/hardware evidence). Missing-asset boot (boots, no draws) is a valid adversarial T2 outcome to record. | **T2** (after FIXBIND) | §3.9 (built-but-dropped today). GAP G24/G26. |
| 3 | **Batch-C `tests/animals.rs` owed → T2.** Land the §6 integration file (sparse fixture: floor top y=64, 1-block ledge, water pool id 9, grass id 2) or formally transfer its scenarios to T2 evidence — in particular pool-wander (>2 blocks/600 ticks, never ends in pool), swim-afloat after 200 ticks (R-6), panic ≥3 blocks/100 ticks, graze-through-`AnimalWorld`, per-species tempt matrix + wrong-item control, baby wander, species-scheduler determinism ×2 seeds (§3.8 table). | **T2** / integrator (I4 Batch-C scope) | R2 CONDITIONAL §B13. GAP G26. |
| 4 | **R4 owed.** `play.rs` diff confined + FIXC2 gate + env-off path + accumulator tick; `wave-04-animals.md` re-diffed against I5/I6 in-code tables (its M-2: candidate tables + "pending in tree" stamps predate landing — resolved dims in §3.2/§3.5 supersede its §2 candidates; any remaining disagreement is an R4 finding, doc fix not silent edit); sound-name table confidence-marked and complete (§3.6). | **R4** | No `wave-04-r4.md` in-tree. GAP G25. |
| 5 | **T1 full recount owed.** Workspace build/test/clippy (incl. `mc189-game`, unverified in R1–R3) / `gate.sh`; reconcile ≥491-baseline zero-lost against the **pre-Wave-4 settled count** (Wave-3 fix round raised game/render/sim counts, §4); enumerate new Wave-4 tests per crate. | **T1** | §4. GAP G26. |
| 6 | **PERF1/PERF2 owed.** Settled-scene FPS 0 vs 5 animals (release), entity mesh-build µs/entity, gate-duration delta; >5% regression explained or reverted (spec §11). Mesh rebuild/frame/entity is ≤~250 verts by design. | **PERF1 + PERF2** | No perf files in-tree. |
| 7 | **D2 owed.** TODO/KD final per spec §11 list: entity mipmaps off (F6 deviation); baby hitbox approx (both-dims ×0.5, stored-Entity trap §3.3); model dims pending W6 screenshot compare (LOW parts §3.2); no drops/particles/death-poof; egg event-only until W5; raw item-id consts pending registry items table (Wave 39+); fullbright entities; plus R2 candidate numbers (rest 30–70, tempt ×1.25) and Graze-latch/`Ambient` dead-surface notes (§3.4/§3.6) as KD-or-fix decisions. | **D2** | No D2 file in-tree. |
| 8 | **Safety + Verifier owed.** Safety: `check_public_tree.py --history`, no-assets-in-diff scan (runtime PNGs stay uncommitted, F1), F2 API audit. Verifier: `gate.sh` default **and** `--release`, stage tables verbatim → go/no-go. Integrator independent rebuild (plan gate #5); no self-certification. | **Safety / Verifier** / integrator | Neither file in-tree; banner stays IN PROGRESS (§1). |
| 9 | **Wave-2 closeout addendum still owed (CARRIED G22).** Append to `docs/waves/wave-02-log.md`: banner flip to CLOSED/PASS-WITH-WAIVER ref `a045cfc`, verbatim Wave-2 verdict harvest, unsupplied items `SESSION-ONLY-UNRECOVERABLE` (Wave-3 log §5 item 9 / GAP G22 / §7 checklist; `wave-03-log.md` itself required the same at its gate). Outside this file's ONLY-file brief; carried unchanged into Wave 4 — neither closed nor re-adjudicated by this log. | **Wave-3 D1 addendum pass / integrator** | `wave-03-log.md` §5 #9, §7, Appendix G22. GAP G22 (carried). |
| 10 | **Reviewer tickets carried (non-blocking, none dropped):** R1 M1–M5 (pose-signature form → R3/R4 confirm; duplicated tables pin; decoder-cap/corrupt boundary; non-dir path error; 24/36 reading); R2 minors — `WatchClosest` never sees player (`nearby_entities` animals-only; appending `player_pos` would fix), Graze latch unreachable in production (wire accessor/state counter later or KD as test-only), `ahead_blocked` 1.0-ahead feet-row probe vs "2-ahead" wording (below-feet-row water unseen until step-in; T2 pool fixture to confirm), `Ambient` never emitted, `hurt()` zero/negative amounts caller-trusted (heal-above-max possible), duplicate `*_PARAMS`/`ITEM_*`/egg-hook copies test-pinned; R3 notes (graze double-path hazard documented; table consolidation = W6 candidate). | Owners / integrator / T2 as noted | `wave-04-r1.md` Observations; `wave-04-r2.md` Findings #2–9; `wave-04-r3.md` §C1–C3. |
| 11 | **Model LOW-confidence parts → Wave-6 screenshot arbiter.** Cow udder placement, chicken legs (+col-36 5px line), sheep 2×6 strip + ears omission, pig snout, horn tilt: Wave 4 claims *plausible* models only, **not pixel parity** (spec §8 gate, §16 R-1; §7 Wave-6 item). Baby head-ratio ×1.35 not applied (uniform scale only) joins this list. | **Wave 6** (harness §7) | §3.2/§3.5 (R1 §B6, R3 §C1). |

## 6. Decisions log

1. **Second entity atlas at pitch 64 (spec §3).** Production block tile is
   16 (`AtlasBuilder::new(16,4)`); entity textures are 64×32 (horses 128²
   in Wave 5), so they cannot join the block atlas at pitch 16, and
   raising pitch breaks every block UV/layout invariant. Same-canvas
   native-size rects would need variable-size shelf packing inside the
   fixed-pitch builder — direct risk to the frozen block layout for zero
   Wave-4 gain (5 sprites); per-entity uploads mean N auxiliary GL
   textures + bind churn in `draw_mesh`. A second `AtlasImage`+`AtlasIndex`
   at pitch 64 reuses the existing decoder/packer, keeps block UVs
   bit-identical (R1 §A5 segment-diff-verified), and Wave 5 raises pitch
   to 128 in one place. Oversize policy is `Skip`+record, never
   `Error`/`FirstFrame` — a clipped entity texture is silently wrong;
   `missingno` fallback is honest.
2. **Probe/pose state on `AnimalState` + integrator `AiContext` fields
   (spec §5).** `Entity` must not grow fields (baby/love/pose live in the
   wrapper, §1.1), so probes (`ahead_blocked`, `standing_on_grass`) and
   pose outputs (`head_yaw_add`, `head_pitch`) plus collision flags are
   carried on `AnimalState`; the frozen `AiContext` gains exactly those
   four additive defaulted fields (+10 insertions-only lines in
   `entities.rs`, both constructors defaulting identically — R2 §A2).
   The goal→wrapper copy-back (`ctx.head_* → state`, read by
   `render_states`) is the observability path for `IdleLook`/`Graze`.
   Consequence accepted by R2: one `ahead_blocked` boolean for the
   *current* yaw only (the §5-step-1 1.0-ahead feet-row reading), which
   forces WanderLand's turn-away semantics (Decision 4) and leaves
   below-feet-row water unseen until step-in (ticket §5 #10).
3. **Wool growth semantics (spec §7, R1 §B7/R3 §A2).** `layer=1` parts
   grow **geometry** +1px/side on every axis (offset−1, size+2) while
   UVs are computed from the **stored** size — texture dims stay the
   core's. Wool body stored dims = core dims (fur alpha identical to
   core); wool head stored (6,6,6) is the fur texture's own measured
   dims, distinct from core head (6,6,8). `sheep_model(sheared=true)`
   omits both wool parts (6 vs 8 parts, no fur texture). Vertex-pinned
   exact margins in both crates.
4. **Rest-window WanderLand adaptation (I4, R2 §B4/B5).** Necessary,
   not decorative: the frozen scheduler ticks exactly one goal per tick
   (`position(can_use)`), so literal §6.5 WanderLand would starve
   `IdleLook`/`WatchClosest`/`Graze` on dry land. The 30–70-tick rest
   window (zero velocity, ~57–80% walk duty cycle — I4 candidates,
   integrator to confirm/KD, §5 #3) makes the fall-through work.
   Headings are **not** pre-validated against the probe (impossible
   through the frozen ctx); instead `ahead_blocked` triggers
   turn-away-and-wait (zero velocity that tick, bout clock frozen),
   and stuck re-pick emulates `collided_horizontally` conservatively
   (commanded move + XZ unchanged at exactly `ref_tick+1`; cannot
   false-fire across preemptions). Fully-enclosed turning-forever is
   inherent to the probe-only design (no pathfinding, R-5).
5. **Chicken tail absence (R3 §B6).** No tail part is modelled because
   none can exist: cols 38–63/rows 13–22 of `chicken.png` are fully
   transparent (0/260; 0/832 across all rows), as are rows 23–31. The
   5 pale-yellow pixels at (36,3..=7) fit no box unfold and stay
   documented LOW/unmodelled rather than inventing a part — the same
   rule that omits pig ears (0 outside pixels) and the sheep 2×6 strip.
6. **Bat 64×64 correction (spec §1.5/R-4, Wave-5 carry).** `bat.png` is
   **64×64 IHDR-verified, not 64×32** — the one entity texture that
   breaks the Wave-4/5 pitch assumption. Wave-5 spec must not reuse a
   64×32 assumption for bat (its atlas cell/packing and model unfold
   budget differ; see also §7). Recorded here so the correction is not
   lost between waves.
7. **Carried spec decisions (unchanged this wave):** F1–F7 (§1);
   tempting via raw 1.8.9 item-id consts because `items::ITEMS` is an
   empty stub and spawn egg 383 is absent (registry table = Wave 39+,
   spec §1.4); debug-spawned animals get `persistence_required=true`
   (natural-spawn persistence is Wave 6); baby AABB ×0.5 on **both**
   dims into the bridge despite the stored `Entity` keeping adult dims
   (R2 §A12); pose helpers take primitive fields, not `&AnimalRenderState`
   (crate-boundary rule, R3 §C1); chicken peck as a fixed 150-tick
   deterministic cycle (§3.5).

## 7. Wave 5 readiness + Wave 6 sketch

Readiness means: Wave 4's gate items close (§1/§5) **without** pulling
Wave-5/6 scope forward, on the frozen Wave-4 contracts — `can_despawn`
RNG contract, `MOB_TABLE` sizes, `move_entity`, block-atlas layout,
`Vertex`/`Renderer` additive-only growth, single-stream determinism,
entity atlas at pitch 64 (generic packer; pitch is a call-site choice).

**Wave 5 (spec §12 sketch; next spec decides — not this wave):**

- [ ] **Rabbit** (101, 0.6×0.7; 8 skins 64×32 incl. toast/caerbannog):
      hop AI (intermittent jump-move), timid flee.
- [ ] **Horse family** (horse 100, 1.4×1.6) — **complexity flag**:
      128×128 textures force entity-atlas **pitch 128**; markings need a
      second blended overlay draw; saddle/armor boxes; tame (heart
      particles deferred) + **ride scoping decision required**
      (spec recommendation: AI + golden-carrot 396 tempt in W5, ride
      control/input coupling deferred to Wave 39+). Includes donkey/mule
      (sketch §12; completion also listed in §13 — W5 spec to assign).
- [ ] **Wolf** (95, 0.6×0.8): bone 352 tame, sit/follow-owner (teleport
      >48), angry/tame/collar textures, creeper-avoid; combat targeting
      Wave 39+.
- [ ] **Ocelot** (98, 0.6×0.8): raw fish 349 tempt, avoid-player-unless-
      sneaking, cat variants when tamed.
- [ ] **Squid** (94, 0.95×0.95): touch-and-go sink/rise swim needs a
      **non-gravity mover** (the Wave-4 bridge is gravity-based);
      ink particles ride the particle wave.
- [ ] **Bat** (65, 0.5×0.9): flight/roost AI, also non-gravity mover;
      ceiling-roost vs orbit decision in the W5 spec; texture **64×64**
      (§6 Decision 6 — do not assume 64×32).
- [ ] **Breeding:** feed tempt food ⇒ love mode 600 ticks + hearts
      (particles deferred); `Mate`+`FollowParent` already exist (the
      latter inert in W4 for lack of `parent_pos`); baby spawn/grow-up.
- [ ] **Interactions:** sheep shear (shears 359 ⇒ wool item; `sheared`
      visual already live), cow milk (bucket 325), pig carrot-on-stick/
      saddle (329 ⇒ saddle layer; `pig_saddle.png` collected W5),
      chicken egg 344 thrown ⇒ hatch roll ⇒ chick. Spawn eggs item 383
      (damage = spawn type) needs the registry items table or consts —
      decision in the W5 spec.

**Wave 6 (spec §13 sketch; next spec decides — not this wave):**

- [ ] **Mooshroom** (96, 0.9×1.3): cow model + `cow/mooshroom.png` +
      mushroom back boxes; shear ⇒ cow + red mushroom 40.
      Donkey/mule/skeleton-horse/zombie-horse completion (§1.5 inventory).
- [ ] **Natural spawning:** caps + `spawn_position_valid` + `can_despawn`
      already in `entities.rs`; per-species biome/light/Y/grass rules
      (creature light ≥9, bat ≤3 & y≤63, squid water y46–62 per §1.1
      notes), chunk-eligibility counting; natural-spawn persistence
      replaces Wave-4 debug `persistence_required=true`.
- [ ] **Screenshot-compare harness** — the arbiter for every LOW row in
      §3.2: fixed camera per animal (adult+baby × 4 yaw angles),
      independent tiny rasteriser fed the same part tables (no Mojang
      binaries), diff threshold + human-reviewed live shots; fix part
      tables until pass. Wave 4 claims plausible models only (§5 #11).
- [ ] **Polish:** sheep wool colours by metadata, hurt-flash curve,
      death poof with particles, baby grow-up timer live. Chicken
      jockey explicitly **excluded** (needs hostile + passenger
      mechanics, Wave 39+).

**Still required before Wave 5 opens (all unchecked at log time):**
FIXBIND landed + R1 re-review PASS (§5 #1); R4 landed (§5 #4); T1
recount + T2 live capture in-tree (§5 #2/#3/#5); Batch-C scenarios
landed or formally transferred (§5 #3); PERF/Safety/Verifier/D2 landed
(§5 #6–8); integrator independent rebuild + tally (incl. FIXBIND) +
countersign. Wave-2 addendum (G22) remains owed docs debt in parallel.

Already in place (reviewer-verified unless noted): entity atlas + block
path untouched (I1/R1); model core + 4 species tables with derivation
gate (I2-core/I5/I6, R1/R3); sim bridge + goals with RNG contract intact
(I3/I4, R2); sounds stub + reference doc v1 (I8, R4 reconciliation
pending); `play.rs` spawn/build path present but draw-blocked pending
FIXBIND (I7, R4 pending).

## Appendix — evidence snapshot (2026-12-15, D1 read-only checks)

- Docs read in full: `docs/waves/wave-04-spec.md`, `wave-04-r1.md`,
  `wave-04-r2.md`, `wave-04-r3.md`, `wave-04-animals.md`,
  `docs/PROGRESS.md` (17 lines), `docs/waves/wave-03-log.md` (template +
  G15–G23/G22 carry). Directory listing of `docs/waves/` verified: no
  `wave-04-r4.md`, `wave-04-t1.md`, `wave-04-t2.md`, perf, safety,
  verifier, or FIXBIND files in-tree at log time. No cargo run, no live
  game run, no code edit, no commit by D1; the only file written is
  this log.
- Evidence gaps found by D1 (Wave-2 G6–G14 and Wave-3 G15–G23 stand as
  recorded in `wave-02-log.md`/`wave-03-log.md` Appendices; G22 carried
  at §5 #9):
  - **G24** — No FIXBIND report/verdict in-tree and no post-fix R1
    re-review: the §4 renderer binding (TEXTURE0 entity bind) is
    evidenced only as absent at R1 review + "running" per brief.
    Consequently: no drawn-animal evidence, no §15.3 live capture, and
    `play.rs`'s BLOCKED-ON-I2 drop path is the latest in-tree drawing
    state. Banner §1.1 must not be read as animals-visible.
  - **G25** — No R4 verdict in-tree: I7 confinement/FIXC2-gate/env-off
    unverified; `wave-04-animals.md` not yet re-diffed against landed
    I5/I6 tables (its §2 candidate dims and "pending in tree" stamps
    are superseded by R1/R3-verified resolved dims, §3.2/§3.5 — the doc
    itself needs an R4-driven update); `animal_sounds.rs` per-row
    names/confidences not transcribed in any doc D1 read (§3.6), so no
    sound-name strings are asserted in this log beyond spec examples.
  - **G26** — No T1/T2 verdicts in-tree: workspace test total and
    zero-lost reconciliation UNVERIFIED (game 127 is brief-supplied,
    unsourced in R1–R3, §4); §6 headless scenarios partially unproven
    (Batch-C file absent, §3.8); live wandering/graze/tempt screenshots
    owed (X wedged at times per brief; Xvfb acceptable only labelled).
  - **G27** — No PERF1/PERF2, D2, Safety, or Verifier files in-tree;
    no Wave-4 launched-agent ledger: `PROGRESS.md` (integrator-owned,
    17 lines at read) carries no Wave-4 tally breakdown, and no Wave-4
    user-requested reviewer is named in any source read (§2). Final
    tally (template 21 + S1 + FIXBIND + D1 + any user-requested agents)
    is the integrator's at gate time; exit items 1/4 unsigned.
  None of these were filled by invention; each is assigned an owner in
  §2/§5/§7, and anything D1 could not verify from files is flagged
  above — chiefly the binding's current state (G24, brief-only), the
  animals.md/sounds reconciliation (G25), all T1/T2 execution claims
  (G26), and the tally/ledger (G27).
