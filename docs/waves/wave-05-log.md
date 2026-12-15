# Wave 5 (Animals II) — Log

- **Wave:** 5 of 100. Scope per `docs/PLAN_100_WAVES.md:57-66` as quoted in
  the spec header: Waves 4–6 = all 1.8.9 animals in Rust including AI and
  runtime-loaded original models/textures; **Wave 5 = rabbit · horse family ·
  wolf · ocelot · squid · bat · breeding · interactions** (feeding/shearing/
  milking/egg interactions, tempt/follow/panic goals).
  Mooshroom + natural spawning + screenshot-compare stay **Wave 6**
  (`wave-05-spec.md` header, §14 exit gate).
- **INTEGRATOR GATE SIGNATURE (2026-12-15): Wave 5 gate = PASS-WITH-EXCEPTIONS.**
  Both gates exit 0 live (Verifier, `wave-05-verifier.md`); 803 tests zero-lost.
  Bound certification BLOCKED-EXCEPTION (50795+202963 at every PERF poll; RD3/RD6
  oracles exact; runbook G4 parameterized) — owed reruns carried to Wave 6.
  Live §14.3 PARTIAL-PASS (rabbit hop + bat flight PASS; wolf tame/ocelot/horse-coat/
  squid-visual/bat-hang LIMITs; panic/graze live NOT VERIFIED, headless PASS).
  R2 C1 closed functionally (Batch-C 18/18), C2 killer-bunny fixed, C3 bat deviation
  documented. Not a clean PASS; no §5 certification claimed.
- **Spec:** `docs/waves/wave-05-spec.md` (S1, §§1–15; frozen cross-agent
  types §3, exit gate §14). I7 (`play.rs`) is Batch C serialized — starts
  only after I1/I2/I5/I6 render+sim land and the integrator confirms no
  in-flight `play.rs` work; Batches A–B never touch `play.rs` (spec header).
  No agent commits; no parallel cargo; `CARGO_BUILD_JOBS<=2`; offline
  (spec header).
- **INTEGRATOR GATE SIGNATURE: none at log time.** `docs/PROGRESS.md`
  (19 lines read by D1) still carries Wave 4 as its latest wave row
  (PASS-WITH-EXCEPTIONS, 693 tests, bound cert BLOCKED-BY-COMPETITOR) and
  a cumulative **111 / 2100** launched tally; no Wave-5 gate row exists.
- **Review base cited by R1/R2:** HEAD `d924ce5` + uncommitted Wave-5 tree
  (`wave-05-r1.md:3-4`, `wave-05-r2.md:3-4`). D1 performed no git audit in
  this pass; commit state of the Wave-5 tree at log time is therefore
  **not claimed** here.
- **Log date:** 2026-12-15 · **Author:** Docs Agent D1 (Wave 5)
- **Status at log time: IN PROGRESS — exit gate NOT met/written as passed.**
  R1 PASS; R2 CONDITIONAL (C1 Batch-C file later landed by T2, C2 killer
  row amended in code post-R2, C3 bat floor clamp still accept-or-fix);
  R3 PASS-WITH-EXCEPTIONS (2 doc corrections); R4 PASS-WITH-EXCEPTIONS per
  its summary table, but the verdict file on disk truncates mid-A4 (§5/G32);
  T1 stages PASS on the start snapshot with post-drift supplementary runs;
  T2 Batch-C 18/18 PASS + live PARTIAL-PASS; PERF1 **BLOCKED-BY-COMPETITOR
  — NOT-CERTIFIED** (bound cert blocked per PERF1, §3.11).
  **PERF2 / D2 / Safety / Verifier are PENDING** (no verdict files in-tree
  at D1's directory check). The banner stays **IN PROGRESS until the
  Verifier** runs the full gate on the settled tree (spec §14.1).
  Runbook §8.2 G4 radius-parameterization is **not landed** (grep-verified,
  §5/G30) and `docs/waves/wave-05-animals.md` **does not exist** (§5/G31).

## How to read evidence in this log

| Tag | Meaning |
|---|---|
| `IN-TREE VERIFIED` | D1 read the named file in this pass (spec §§9–14, `wave-05-r1/r2/r3/r4.md`, `wave-05-t1.md`, `wave-05-t2.md`, `wave-05-perf1.md`, `wave-04-log.md`, `docs/PROGRESS.md`, the `docs/waves/` directory listing, runbook §8.2 by grep/read, and scoped greps of `animal_sounds.rs`/`animal_goals.rs`/the sim `*_PARAMS` re-exports). No cargo, code audit beyond the reviewers' cited reads and those greps, or live game run was performed by D1 (brief: docs only, no cargo). |
| `AGENT-REPORTED` | Reported by the named reviewer/tester/auditor in its in-tree verdict file (R1–R4, T1, T2, PERF1), or supplied in the integrator brief for this log (FIXKB label; pig void-fall observation, §5/G34; duplicate-params dedupe attribution, §3.13). Not independently re-run by D1. |
| `UNVERIFIED` | No authoritative in-tree re-run yet. The settled-tree 803 workspace count is UNVERIFIED as a gate figure (§4/G36) — T1's as-executed figure is 785 and its 803 is a labelled post-drift expectation. |
| `PENDING` | Agent still running / verdict not yet in-tree at log time (PERF2, D2, Safety, Verifier; I8 doc + runbook edit). |
| `GAP Gn` | Evidence expected on disk was not found / not present in the sources read at log time. Numbering continues from Wave 4 (**G24–G27**, `wave-04-log.md` Appendix): Wave-5 gaps start at **G28** (§5/Appendix). Wave-2 gap **G22** (closeout addendum) is **carried, still owed** — not re-adjudicated here (§5). |

## 1. Goal and exit gate

**Goal (spec header, §§4–11):** land the second animal wave on the frozen
Wave-4 framework — one entity atlas at pitch 128 with 42 sprites, additive
model-pose extensions, the extended sim bridge (movers, teleport, growth,
`interact()`), six new goals, pixel-derived rabbit/squid/bat and
horse/wolf/ocelot models, breeding, sounds mapping, and `play.rs`
integration behind `CASCADE_SPAWN_ANIMALS2` — with horse riding control
deferred to Wave 39+ (§9.3), natural spawning and mooshroom deferred to
Wave 6, and milk/wool "gives" as event+log only (§10.4).

**Exit gate (spec §14, all required; integrator signs — no
self-certification):**

1. `scripts/gate.sh` exit 0 default + `--release` (Verifier stage table
   in-tree); clippy `-D warnings` clean on `mc189-render`/`mc189-sim`/
   `mc189-game`. **Not met at log time:** no Verifier file in-tree; T1 ran
   the equivalent stages on the start snapshot (§4) and labelled
   post-drift supplementary reruns, but explicitly requires the standard
   gate re-run on the settled, committed tree (`wave-05-t1.md`
   Discrepancy #3, "Required integrator actions").
2. Tests **≥693 + new Wave-5 tests, zero lost**; §7.3 headless scenarios
   green on T2 re-run (≥2 seeds): hop, horse tame/bucked seeded, wolf
   tame/sit/follow/teleport/angry/prey, ocelot flee/sneak/tame/hunt, squid
   oscillation, bat hang/fly, breeding→born→grown, interact outcomes,
   determinism. **Met at T1/T2 level, gate recount pending:** T1
   reconciles 693 → **785 as-executed, exact, zero lost**, with the
   post-drift settled expectation **803** (sim 247 = 221+8+18, §4/G36);
   T2 lands `tests/animals_wave5.rs` **18/18 PASS** with measured margins
   (§3.10). The ≥693 floor itself is cleared under either figure; the
   Verifier recount on the settled tree is PENDING.
3. **Live evidence:** `CASCADE_SPAWN_ANIMALS2=1` run shows
   rabbit/horse/donkey/wolf/ocelot/bat with correct textures/models
   wandering (T2 screenshots in `wave-05-t2.md`); squid evidence =
   headless pool + labelled live attempt; W4 showcase regression shot;
   env-off unchanged; runbook §8.2 G4 parameterization in-tree (§11.2).
   **Partially met:** T2 live is **PARTIAL-PASS** — rabbit (incl. genuine
   airborne hop) and bat flight PASS, herd probe counts PASS, squid dry
   LIMIT, horse presence PARTIAL, wolf/ocelot/bat-hang NOT VERIFIED live,
   panic/graze live unverified (§3.10/G33). Runbook parameterization:
   **not in-tree** (G30). No panic/graze live frame exists; both are
   headless-proven only. This also closes only part of the carried Wave-4
   §15.3 partial (baby rabbit now live-visible; live panic still open).
4. R1–R4 PASS (or fix + re-review); PERF numbers recorded; D1/D2/Safety
   artifacts in-tree; `check_public_tree.py --history` PASS.
   **Not met:** R2 CONDITIONAL (C3 decision owed, §5/G35), R3/R4
   PASS-WITH-EXCEPTIONS with minor tickets open, PERF1 recorded but
   BLOCKED-BY-COMPETITOR, PERF2/D2/Safety/Verifier PENDING; this log is
   D1 only.

Frozen invariants for the whole wave (spec §2): **F1** no Mojang assets
committed, textures runtime-only; **F2** `Vertex` 32B, existing `Renderer`
signatures, `Mesh`, block-atlas layout, `can_despawn` RNG contract
(draw count/order per living animal per tick unchanged for non-W5
behaviours), `MOB_TABLE` sizes, `move_entity` signature — unchanged;
additive-only (new `AiContext`/`AnimalState`/`SpeciesParams`/`PartPose`/
`AnimalRenderState` fields all defaulted, new files, new `AnimalEvent`
variants); **F3** no f64-order change in existing worldgen/noise/player
paths; **F4** MSRV 1.74 (no `is_none_or`), no new deps, no threads;
**F5** one `JavaRandom` per `AnimalWorld` (W5 draws in documented
spawn-order spots in the same stream); **F6** entity sampling NEAREST,
no mip; **F7** goal speeds are goal-native candidates (tests assert
direction/displacement/state, not exact vanilla speeds); **F8**
single-home params: new species params live **only** in `animals.rs`
canonical consts (§3.13 dedupe closes the Wave-4 duplicate pattern).

### 1.1 Banner truth-check: bound certification blocked, oracle exact

The load-bearing banner fact is PERF1's certification verdict
(`wave-05-perf1.md` §1.4/§7): in a **483 s poll (25 polls)** a
competitor-free + load1<2 window **never occurred** — foreign Cascade
pids **50795 and 202963** were present at every poll (cargo never), and
load1<2 held only at polls 23–24 with both competitors still present.
No certifying run was made; all four blocked-branch runs classify
`VERDICT: INCONCLUSIVE-contended` (exit 2). What PERF1 **does** establish
cleanly is oracle correctness on the Wave-5 tree: the RD=3 pin reproduces
the radius-3 oracle **exactly** (all five walk centres + both idle spawn
rows, §3.11) and the default radius-6 settle reproduces
**169 / 1137728 exact**. Banner therefore reads: **reviewer/tester level
largely PASS/PASS-WITH-EXCEPTIONS; restated bound NOT-CERTIFIED
(BLOCKED-BY-COMPETITOR); exit gate OPEN pending PERF2/D2/Safety/Verifier
and the runbook/doc landings.** This log claims no certification.

## 2. Agent roster

Scope/files-owned are from spec §§4–12. "Evidence pointer" = the in-tree
artefact or §3/§4 result. Reviewer verdicts link their owned files.

| Agent | Scope | Files owned | Status at log time | Evidence pointer |
|---|---|---|---|---|
| **S1** Specifier | Wave-5 spec: inventory §1, frozen invariants §2, frozen types §3, I1–I8 briefs §§4–11, reviewers/testers/perf/docs §12, sequencing §13, exit gate §14, risks §15 | `docs/waves/wave-05-spec.md` (only deliverable) | **Done** | Spec file on disk (753 lines, read by D1). |
| **I1** Entity atlas pitch 128 | Extend allowlist to the frozen 42 sprites (`pig_saddle` in, `mooshroom` out), pitch-128 production call site left to I7, `Skip`+record / soft-skip unchanged | `crates/mc189-render/src/atlas.rs` ONLY | **Done; R1 PASS (§3.1)** | `wave-05-r1.md` §A1–A7. |
| **I2** Model core extension | `PartPose` appended `body_pitch`/`tail_wag`, part ids 16–28, tentacle `(id−20)%4` slots, layer≥2 no-growth pin, ears/mane head-group | `crates/mc189-render/src/model.rs` + `lib.rs` mod line ONLY | **Done; R1 PASS (§3.2)** | `wave-05-r1.md` §B1–B8. |
| **I3** Sim framework II | `SpeciesParams`/`AnimalState` appended fields, `AiContext` additive fields, bridge §6.1 (probes/target/sitting/movers/damage/teleport/breeding sweep/despawn), `interact()` precedence §6.3, growth scale | NEW-code in `animals.rs`, additive `entities.rs`, `lib.rs` line | **Done; R2 PASS (§3.3/§3.5, observations O1–O5)** | `wave-05-r2.md` §A1–A6. |
| **I4** Goals II + Batch-C tests | `HopMove`/`AvoidPlayer`/`FollowOwner`/`MateNear`/`SquidSwim`/`BatFlutter`, `species_scheduler`/`tamed_scheduler` tables §7.2; Batch C: `tests/animals_wave5.rs` + `follow_parent_inert` update | NEW `animal_goals.rs` additions + `lib.rs` line; Batch C: `tests/animals.rs` (one test) + NEW `tests/animals_wave5.rs` | **Code done; CONDITIONAL at R2** — goals/tables PASS (R2 §B1–B2), Batch-C file **absent at R2 review** (B5 FAIL) → landed by **T2** (§3.10); killer-row C2 amended post-R2 (§3.4); bat floor C3 open | `wave-05-r2.md` §B1–B5 + conditions C1–C4; `wave-05-t2.md` Part 1. |
| **I5** Rabbit + squid + bat | Render+sim for rabbit (8 skins, one geometry)/squid (mover Squid)/bat (64×64, mover Flight); pig/sheep small edits (`pig_saddle_parts`, pose literals, `try_shear_item`); derivation gate §8 | NEW `model_rabbit_squid_bat.rs` + `animal_rabbit_squid_bat.rs`; edits to `model_pig_sheep.rs` + `animal_pig_sheep.rs` ONLY for §8.4 | **Done; R3 PASS-WITH-EXCEPTIONS (§3.6)** (rabbit coverage doc arithmetic only) | `wave-05-r3.md` §A1–A5. |
| **I6** Horse family + wolf + ocelot | One parameterized horse geometry (coats/markings/armor layer-2, saddle state-only), wolf collar/texture swap/sit, ocelot morphs; sim helpers/tame curves/heal/armor tables; derivation gate §9 | NEW `model_horse_wolf_ocelot.rs` + `animal_horse_wolf_ocelot.rs`; `animal_cow_chicken.rs` duplicates ONLY (§3.1 sync) | **Done; R3 PASS-WITH-EXCEPTIONS (§3.6)** (chestnut-alpha doc claim + seeded-test pin strength) | `wave-05-r3.md` §B1–B4. |
| **I7** `play.rs` integration (Batch C) | `CASCADE_SPAWN_ANIMALS2` showcase, `tick_with_input` + sneak/pause/event plumbing, 14-arm render dispatch at per-kind tex dims + pitch-128 atlas, RMB pick/interact precedence + consume/give rules | `crates/mc189-game/src/play.rs` ONLY | **Done; R4 PASS-WITH-EXCEPTIONS (minor only) (§3.8)** — A1/A3 minor findings R4-1/R4-2; A5 (summary): horse/donkey tame PASS live, wolf-tame live LIMIT honest | `wave-05-r4.md` summary table + §A1–A4 (body truncates after A4, G32). |
| **I8** Sounds + reference doc + runbook G4 | `sound_name` extension to 14 kinds × all events (§11.1); `wave-05-animals.md` reference (§11.3); runbook §8.2 G4 radius-parameterization (§11.2) | `animal_sounds.rs`, NEW `docs/waves/wave-05-animals.md`, `wave-02-fps-runbook.md` §8.1–8.2 ONLY | **Split: sounds DONE; doc + runbook NOT LANDED** — sounds PASS (R4 summary B-pass; §3.7); **`wave-05-animals.md` absent** in directory listing (G31); **runbook §8.2 still old text** by grep (G30) | `wave-05-r4.md` §B summary + execution evidence; D1 grep of runbook (`:531` old G4) + directory listing. |
| **FIXKB** Fix agent (R2 C2 round) | Amend the §7.2 rabbit row per R2 condition C2: attack goal for the bridge-assigned killer target (variant 7 + named), gated so normal rabbits never attack | `animal_goals.rs` rabbit scheduler + `AiContext` killer flag (per T1/T2 evidence; no FIXKB report in-tree) | **Done in code per T1/T2 evidence; no standalone verdict file** — 2 killer tests landed post-R2, HopMove index 7→8, rabbit row 11→12; T2 #14 PASS through the production scheduler (§3.4) | `wave-05-t1.md` §2.1; `wave-05-t2.md` #14; D1 grep (`animal_goals.rs:62` "Rabbit goal count 11 -> 12", `:2886`, `:2924`, `:3038`). Formal R2 re-review not in-tree (§5/G35). |
| **R1** Reviewer (I1+I2) | Block path bit-identical; 42-sprite allowlist vs §1.3; pitch-128 rects; layer≥2 pin; `PartPose` defaults = Wave-4 meshes bit-identical | Read-only (+ scoped cargo); verdict → `wave-05-r1.md` | **Done: I1 PASS, I2 PASS — R1 overall PASS** (§3.1/§3.2) | [`wave-05-r1.md`](wave-05-r1.md) (277 lines). Render 98 passed, atlas filter 17 (§4). |
| **R2** Reviewer (I3+I4) | `entities.rs` additive-only; §3.3 ctx defaults both constructors; `can_despawn` untouched; draw-order audit; scheduler tables index-pinned; sitting/teleport/breeding pins | Verdict → `wave-05-r2.md` | **Done: I3 PASS, I4 CONDITIONAL** (C1 Batch-C absent at review → landed by T2; C2 spec-owned killer contradiction → amended post-R2; C3 bat floor-clamp accept-or-fix **open**) | [`wave-05-r2.md`](wave-05-r2.md) (519 lines). Sim 219+8 at review (§4). |
| **R3** Reviewer (I5+I6) | Derivation gates with independent PIL re-decodes (≥1 part/species, unfold fits incl. 128²/64×64); overlay present/absent by state; hang pose; tentacle ids; no RECALL as CONFIRMED | Verdict → `wave-05-r3.md` | **Done: I5 PASS-WITH-EXCEPTIONS, I6 PASS-WITH-EXCEPTIONS** (LOW doc/test-strength findings R3-A1/B1/B4) | [`wave-05-r3.md`](wave-05-r3.md) (381 lines). Render 19 + sim 9 module tests (§4). |
| **R4** Reviewer (I7+I8) | `play.rs` diff confined; env2-off bit-identical; RMB precedence + consume rules; pick tests; I8 tables vs `sounds.json`; runbook edit = §11.2 only | Verdict → `wave-05-r4.md` | **Done per summary: I7 PASS-WITH-EXCEPTIONS (minor), I8-sounds PASS, R4 overall PASS-WITH-EXCEPTIONS** — **but the file truncates mid-A4**; A5/B bodies not readable in-tree (G32) | [`wave-05-r4.md`](wave-05-r4.md) summary table + §A1–A4 + execution evidence (289 lines on disk). |
| **T1** Tester (full matrix) | `gate.sh`-equivalent stages + count reconciliation vs Wave-4 settled **693**, zero lost, enumerate Wave-5 tests | → `wave-05-t1.md` | **Done** — 8/8 stage groups PASS on start snapshot (785); post-drift supplementary fmt/test/clippy PASS after author's lint fix; settled-tree gate re-run owed (§4/G36) | [`wave-05-t1.md`](wave-05-t1.md) (374 lines). |
| **T2** Tester (Batch-C + live) | §7.3 integration scenarios through the real bridge + production schedulers; adversarial re-runs; live `CASCADE_SPAWN_ANIMALS2=1` captures + wolf bone-tame attempt | → `wave-05-t2.md` + `tests/animals_wave5.rs` | **Done** — Batch-C **18/18 PASS**; live **PARTIAL-PASS** (rabbit/bat PASS; squid dry LIMIT; horse PARTIAL; wolf/ocelot/bat-hang NOT VERIFIED live) (§3.10) | [`wave-05-t2.md`](wave-05-t2.md) (187 lines) + `crates/mc189-sim/tests/animals_wave5.rs`. |
| **PERF1** Auditor 1 | Restated-bound certification attempt (RD pinned to 3, `stream_classify.py` only); animal delta; oracle exactness | → `wave-05-perf1.md` | **Done: BLOCKED-BY-COMPETITOR — NOT-CERTIFIED**; RD3 + RD6 oracles exact; animal Δ −1.4% contended, hitch attribution INCONCLUSIVE (§3.11) | [`wave-05-perf1.md`](wave-05-perf1.md) (720 lines). |
| **PERF2** Auditor 2 | Release settled FPS / entity cost / atlas build / sim tick µs; >5% regression explained or reverted (spec §12) | → `wave-05-perf2.md` | **PENDING** — no file in-tree (directory listing verified by D1) | §5/G28. |
| **D1** Docs (= this log) | `docs/waves/wave-05-log.md` | This file only | **Running (this file)** | — |
| **D2** Docs | TODO/KD final: item-meta deferred (dye cycle, milk meta, wool colour), thrown-egg hatch, horse ride Wave 39+, baby linear scale, wolf teleport 32 candidate, squid dry suffocation, fullbright entities, model LOW rows → W6 (spec §12) | `TODO.md` + `KNOWN_DIFFERENCES.md` | **PENDING** — no D2 artifact in-tree | §5/G28. |
| **Safety** auditor | `check_public_tree.py --history`; no assets in diff; F2 API audit (spec §12) | → `wave-05-safety.md` | **PENDING** — no file in-tree | §5/G28. |
| **Verifier** | `gate.sh` default + `--release` stage tables verbatim → go/no-go (spec §14.1); independent of integrator rebuild | → `wave-05-verifier.md` | **PENDING** — no file in-tree; settled-tree recount (803?) is its first job | §4/§5/G28, G36. |
| Integrator (main agent, not counted as a wave agent) | Sequencing/Batch-C gate; FIXKB spawn; duplicate-`SpeciesParams` dedupe (§3.13); independent rebuild (plan gate #5); PROGRESS row + tally; signs exceptions | — | **In progress** | `docs/PROGRESS.md` (19 lines) still shows Wave 4 as latest row, 111/2100 cum. |
| User-requested reviewers (Wave 5) | — | — | **None named in the sources D1 read** (spec §12 roster, R1–R4/T1/T2/PERF1 headers name no Wave-5 user-requested reviewer). If the integrator spawned any, their verdicts are owed in-tree — D1 invents no names. | Directory listing: no wave-05 user-reviewer file. |

**Plan-tally note:** `docs/PROGRESS.md:4` at D1's read states 111/2100
launched (pre-plan excluded) with no Wave-5 breakdown D1 could reconcile
(template 21 roles in spec §12 + S1 + FIXKB + D1 itself + any
user-requested reviewers; T2 also acted as the Batch-C landing agent for
I4's §7.3 deliverable). Final tally is the integrator's at gate time.

## 3. Results

### 3.1 Entity atlas pitch 128, 42 sprites (I1) — R1 PASS

`ENTITY_ATLAS_ALLOWLIST` (`atlas.rs:270-313`) holds **exactly 42 names**,
strictly sorted, set-equal to spec §1.3 (W4 five + 37 Wave-5: 8 rabbit,
7 horse coats, donkey/mule, skeleton/zombie, 4 markings, 3 armor, wolf×3
+ collar, cat×4, squid, bat, pig_saddle), `pig_saddle` in, `mooshroom`
out (R1 §A1, independent Python set/sort parse + real-tree IHDR dims for
all 42: horse family 128×128, bat 64×64, rest 64×32). Packing:
42+1 missingno = 43 cells → cols 7 × pitch 128 → 896×896 raw → **1024×1024**
pow2 canvas; rects keep native sprite dims (bat `[0,0,64,64]`, horse_brown
`[640,128,128,128]`, missingno `[0,768,16,16]`), no overlaps (R1 §A3).
`build_entity_atlas` signature and body are **byte-identical to HEAD**
except docs + the allowlist const; oversize is hard-coded `Skip`
(never `Error`/`FirstFrame`, recorded in `skipped`, `missingno` fallback),
missing dir/files soft-skip to a missingno-only/partial atlas (R1
§A2/A4/A5). **Blocks path bit-identical:** production diff hunks are only
module docs, the allowlist const+docs, and fn docs; zero changed lines in
`build_atlas`/`AtlasBuilder`/`pack_tiles`/collect/decode (R1 §A6).
Per-mesh `tex_w/tex_h` already existed, so mixed sizes are per-mesh with
no builder signature change (R1 §A7) — the production pitch-128 call site
is I7's (§3.8). Atlas filter runs **17** tests, not the brief's expected
16: the extra is I5's allowlist cross-check matching by name — a superset,
nothing missing (R1 §Tests).

### 3.2 Model core pose extensions (I2) — R1 PASS

Additive-only on the frozen Wave-4 types (R1 §B): `PartPose` appends
`body_pitch: f32` and `tail_wag: f32` (both `Default` 0.0, helper literals
emit 0.0); part ids appended at frozen values (`PART_TAIL=16`,
`PART_EAR_LEFT/RIGHT=17/18`, `PART_MANE=19`, `PART_TENTACLE_0..=7=20..=27`,
`PART_COLLAR=28`); `build_part_mesh` signature unchanged.
**`body_pitch`** = `Rx` about the first `PART_BODY` pivot (fallback: feet
origin when no body part — documented, Observation O2), applied to all
parts after the part-local pose and before scale/yaw, on both points and
directions; skipped at exactly 0.0. **`tail_wag`** = `Ry` about each tail
part's own pivot only. **Tentacles** map `(id−20)%4` onto `leg_swing`
slots (staggered pairs 0/4, 1/5, 2/6, 3/7). **Head group** gains exactly
ears+mane; tail/tentacles/collar/body excluded. **Layer semantics pinned:**
`layer==1` grows (+1px/side, W4 wool), **`layer>=2` ⇒ geometry identical
to layer 0 with stored-size UVs** (full-Mesh equality layer 2 and 3 vs
layer 0 pinned by test) — the rule every Wave-5 overlay relies on (seal
§6 Decision 2). **Zero-pose bit-identical:** both new stages copy through
at 0 (and at non-finite→0), so Wave-4 meshes at default pose are
bit-identical to Wave 4 (R1 §B4; new-id tail routing at wag 0 is identity,
O4). Inherited boundaries noted, not findings: present-but-corrupt/>2048px
PNGs error in the shared decoder before Skip applies (O3, W4 contract).

### 3.3 Sim framework II (I3) — R2 PASS (observations O1–O5)

`AnimalKind` now has exactly **14 kinds** (spawn ids: Pig 90 … Chicken 93,
Bat 65, Squid 94, Wolf 95, Ocelot 98, Horse/Donkey/Mule/SkeletonHorse/
ZombieHorse all 100, Rabbit 101; `all()`/`params()` single-home routing).
`SpeciesParams` appends §3.1 fields in exact spec order (`mover` Land
default, `breed_foods`, `prey_kinds`, `aggro_range`, `heal_foods`,
`tame_item`/`tame_chance`, `tempt_requires_sneak`, `growth_ticks` 24000,
`tex_w/tex_h`); Wave-4 consts carry the frozen defaults, new consts carry
§3.5 tables (rabbit tempt 391/396/37 breed 391/396 hp3; horse breed
296/353/260/322/396, shared heal 296→1/353→2/260→3/396→4/322→10, tex
128×128; donkey breed 322/396; mule sterile `breed_foods: []`;
skeleton/zombie hp 15/20 no tempt/breed/heal/tame; wolf bone 352 @1/3,
heal list incl. 364/320/366/424/413→4, prey `[Sheep,Rabbit,Chicken]`
aggro 16.0 as RECALL candidate; ocelot 349/460 sneak-gated, tame 349 @1/3,
prey `[Chicken,Bat]`; squid mover Squid; bat mover Flight tex 64×64) —
sizes match `MOB_TABLE` for every kind (R2 §A1). `AnimalState` (§3.2
order, collar default 14), `AiContext` (§3.3 order — `entities.rs` diff
is **+21 lines insertions only**, both constructors default identically,
`can_despawn` **byte-unchanged**), events/`InteractOutcome` verbatim §3.4
(11 event variants incl. `Attack{id,target_id:Option<u32>,amount:f32}`
with `None`=player), and `tick_with_input`/`tick` (kept, sneaking=false),
`spawn_with_variant`/`spawn` delegation, `debug_set_*` — all PASS (R2 §A2).

**Bridge §6.1 (R2 §A3):** probes add `ceiling_dist` (cap 16.0),
`mate_pos` (nearest adult same-kind love>0 ≤8), `prey_pos` (nearest
`prey_kinds` ≤ `aggro_range`), `parent_pos` (live parent via `parent_id`;
missing/dead ⇒ None — **`FollowParent` goes live**), `player_pos/
player_sneaking/sitting/hanging` ctx fills with `hanging` write-back;
tempt target only if held ∈ tempt and the sneak gate passes. Target
priority first-hit-wins: **killer-bunny (rabbit variant 7 + `entity.named`
≤16) > tamed retaliation > prey > tempt**. Sitting animals skip the
scheduler (horizontal vel 0; gravity/collision still settle them).
Movers: `Land` = W4 path verbatim; `Squid` = same code, goal owns `vel_y`
in water, gravity settles dry; `Flight` skips gravity + liquid drag, goal
owns all velocity, collision still mirrors `move_entity`, plus the hang
snap (`pos_y := ceiling_bottom − eff_h`, `vel_y := 0` when hanging under a
probed ceiling). Damage: `damage_dealt>0` resolves to the nearest other
animal ≤1.0 of the target snapshot (never self) + `Attack{Some(_)}`, or
`Attack{None}` event-only for player targets (no player damage in W5).
Post-move (spawn order): **teleport** tamed !sitting Wolf/Ocelot at
`dist > 32.0` strict to `player + [(d·2−1)·2, 0, …]` (**x drawn before z**,
pinned at ==32 no-op / 40-block teleport); growth countdown ⇒ `GrownUp`;
sheared-sheep wool regrow (6000 ticks) ⇒ `sheared=false`; `angry_ticks`−1.
`hurt()` extension: wolf/ocelot with attacker ⇒ `angry_ticks=100`.
Despawn: tamed folds into `can_despawn` (persistent early-return, **no
draw** — the one documented stream change); all other draw order/counts
Wave-4 verbatim. Non-blocking observations carried to §5/G35: O1 ocelot
retaliation extension (documented clarification), O2 tempt-close
`Attack{None}` wart, O3 positions-only ambiguity (spec R-3).

**Growth (§3.2, R2 §A6):** continuous baby scale
`baby_scale + (1−baby_scale)·(1 − growth_left/growth_ticks)` — at spawn
exactly `baby_scale` (0.5; Wave-4 spawn tests unaffected), halfway
(12000) 0.75, adult exactly 1.0; both effective AABB dims scale.

### 3.4 Goals II (I4) + killer-bunny fix (FIXKB) — R2 CONDITIONAL, amended in code

Scheduler tables §7.2 verified index-pinned at R2 review (counts +
indices): Pig 9, Sheep 9, Cow 8, Chicken 10, **Rabbit 11** (R2 snapshot),
Horse 9 (MateNear at 2), Donkey 10, Mule 8 (Tempt at 2, no MateNear),
Skeleton/Zombie 7, Wolf wild 5 / tamed 6, Ocelot wild 9 / tamed 9,
Squid 2, Bat 2; `MateNear` insertion shifts Wave-4 indices (cow Tempt 3…)
and `tamed_scheduler` swaps wolf/ocelot rows, falling back to wild for
horse (R2 §B1). New goals PASS (R2 §B2): **`HopMove`** (crouch rest
20–60t with zero xz velocity, grounded `vel_y=0.42` launch + heading
velocity, airborne horizontal ×0.35, `ahead_blocked` turn-away, simulated
bridge-gravity arc apex 0.5–1.1 landing >0.8 displaced — all unit-pinned);
**`AvoidPlayer`** (usable iff dist <6.0 strict and !(sneaking && held∈fish);
sneak-alone and fish-alone both flee; boundary matrix pinned);
**`FollowOwner`** (strict >2.5 and `!sitting`; teleport is bridge-side);
**`MateNear`** (love>0 && `mate_pos`; absent from wolf/mule/undead/wild-
ocelot/squid/bat rows per §7.2); **`SquidSwim`** (dry unusable; rise
10–30t `vel_y+0.08`/0.06, sink 20–60t `vel_y−0.06`/0.03, first phase rise,
no surface-seeking term, RLE-pinned over 600t); **`BatFlutter`** (hang
<2.0 → `hanging=true` vel 0 with LOOK fall-through when stably hung;
provoke <4.0 breaks hang; re-hang needs flown + ≥100 flight ticks +
ceiling <1.2 + expired 40–120t bout; speed 0.18, turn 0.06 rad/t,
`sin(tick·0.3)·0.06` bob, ceiling `vel_y` cap `ceiling_dist−0.5`).
Prey wiring is reuse of the untouched `AttackOnCollide` (wolf wild idx 1,
tamed idx 1, ocelot wild idx 5; factory damage wolf 4.0 / ocelot 3.0
RECALL-LOW, attack speed walk·1.25) served by bridge `prey_pos` (R2 §B4).

**Killer-bunny fix (R2 condition C2, spec-owned contradiction):** at R2
review the §7.2 rabbit row (11 goals) contained no attack goal, so the
bridge-assigned player target had no production goal to chase/damage it
with — R2 ruled no killer-bunny behaviour could be claimed. Post-R2 the
row was amended in code (FIXKB): a `KillerBunnyAttack` goal at **index 2**
(after Panic), gated by a new additive `ctx.killer_bunny` flag (variant 7
+ named, bridge-set) + player target; HopMove shifts 7→8 and the rabbit
row is now **12 goals** (D1 grep: `animal_goals.rs:62,2886,2924,3038`;
T1 §2.1 counts the +2 tests). Normal (non-flagged) rabbits never engage
it — pinned by `killer_bunny_attack_engages_only_with_flag_and_target_no_rng`
and `scheduler_rabbit_killer_bunny_at_index_2_normal_rabbit_never` (T1),
and end-to-end by T2 #14 through the production scheduler (§3.10). Player
damage remains **event-only** in W5 (`Attack{None}`, no damage applied —
§6.1.5 KD). Formal R2 re-review of the amendment is not in-tree as a
separate file (§5/G35); R4 §A1 verifies the play-side killer wiring.

**Bat floor clamp (R2 condition C3, still open):** the ceiling clamp is
implemented; the spec's floor side (`floor+0.5 ≤ y`) is **not** — §3.3
froze only `ceiling_dist` and goals see no world, so descent is bounded
only by bridge floor collision. Documented in-module (not silent);
integrator must accept as KD or add a `floor_dist` probe (§5/G35).

### 3.5 Breeding + `interact()` (I3) — R2 PASS

**Breeding sweep (§6.1.7, R2 §A4):** post-loop pairs i<j in scan order;
same kind, both adult, both love>0, both cooldown 0, dist ≤2.0, neither
sitting, ocelot both-tamed, plus `!breed_foods.is_empty()` (sterile kinds
never breed). Baby at the exact midpoint via `spawn_with_variant` with
`species_scheduler` installed and `parent_id` set; parents consumed
(`love=0`, cooldown 6000) so a pair breeds at most once per tick; `Born`
emitted. Inheritance: Horse draws coat `next_int_bound(7)` **then**
markings `next_int_bound(4)` (2 draws, before spawn); Rabbit/Ocelot/
Donkey inherit the first parent's variant/markings, no draws. At R2 the
foal two-draw order had no pin (O4 test gap) — **closed by T2 #17**
(seed 99 foal variant 4 / markings 1 replicated exactly, §3.10).

**`interact()` precedence (§6.3, R2 §A5) — first match wins:**
shears 359+unsheared sheep → `Sheared{consume:false}` (regrow 6000,
`Shear` next tick) · bucket 325+adult cow → `Milked` (queued event) ·
saddle 329 (pig unsaddled / tamed living horse-family) → `Saddled{true}`;
undead → `NotApplicable` · armor 418→1/420→2/419→3 living horse-family →
`Armored{true}` · dye 351+tamed wolf → `Collared{true}`
(`collar_color=(c+1)%16`, meta-less cycle KD) · tame items (wolf bone 352
any sneak; ocelot fish 349 requires sneaking else `Disturbed` **no draw**)
→ one `next_float() < tame_chance`, consume either way; success installs
the tamed scheduler, sets sitting (wolf/ocelot), queues `Tamed`; ocelot
success then draws morph `next_int_bound(3)` · empty hand: tamed
wolf/ocelot → `SitToggled`; untamed rideable horse → §9.3 roll
`p=min(0.85, 0.25+0.05·attempts)` (fail: attempts+1, `Bucked` event +
outcome; success: attempts reset, `Tamed`) · foods: heal clamped-to-max
whenever applicable; outcome priority adult-breedable (`FedLove`, love
600) > baby (`Grew`, −growth/10) > heal-only (`Healed`); blocked ⇒ `None`,
unrecognized ⇒ `NotApplicable`. **Horse food-roll dominance:** an untamed
adult fed breed/heal food rolls once **after** heal/love; a food outcome
dominates the return while `Tamed`/`Bucked` events still fire (pinned
both ways, R2 §A5). Guards: missing/dead/squid/bat → `NotApplicable`, no
draws, no state change. Carried wart O5/C4: a failed food-roll with no
food outcome surfaces as unit `Bucked` (no consume flag) — I7/R4 convention
pinned at play level (§3.8), integrator to accept/document (§5/G35).

### 3.6 Species models I5/I6 (pixel-derived, LOW parts carried) — R3 PASS-WITH-EXCEPTIONS

**I5 rabbit/squid/bat (R3 §A):** Rabbit = **one geometry, 8 skins** —
R3 PIL-verified all 8 skins 64×32, 898 opaque px, alpha-byte-identical
(SHA prefix equal), so `rabbit_model(variant)` differs only by texture
(13 boxes; body/head/ears/tail faces 100% (ears end-faces 80%), dims
HIGH; placements LOW; hind leg 3 boxes/side identities MED/placements
LOW, documented deviation). Doc correction owed (R3-A1, LOW): coverage
is **854/898, 44 px remnant**, not the module doc's 864/34 (10
bounding-corner px at rows 15/20/24) — no geometry affected. Squid =
mantle (12,16,12) + 8 tentacles (2,18,2) ids 20–27 on a radius-4 ring,
base rotation `[0.25, π+θ, 0]`; R3 recount **1208/1208 px exactly** (the
cleanest derivation in I5); pose slots `sin(tick·0.25+slot·π/2)·0.35`,
`body_pitch=clamp(−vel_y·2,−0.4,0.4)`. Bat = **64×64** (833 px, bbox
x0–52 y0–40), 6 boxes (body/head/ears×2/wings×2, no legs); head/body
100%, wing south 42/44 (95.5%), bottom 0/4; union remnant **107 px —
exactly the doc figure**; hang pose `body_pitch=π` vertex-proven (head
span flips below the body pivot), `wing_roll = hanging?0:sin(tick·0.9)·0.8`.
`pig_saddle_parts()` = body-box clone at `layer=2` (geometry equality by
construction; R3: all **106/106 saddle px inside the body unfold** —
emitted, not omitted). `try_shear_item` gates on shears 359 →
`shear()` (sheep-only, unsheared-only); wool-regrow const re-exported
canonically (6000). Sim side: params re-exported from canonical `animals`
(no duplicates), schedulers thin-delegate to the I4 factory (rabbit 11 /
squid 2 / bat 2 at R3 review — rabbit now 12 post-FIXKB, §3.4).

**I6 horse family/wolf/ocelot (R3 §B):** Horse = one geometry from the
`horse_brown` decode for all variants (coats 0..6, donkey/mule/skeleton/
zombie own textures). R3 occupancy spot-checks recount **exactly**
(mane (4,12,4)@(58,4) all 100% except south 0/48; body (20,28,12)@(2,28)
faces 83/76/92/89/95/76%; legs (8,12,8)@(16,34) west 53%/south 73%;
donkey/mule α-diff 276 px, zombie 228, skeleton 1968; all 7 markings/
armor overlays (514/580/399/1296; 1639/1615/1605 px) **0 px outside coat
alpha**). **Markings/armor are `layer=2` clones** (markings: every core
box; armor: body/head/snout — vertex-identical to core, pinned).
**Saddle is state-only:** `horse_model` ignores `saddled`
(`let _ = saddled`), no saddle texture exists on disk, test pins
saddled==unsaddled over a 12-combo sample (universality follows from the
flag being ignored). Horse rows stay **MED / LOW-MED / MED-HIGH with
placements LOW — no part dressed HIGH**; doc correction owed (R3-B1,
LOW): "all 7 coats alpha-identical (4620)" is false for chestnut
(**4627 px, +7 at row 68 cols {2,3,4,51–54}**, outside every unfold, no
emitted part samples them); "18 files" is a recursive count (15+3 armor).
Wolf: collar rect **(28,0) size (7,6,1) `layer=2` `PART_COLLAR` iff
tamed**, R3-verified 26 opaque px inside the unfold (and wild-vs-tame α
diff is exactly those 26 px; wild-vs-angry α diff 0); texture precedence
angry > tamed > wild; sit pose (`body_pitch −0.45`, hind fold −1.9, head
comp +0.45, gait suppressed); tail droop by health labelled LOW — but
play hardcodes `health_frac=1.0` (snapshot carries no health; R4 LIMIT,
§3.8). Ocelot: 4 cat skins α-identical (776 px, one hash); tamed morph
`variant%3` → black/red/siamese; **no-snout omission documented twice**
(muzzle painted on head box; R3 spot-check consistent) + a LOW FR/BR leg
anomaly. Sim helpers PASS: `horse_tame_chance=min(0.85,0.25+0.05a)` (cap
at a=12), draw counts (tame rolls 1 float, morph 1×`next_int_bound(3)`,
`HorseStats::roll` 3 floats speed/jump/health in that order — ranges
[0.7,1.3)/[0.4,1.0)/[15,30), unwired standalone helper flagged in-module
as RECALL), heal tables and armor tiers 418/420/419→1/2/3 exact vs §3.5.
Test-strength nit (R3-B4): seeded tests pin determinism+ranges, not
golden sequences/draw order — code-read verified, integrator note.
**All LOW rows are carried to the Wave-6 screenshot arbiter (§7);
Wave 5 claims plausible models, not pixel parity** (spec §15 R-1/R-5).

### 3.7 Sounds extension (I8-sounds) — R4 PASS (sounds scope)

`sound_name(kind, ev)` extends the Wave-4 mapper to **14 kinds × all
events** incl. the new variants; no audio playback (play consumes the
name for log lines, R4 §A3). The landed table follows spec §11.1: rabbit
`mob.rabbit.{idle,hurt,death}` DIRECT/HIGH (hop has no event ⇒ None) ·
horse `mob.horse.{idle,hit,death}`, Bucked→`mob.horse.angry` (MED),
Tamed→`mob.horse.idle` fallback (MED) · donkey `mob.horse.donkey.*` ·
mule → horse fallbacks (no mule keys exist, MED) · skeleton/zombie
`mob.horse.{skeleton,zombie}.*` · wolf Ambient→`mob.wolf.bark` (MED
fallback), Hurt `mob.wolf.hurt`, Died `mob.wolf.death`, Tamed→
`mob.wolf.whine` (LOW) · ocelot via cat keys (`mob.cat.meow/hitt/hiss`;
the key really is `hitt`, ocelot Died→hiss LOW fallback) · **squid all
`None` HIGH** (zero keys in `sounds.json` — silent in 1.8.9) · bat
`mob.bat.{idle,hurt,death}` · Attack→attacker's Hurt key; Born/GrownUp/
Milked/shear/egg rows fall back or `None` with stated reasons (cow milk ⇒
`mob.cow.say` MED, chicken egg ⇒ `mob.chicken.plop`, sheep shear ⇒
`mob.sheep.shear` — D1 grep of the `animal_sounds.rs` header tables).
R4 execution evidence: **246 keys** in the runtime `sounds.json`, **36
distinct mapped names, all 36 present, 0 missing**; `animal_sounds` 8
tests pass (R4 + T1 bucket). R4's summary rates **B1–B8 PASS, I8 overall
PASS**; the B-section body is inside the truncated tail of the verdict
file (G32) and is not quoted here beyond the summary/execution evidence.

### 3.8 Play integration (I7, Batch C) — R4 PASS-WITH-EXCEPTIONS (minor)

Diff is 18 hunks, all on animal/interact surfaces (R4 §A). **Spawn
(`CASCADE_SPAWN_ANIMALS2=1`, exact-`"1"`):** 8-entry plan (adult rabbit
[5,5], baby rabbit [5,2.5], horse [−5,5], donkey [−2.5,5], wolf [−5,−5],
ocelot [−5,−2.5], squid [2.5,−5], bat [5,−5] — all inside the loaded
centre chunk); variant/markings env clamps (coat ≤6, markings ≤4; minor
R4-1: startup log prints the raw unclamped variant — cosmetic, owed);
**killer bunny** = adult-rabbit variant 7 + `entity.named` only (baby
stays variant 1 unnamed); bat lifted `y_offset=6.0`; squid at surface
with dry-flop caveat in-code; `spawn_with_variant` + tamed/wild scheduler
install + `persistence_required=true`. Born bookkeeping does **not**
double-install (the sim sweep installs the baby scheduler itself; play
only appends the id, deduped); the redundant-but-harmless tamed-scheduler
re-install on `Tamed` for wolf/ocelot is verified benign (horse correctly
gets no swap). **Render:** exhaustive 14-arm `build_animal_mesh` match,
per-kind `(tex_w,tex_h)` from `kind.params()` (horse 128², bat 64², rest
64×32) replacing the hardcoded 64×32, atlas built at **pitch 128**;
horse markings/armor layer-2 overlays from render-state fields, saddle
state-only; wolf texture precedence + collar iff tamed; ocelot morph by
`variant%3`; pig-saddle overlay iff `saddled`; bat hang via `bat_pose`;
continuous `render_scale` mirrored from sim growth. Documented LIMITs:
wolf `health_frac` hardcoded 1.0 (tail-droop health terms always read
full-health) and `collar_color` snapshot field never consumed (collar
renders its fixed texture, no dye tint) — honest in-code LIMITs.
**Tick:** `tick_with_input` with one frame-snapshot sneak bool feeding
player/tick/interact (per-tick history does not exist in the snapshot
model); pause freeze verified by inspection (tick loop gated on
`!screens_active`, accumulator drained while a screen is open — no
burst on resume); `Died` always logs, other events under
`CASCADE_ANIMALS_LOG`; 120-frame probe gains the additive per-kind suffix.
Minor R4-2: `animal_ids` is pruned only on `Died`, so a born-then-
despawned baby (silent despawn, no `Died`) leaves a stale id — consumers
filter through `animals.get(id)`, impact negligible, strictly unbounded
over a long session (§5/G35). **Interact:** slab ray-AABB `pick_animal`
over continuous baby-scaled effective dims, reach = `gamemode.reach()`
(5.0 Creative / 4.5 Survival), dead-pending skipped; the press-edge pick
runs **before place/eat and fires regardless of outcome** (even
`NotApplicable` on squid/bat/dead consumes the press and places nothing —
as spec'd §10.3); **consume rules:** decrement iff outcome consumes &&
no `CASCADE_TEMPT_ITEM` override && selected slot id matches && count>0
(depleted slot reads as empty hand — drives sit-toggle/horse attempts);
`Milked` never consumes (bucket net-unchanged, `gives=325(milk_bucket)`
logged); `Sheared` logs `gives=35(wool) dropped`; eating is never
double-driven on a pick frame (`animal_pick_now.is_none()` gate +
cancel-eating in the interact branch — one decrement path per frame).
Env-off: empty world, no events, pick always None; the one
non-bit-identical startup artefact is the spec-mandated pitch-128
atlas build/upload, exactly as in Wave 4 (R4 §A3). R4 §A5 (summary):
horse/donkey tame **PASS live** in I7's own capture audit; wolf-tame live
**LIMIT honest** (not demonstrated) — contrast T2's independent runs
(§3.10), where the wolf was never framed at all.

### 3.9 Test-count reconciliation (T1) — 693 → 785 as-executed; 803 post-drift

See §4 for the full table. Headline: T1 stage 2 (start snapshot, no
`animals_wave5.rs` yet) = **785 passed, 0 failed** = 321 unchanged others
+ render 98 (R1) + sim 229 (221 lib + 8 Wave-4 integration; R2's 227 + 2
post-R2 killer tests) + game 137 (R4) — exact match to the
expected-from-R-files total, **zero lost** vs the 693 Wave-4 floor
(+92 net). The R2-C1 file `tests/animals_wave5.rs` (18 tests) landed
**after** T1 stage 8; T1's labelled supplementary reruns give sim **247**
(= 221+8+18) both rounds, i.e. workspace-equivalent **803**, with fmt
PASS and sim clippy PASS on the author's lint-fixed version (one
`if_same_then_else` at `animals_wave5.rs:107` fixed 09:11:42; first-round
FAIL recorded, not hidden). T2 independently confirms 247 (§3.10).
**The full-workspace gate re-run on the settled tree confirming 803 is
owed to the Verifier (§4/G36)** — this log does not claim it.

### 3.10 T2: Batch-C 18/18 + live verdicts — PARTIAL-PASS live

**Headless (`crates/mc189-sim/tests/animals_wave5.rs`, 18 tests, real
bridge + production `species_scheduler`, persistence installed): all PASS**
with measured margins (T2 Part 1). Representative evidence: rabbit hop —
191/197 airborne ticks, 21 landings, apex +0.83, net 3.86/6.74 blocks over
600t (seeds 42/1234), grounded y=64.0 between hops; panic-flee ≥3 blocks
inside the 30-tick window (3.0→≥6.0); pen ahead-blocked turn-away (grounded
tick, xz exactly 0, contained 600t); squid rise 232 / sink 346 ticks
(post-drag vel_y +0.044/−0.068), feet band [64.000, 70.720] (amplitude
6.72 > 0.8), head max 71.67 < surface 80 (never surface-pinned; net sink
bias noted), dry settle exactly unchanged 60t; bat hang tick-1 snap to
69.1 (70−0.9) vel 0, 50t invariant, provoked flight 5.388 blocks/30t never
below floor 64, ≥100t gate holds, re-hang at flight tick 118; wolf prey
(first `Attack{4.0}` tick 15, min dist 1.876, sheep `Died` at tick 50);
wolf tame seed 2024 = exactly 3 bones (fail/fail/success, replicated
stream), sit-freeze 100t at ~10 blocks, unsit closes to 2.80 in 24t,
re-sit at 50 blocks teleports never; teleport boundary exact (32.0 no-op,
+40 same-tick ≤2.9, y=player y); ocelot flee tick-1 vel exactly 0.38 away
(4.0→4.38, out of <6 by 15t), fish-without-sneak identical flee,
sneak+fish tempt band 1.90 ∈ (1.4,2.0] in 27t; ocelot tame seed 777 =
`Disturbed` (no draw) then 2 rolls, morph variant 2 replicated; pig
breeding (`FedLove`×2 love 600 → `Born` at exact midpoint tick 1,
`parent_id`, growth 24000, eff height 0.45→0.675 at 12000→adult 0.9,
parents love 0/cooldown 6000, re-feed `None`); live-parent follow
(successor to R2 C1's second half — first-tick xz speed exactly 1.25 vs
Wave-4 inert 0.22, ≤3.5 within 30t; the Wave-4 `follow_parent_inert` test
in `tests/animals.rs` is untouched per T2's write scope, integrator to
accept #13 as successor or edit it — §5/G35); **killer bunny**: production
scheduler 9× `Attack{None,1.0}` (first tick 33, chases 10 blocks to melee,
own health stays 3.0) with variant-6-named and variant-7-unnamed controls
zero attacks in 200t each; horse seed 6 = 4 attempts (3× `Bucked` with
attempts 1/2/3, then success, attempts reset; saddle pre-tame `None`/
post-tame `Saddled`, armor 418→1/419→3/420→2; skeleton-horse control all
`NotApplicable`); horse graze pitch 0.85 at tick 257 (seed 42); foal draws
seed 99 (variant 4 = `next_int_bound(7)`, markings 1 = `next_int_bound(4)`,
newborn height 0.8 — R2 O4 closed); two-seed (42/777) determinism
bit-identical over rabbit/horse/bat/ocelot 600t (wolf deliberately absent:
its prey aggro legitimately kills the rabbit in-fixture — prey chase is
the #6 scenario). Full sim suite 221+8+18 = **247 passed**; clippy
`--all-targets` clean; package fmt clean (one in-file lint fixed during
development, final clean).

**Live (real X display `:0`, own pid-resolved windows only, release binary,
3 runs ~10,000 animal ticks, zero `event/died/interact` lines; two
pre-existing user/integrator instances 50795/202963 never touched):**
verdict **PARTIAL-PASS** — **rabbit PASS** (brown adult + white baby
airborne mid-hop in profile, inter-frame movement), **bat flight PASS**
(two wing poses frames apart), herd probe-log PASS (`n=8`, per-kind counts
to tick 3465), **squid PARTIAL/dry-LIMIT** (dry-stranded blob located in
sweeps, no close-up; swim evidence is the headless pool),
horse/donkey **PARTIAL** (horse-family presence at frame edge only; coat/
markings not identifiable; R4 §A5 separately credits I7's own captures with
horse/donkey tame PASS live — different runs, both recorded),
**wolf NOT VERIFIED live** (never visually located on the seed-7 ridge
maze, so the prepared bone-RMB attempt was never aimed — zero interact
lines; headless seeded tame/sit/follow/teleport exact), **ocelot NOT
VERIFIED live**, **bat hanging NOT VERIFIED live by construction**
(showcase spawns +6 in open sky; hang proven headless). **Panic/graze live
remain unverified** (no live hurt/graze frame exists; both headless-proven
above). T2 also flags, honestly and outside its scope: no wolf predation
in ~10k live ticks on steep seed-7 terrain (possible multi-block ridge
stall vs rabbit panic 0.45 > wolf attack 0.30 — terrain-pathing question,
not a headless-logic failure).

### 3.11 PERF1: blocked certification + oracle exactness (RD3 + RD6)

**Verdict: BLOCKED-BY-COMPETITOR — NOT-CERTIFIED** (`wave-05-perf1.md`
§1.4/§7, third consecutive blocked certification, now with two
competitors). Poll conditions are in §1.1. No certifying run was made;
debug walk **not run** (competitor present + diagnostic load-during
3.04 ≥3); G5 legacy not evaluated. Four blocked-branch runs, all
`VERDICT: INCONCLUSIVE-contended` (exit 2) verbatim, competitors
50795+202963 before/during/after, own-window activation by
single-new-winid elimination against `0x5e00003` (disclosed honestly —
no PASS rests on it):

- **RD=3 diagnostic walk 90 s** (pin verified by `settings loaded` line +
  `loaded=49` settles; load-before 0.95 ✓ — the only clean load gate met
  anywhere — during-max 3.04 ✗): raw G1 FAIL (worst 96.5 ms, w4/w7), G2
  FAIL (138 hitches), G3 UNKNOWN-LOAD — labelled diagnostic only.
- **RD=3 idle control 60 s** (no animals): raw G1 PASS (69.3 ms), G2 FAIL
  (23), G3 PASS (idle worst 79.8 ms, 0/10 >90) — gate INCONCLUSIVE.
- **RD=3 animals idle 60 s** (`ANIMALS2`, 8→6 animals: the wolf killed
  both rabbits before the first probe; 17 `cascade-animals:` lines):
  raw G1/G2 FAIL, G3 HOST-ANOMALY (idle worst 116.0 ms at load<3) — gate
  INCONCLUSIVE (competitors + load-before 2.50).
- **Radius-6 default idle 60 s** (pin restored to the exact prior absent
  state first): raw G1/G2 FAIL, G3 PASS — gate INCONCLUSIVE; purpose was
  the settle spot-check, which it satisfies exactly.

**Oracle exactness (the session's clean result):** RD=3 walk settles all
five centres **exactly** (`142/49/369012/142`, `205/56/326624/168`,
`445/63/303104/194`, `742/88/276472/277`, `967/109/282072/345`); both RD=3
idles reproduce the spawn row `142/49/369012/142`; default settings
reproduce radius-6 **`at_frame=502 loaded=169 vertices_desired=1137728
jobs_total=502` exactly** (vs PERF1/PERF2-W4). G6 at r=3: 6408.4 ms vs the
5076–5255 band (+21.9% over the top) — explained by triple rendering
(own median FPS 24.65), not certifying. Startup residuals 0.097–0.146 s.
**Animal delta (contended pair only):** idle FPS median excl. w1
25.10 → 24.75 (**Δ −0.35, −1.4%**; mean −1.5%), settle byte-identical
±animals — no >5% regression visible, no clean cost proven; **hitch
attribution to animal tick/mesh INCONCLUSIVE** (no µs probe in-tree;
`_animal_mesh_stats` discarded at `play.rs:3161`; both runs
hitch-saturated). A clean 0-vs-8 competitor-free pair remains outstanding
(§5/G29). PERF1 also records the runbook discrepancy this log
grep-verifies independently: §8.2 G4 is still the old unparameterized
wording — the parameterization is I8's §11.2 task, not yet landed (G30).

### 3.12 Carried Wave-4 exceptions (still owed at log time)

From `wave-04-log.md` §1/§5 and `wave-05-spec.md` §1.6/§15 R-7:
(1) **Bound certification** — Wave-4 BLOCKED-EXCEPTION (competitor 50795)
is now re-blocked in Wave 5 with **two** competitors (50795 carried +
202963 new); the RD=3/r=6 settle oracles are exact on the Wave-5 tree
(§3.11) but **no certifying RD-pinned walk, debug walk, or bare/legacy
(G5) certification exists** — competitor-free windows owed (G29).
(2) **Runbook §8.2 G4 parameterization** — Wave-5-I8's first docs task
(spec §11.2); grep-verified **still old text** at log time (G30).
(3) **§15.3 live partial** — Wave-4 tempt PARTIAL and baby/graze visuals +
live panic NOT VERIFIED: Wave 5 closes baby-rabbit visuals live and
proves panic/graze headless, but **live panic and live graze frames are
still unverified**, and live tempt-follow/interact frames were not
obtained in T2's runs (zero interact lines) (G33). (4) **Bare certifying
reruns** (debug-profile certification + legacy G5) remain owed wherever
the Wave-3/4 logs carried them — PERF1-W5 ran neither (§3.11/G29).

### 3.13 Duplicate `SpeciesParams` dedupe — DONE by integrator (note)

Wave 4 carried value-pinned duplicate `*_PARAMS` consts in
`animal_pig_sheep.rs`/`animal_cow_chicken.rs` (spec §1.1). At log time
those files **re-export the canonical consts** instead of duplicating
them — D1 grep-verified `pub use crate::animals::{PIG_PARAMS,
SHEEP_PARAMS}` (`animal_pig_sheep.rs:43`), `{CHICKEN_PARAMS, COW_PARAMS}`
(`animal_cow_chicken.rs:46`), `{BAT_PARAMS, RABBIT_PARAMS, SQUID_PARAMS}`
(`animal_rabbit_squid_bat.rs:23`), and the horse/wolf/ocelot set
(`animal_horse_wolf_ocelot.rs:32-44`) — single-home per F8, with
value-equality tests retained at the re-export sites. Per the integrator
brief this dedupe was **done by the integrator**; D1 records the
grep-verified end state and attributes the change as brief-supplied.

## 4. Test counts (T1-sourced; PERF2/Verifier recount PENDING)

D1 ran **no cargo** (brief). Counts below are T1's executed stages plus
R-file scoped runs and T2's in-file runs. **No settled-tree workspace
total is claimed as gate-proven:** T1's as-executed figure (785) predates
`tests/animals_wave5.rs`; the 803 figure is T1's labelled post-drift
expectation corroborated for sim by T2's 247, pending **PERF2/Verifier
recount on the settled tree** (G36).

| Scope | Count | Evidence status |
|---|---:|---|
| Workspace (16 crates), T1 stage 2 on start snapshot | **785 passed, 0 failed**, 6 ignored (104 s) | T1 executed (`wave-05-t1.md` §2): 693 → 785 exact vs expected-from-R-files; zero lost, every crate ≥ Wave-4, changed crates strictly up. Example tests (stage 3: `golden_hash` 13 + `golden_capture` 10) are outside the 785, as before. |
| `mc189-render` | **98** (Wave-4: 68, **+30**) | R1 live full run: atlas 14 + glow 7 + mesher 11 + model 24 + cow_chicken 8 + horse_wolf_ocelot 10 + pig_sheep 7 + rabbit_squid_bat 9 + lib 8. `atlas` filter: **17** passed (brief expected 16; +1 I5 cross-check). R3 subtotal agrees (9 I5 + 10 I6). |
| `mc189-sim` | **229 as-executed** (Wave-4: 177, **+52**) = 221 lib + 8 `tests/animals.rs` | R2 live run at review time: 219 lib + 8 = 227; **+2 killer-bunny `animal_goals` tests landed post-R2** (T1 §2.1 — HopMove index 7→8 corroborates the row amendment) → 221 lib (animals 25 + goals 52 + sounds 8 + pig_sheep 4 + cow_chicken 5 + rabbit_squid_bat 4 + horse_wolf_ocelot 5; non-animal 118 unchanged). R4 corroborates 221 (213 filtered + 8 sounds). |
| `tests/animals_wave5.rs` (T2, post-drift) | **18** → sim **247**, workspace-equivalent **803** | T1 supplementary rounds `02b`/`02c`: 221+8+18 = 247 PASS both times; T2 full sim run agrees (247). **UNVERIFIED as a workspace gate figure** until the Verifier re-runs on the settled tree (G36). |
| `mc189-game` | **137** (Wave-4: 127, **+10**, all in `play`) | R4 executed (`animal` filter 9 passed / 128 filtered); T1 stage-2 log agrees (play 47 + hand 15 + voxel 26 + screens_ui 16 + hud 12 + main 12 + panorama 6+3). The 10 added `play` test fns are enumerated in T1 §2 (diff-verified additive). |
| All other crates (13) | **321, unchanged** | T1 per-crate table (§2): core 9, java-math 9, nbt 4, world 18, worldgen 64, protocol47 38, assets 30, launcher 53, gui 29, anvil 12, registry 8, testutil 20, audio 27. Ignored accounting (6) identical to Wave 4. |
| **Workspace settled expectation** | **803** = 693 + 92 (as-executed Wave-5) + 18 (Batch-C) | **PENDING Verifier recount** — T1 did not re-run the full workspace post-drift (file still moving during round 1); required action: gate re-run stages 1/2/4 (or `gate.sh`) on the settled, committed tree confirming sim 247 / workspace 803. |
| Clippy `-D warnings` | **Clean** (start snapshot, workspace `--all-targets`) | T1 stage 4 (zero warnings; Wave-4 failures in `seed_compare` gone) + R1/R2/R3/R4 crate-scoped cleans. Post-drift: first sim clippy FAIL (1 lint in the just-landed test file), fixed by its author, second-round PASS (`01c/02c/04c`). No crate-level allows in render/sim/game; `model.rs` allows are the two pre-existing single-item justifications (R1/T1). |
| Fmt / build / goldens / smokes / Python | **All PASS** (T1 stages 1,5,6,7,8) | fmt empty log; workspace build 0 (game recompiled); `golden_hash` spot exact; `golden_capture` 11/11 byte-identical; launcher smoke ok; game help/version 0, `--bogus` 2, `--play --gamemode bogus` 2 with targeted message; Python 6-file compile + `stream_classify` 20/20. |

Reviewer cargo discipline (all runs): `CARGO_BUILD_JOBS=2`, `-j 2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`, rustc/cargo 1.99.1
(T1 header; R1–R4 headers agree). **PERF2 and Verifier recounts are
PENDING** — no perf2/verifier files in-tree at log time (G28/G36).

## 5. Remaining / known items at log time

| # | Item | Owner | Evidence / status |
|---|---|---|---|
| 1 | **PERF2 owed.** Entity mesh verts (horse w/ overlays) + µs/entity, atlas build time at pitch 128, sim tick µs at 14 animals, settled FPS 0-vs-showcase clean pair; >5% regression explained/reverted (spec §12). PERF1's contended delta (−1.4%) is not a substitute. | **PERF2** | No `wave-05-perf2.md` in-tree. GAP G28. |
| 2 | **D2 owed.** TODO/KD final per spec §12: item-meta deferred (dye cycle, milk meta, wool colour), thrown-egg hatch, horse ride Wave 39+, baby linear scale, wolf teleport-32 candidate, squid dry suffocation, fullbright entities, model LOW rows → W6; plus R2/R3/R4 tickets below as KD-or-fix decisions. | **D2** | No D2 artifact in-tree. GAP G28. |
| 3 | **Safety + Verifier owed.** Safety: `check_public_tree.py --history`, no-assets-in-diff, F2 audit. Verifier: `scripts/gate.sh` default **and** `--release` on the settled committed tree, stage tables verbatim → go/no-go, incl. the 803 recount (§4). Integrator independent rebuild (plan gate #5); no self-certification. | **Safety / Verifier** / integrator | Neither file in-tree; banner stays IN PROGRESS (§1). GAP G28/G36. |
| 4 | **Bound certification blocked-by-competitor (carried Wave-4 exception).** Close/avoid competitor pids 50795 **and** 202963 (owners' windows — auditors may not touch them), poll to competitor-free + load1<2, RD=3 pin (§3.11 method), one certifying 90 s release walk + classifier PASS, RD=3 idle control, clean 0-vs-8-animal pair; restore pin (absent→absent). Oracles already exact on this tree — certification is host-condition-blocked, not code-blocked. | Integrator / window owners → **PERF** rerun | PERF1 §1.4/§7. GAP G29. |
| 5 | **Bare/debug + legacy certifying reruns owed.** Debug walk 180 s (D1/D2) was not run (load-during 3.04 ≥3 + competitors); G5 legacy straight-cross not evaluated in W5. Same competitor-free window as #4. | **PERF** rerun | PERF1 §6. GAP G29. |
| 6 | **Runbook G4 parameterization owed (W5-I8 §11.2 — NOT landed).** Parameterize the settle oracle by `r = min(clamp(render_distance,2,32),6)`: r=3 table (49 chunks, `vertices_desired=369012`, historical rows labelled r=3), r=6 settle (169, `1137728`), pin-RD3 certification rule (cross-radius comparison invalid ⇒ INCONCLUSIVE). **Verified by D1 grep at log time:** `wave-02-fps-runbook.md:531-533` still reads "G4 settle oracle unchanged (…)" with no radius formula and no `1137728` row; §9 table still headed by the 49/369012 example (`:580`). Matches PERF1 §0's note. Classifier encodes G1–G3/D1–D2 only — state that in the edit, no code change. | **I8** (docs) / integrator | Spec §11.2. GAP G30. |
| 7 | **`wave-05-animals.md` owed (I8-doc).** Reference transcribing landed I3/I5/I6 tables (spawn ids, AABBs, health, parts+dims+confidence, textures, foods/heal/tame, breeding numbers, sounds, env hooks incl. `CASCADE_SPAWN_ANIMALS2`, per-species live-capture checklist, KD list); disagreement with code = R4 finding (spec §11.3). | **I8** / integrator | **Absent** — directory listing verified by D1 (no `wave-05-animals.md`). GAP G31. |
| 8 | **R4 verdict file truncated in-tree.** `wave-05-r4.md` ends mid-sentence inside §A4 ("this sequencing lives in `e" + literal `...[truncated 7518 chars]`); the §A5 body and §B1–B8 bodies are not readable on disk. The summary table + execution evidence (§A1–A4 bodies are present) support the PASS-WITH-EXCEPTIONS headline, but A5/B detail cannot be audited from the file as-is. | **R4** / integrator (re-land complete file) | D1 read + `wc`/tail check (289 lines, 16212 B). GAP G32. |
| 9 | **Wolf live tame owed.** Land a tame/sit/collar live frame: T2 never located the wolf on seed 7 (zero interact lines); R4 §A5 credits I7's captures with horse/donkey tame PASS but wolf-tame only as honest LIMIT. A flat/low-relief seed (or debug-spawn framing) is the obvious retry. Headless seeded tame/sit/follow/teleport are exact (§3.10). Ocelot live + horse-coat close-up ride along on the same retry. | **T2 successor** / integrator | T2 Part 2; R4 summary A5. GAP G33. |
| 10 | **Panic/graze live unverified (carried Wave-4 §15.3 remainder).** Headless panic (T2 #2) and graze pitch (T2 #16, tick 257) PASS through the production bridge; no live hurt→panic or grazing frame exists. Bat-hang live is impossible in the current showcase fixture (open-sky spawn) — a ceiling fixture spawn or headless-only labelling is the decision. | **T2 successor** / integrator | T2 Part 1 #2/#5/#16, Part 2 table. GAP G33. |
| 11 | **Pig void-fall / animals wander off edge.** Brief-supplied observation for this log: animals (pig cited) wander off edges and fall into the void; **Wave-6 natural spawning owns the edge/height guard** (§7) — no W5 goal/bridge edge guard exists beyond the 1-block `ahead_blocked` probe. Recorded as brief-supplied; D1 found no corroborating run in the R/T/PERF files read. | **Wave 6** (spawning) | Integrator brief. GAP G34. |
| 12 | **R2 conditions/decisions owed.** C3: accept bat floor-clamp omission as KD (collision-bounded descent) or add `floor_dist` probe. C4 accept/document: O1 ocelot-retaliation extension, O2 tempt-close `Attack{None}` wart, O3 attacker-position/dead-pending ambiguity (spec R-3), O5 food-`Bucked` consume convention, O6 HopMove expiry-tick vertical launch. C1 successor: accept T2 #13 as the live-parent scenario or edit `tests/animals.rs` `follow_parent_inert` → live-parent (integrator). C2 adequacy: formal R2 re-review of the FIXKB amendment is not in-tree (T2 #14 + R4 A1 are the evidence). | Integrator (+ R2 re-review) | `wave-05-r2.md` conditions; T2 note on #13. GAP G35. |
| 13 | **R3 doc corrections owed (LOW, no geometry impact).** Rabbit coverage 864/34 → **854/44** (`model_rabbit_squid_bat.rs` doc); horse "all 7 coats alpha-identical (4620)" → chestnut caveat (**4627, +7 px row 68**); "18 files" recursive-count wording nit. Plus R3-B4 seeded-test strength note (pin golden draw sequences when next touched). | Integrator / I5-I6 owners | `wave-05-r3.md` findings register. GAP G35. |
| 14 | **R4 minors owed.** R4-1: startup log prints raw unclamped `CASCADE_ANIMAL_VARIANT` (cosmetic). R4-2: `animal_ids` stale entries for born-then-despawned babies (prune on despawn or document). Wolf health-frac/`collar_color` LIMITs (§3.8) are documented in-code — KD or wire snapshot health. | Integrator / I7 owner | `wave-05-r4.md` §A1/§A3. GAP G35. |
| 15 | **T2 live-predation observation.** No wolf kills in ~10k seed-7 live ticks vs 50-tick headless kill — likely steep-terrain stall (jump-assist vs multi-block faces) or rabbit panic-speed advantage. Worth a look before any live-predation claim; not a headless-logic failure. | Integrator / Wave-6 spawning-pathing | `wave-05-t2.md` Part 2. |
| 16 | **Duplicate `SpeciesParams` dedupe — DONE (closed, noted here per brief).** Canonical single-home re-exports in all four legacy/new sim files (§3.13). No owner action; recorded so the Wave-4 duplicate pattern is not reintroduced. | Integrator (done) | D1 grep (§3.13). |
| 17 | **Wave-2 closeout addendum still owed (CARRIED G22).** Append to `docs/waves/wave-02-log.md`: banner flip to CLOSED/PASS-WITH-WAIVER ref `a045cfc`, verbatim Wave-2 verdict harvest, unsupplied items `SESSION-ONLY-UNRECOVERABLE` (Wave-4 log §5 #9 carried it unchanged). Outside this file's ONLY-file brief; neither closed nor re-adjudicated by this log. | Wave-3 D1 addendum pass / integrator | `wave-04-log.md` §5 #9, Appendix G22. GAP G22 (carried). |
| 18 | **Model LOW-confidence parts → Wave-6 screenshot arbiter.** Rabbit placements + hind-leg identities (+44 remnant px), bat wing remnant (107 px), horse body/neck/mane placements + chestnut row-68 px, wolf tail-droop-by-health (LOW), ocelot snout absence + leg anomaly; plus Wave-4 carried cow udder, chicken legs/col-36 line, sheep 2×6 strip + ears, pig snout, horn tilt, baby head-ratio. Wave 5 claims plausible models only, **not pixel parity**. | **Wave 6** (harness §7) | §3.6 (R3 register); `wave-04-log.md` §5 #11. |

## 6. Decisions log

1. **Single entity atlas at pitch 128 (spec §4, D-a).** 42 sprites →
   43 cells → 7×7 grid → 1024² canvas, one upload. A second atlas would
   need a second texture binding (TEXTURE1 is the lightmap; TEXTURE2 is
   outside the frozen glow-unit contract) and per-species re-upload swaps
   would churn the verified FIXBIND path for zero gain; per-mesh
   `tex_w/tex_h` already handles mixed native sizes (horse 128², bat 64²,
   rest 64×32) with native rects. Oversize stays `Skip`+record (never
   `Error`/`FirstFrame`); soft-skip/`missingno` unchanged. Production
   call-site raise to 128 is I7's (§3.8), implemented.
2. **Layer ≥2 = no-growth overlays (spec §5).** `layer==1` grows
   (+1px/side, W4 wool) on geometry with stored-size UVs; `layer>=2`
   duplicates the core box with identical geometry and stored-size UVs
   (full-Mesh equality pinned). This one rule carries every Wave-5
   overlay: horse markings (every core box) + armor (body/head/snout),
   wolf collar (`PART_COLLAR` at (28,0)), pig saddle (body duplicate).
   Overlay presence is by render state (tamed/saddled/markings/armor).
3. **Horse ride deferred to Wave 39+ (spec §9.3, D-b).** W5 lands tame
   state, bucking feedback (`p=min(0.85,0.25+0.05·attempts)`,
   `Bucked`/`Tamed` events), saddle/armor equip, tempt/breed/heal/graze/
   wander — and **no** mount/passenger/camera/input coupling: the bridge
   mirrors animals into a temp `PlayerBody`, and riding needs the player
   attached with live input, which the Wave-39 mechanics wave owns.
   Skeleton/zombie horses: `NotApplicable` for saddle/armor/tame (KD vs
   vanilla mount-tempter quirks). Mule sterile (`breed_foods: []`).
4. **Horse saddle is state-only (spec §1.3/§9.1).** No `horse_saddle.png`
   exists on disk (18 files in `horse/` recursive incl. armor/); the
   `saddled` flag is consumed (`let _ = saddled`) and emits **no parts** —
   state equip without a visual. Distinct from the pig saddle, whose
   texture exists (106 px, all inside the body unfold) and is emitted as
   a layer-2 overlay iff saddled.
5. **Killer-bunny ctx flag (R2 C2 amendment, landed post-R2).** The
   bridge assigns the player target (rabbit variant 7 + `entity.named`,
   ≤16 blocks); consumption is gated by an additive `ctx.killer_bunny`
   flag + player target driving a dedicated `KillerBunnyAttack` goal at
   scheduler index 2 (rabbit row 11→12, HopMove 7→8). Normal rabbits
   never engage it (pinned both ways + variant/named controls in T2 #14).
   Player damage stays event-only (`Attack{target_id:None}`, no damage
   applied to anyone) — KD, §6.1.5. Formal R2 re-review of the amendment
   is still owed (§5/G35); the claim rests on T1's count/test evidence,
   T2's production-scheduler run, and R4 §A1's wiring audit.
6. **RD-pin certification + radius-parameterized oracle (spec §11.2;
   docs pending).** Effective radius `r = min(clamp(render_distance,2,32),6)`
   (`effective_stream_radius`, `play.rs:519`): r=3 oracle (49 chunks,
   `369012`) is judged **only** on runs with render distance explicitly
   pinned to 3 (full-defaults settings file — a minimal
   `{"render_distance":3}` file is not equivalent); r=6 settle (169,
   `1137728`) only against its own row; cross-radius comparison is invalid
   and labelled INCONCLUSIVE. PERF1-W5 executed exactly this rule and both
   oracles reproduced exactly — but the **runbook edit itself has not
   landed** (grep-verified old G4 text, G30), and certification remains
   blocked on competitor-free windows (G29). The classifier encodes
   G1–G3/D1 only; G4 is hand-checked.
7. **Batch-C file landed by T2 (not I4 at R2 time).** R2 condition C1's
   `tests/animals_wave5.rs` was absent at R2 review (B5 FAIL, evidence-
   only); T2 landed it as its Part-1 deliverable (18 scenarios, one
   `if_same_then_else` lint fixed in-file during development, final
   fmt/clippy/test clean). The `follow_parent_inert` edit half of C1 is
   deferred to the integrator (T2 #13 is the live-parent successor;
   `tests/animals.rs` untouched) — §5 #12.
8. **Single-home species params (F8, dedupe done).** New Wave-5 consts
   live only in `animals.rs`; the Wave-4 duplicate consts in the legacy
   sim files were deduped to canonical re-exports by the integrator
   (§3.13). Value-equality tests retained at re-export sites.
9. **Carried spec decisions (unchanged this wave):** F1–F8 (§1); debug
   spawn hooks only (natural spawning = Wave 6, D-c); milk/wool gives are
   event+log only (D-d — bucket net-unchanged at id 325, wool `gives=35`
   dropped; item entities/inventory = Wave 39+); thrown-egg hatch not
   implemented (`LayEgg` event-only since W4, D-e); temptation/heal/tame
   numbers are frozen *local* deterministic rules (RECALL candidates,
   KD-listed for D2: wolf teleport 32 vs vanilla 48 sketch, horse
   heal/tame curves, prey lists, linearised baby growth, dye cycle).
   Bat floor-clamp omission is a documented deviation pending the C3
   accept-or-fix decision (§3.4), not a silent gap.

## 7. Wave 6 readiness (mooshroom · natural spawning · screenshot arbiter · certification reruns)

Readiness means: Wave 5's gate items close (§1/§5) **without** pulling
Wave-6 scope forward, on the frozen contracts — `can_despawn` RNG
contract (as amended by the documented tamed-no-draw change),
`MOB_TABLE` sizes, `move_entity`, block/entity atlas layouts, `Vertex`/
`Renderer` additive-only growth, single-stream determinism, pitch-128
entity atlas (generic packer; pitch is a call-site choice), layer
semantics (Decision 2), and the `interact()`/event surfaces (I7/I8
exhaustive-match owners updated per new variant).

**Wave 6 (spec §13/plan sketch; next spec decides — not this wave):**

- [ ] **Mooshroom** (96, 0.9×1.3): cow model + `cow/mooshroom.png` +
      mushroom back boxes; shear ⇒ cow + red mushroom 40. (Horse-family
      completion already landed in W5; mooshroom texture exists on disk
      and is correctly excluded from the W5 allowlist.)
- [ ] **Natural spawning:** population caps + `spawn_position_valid` +
      `can_despawn` (already in `entities.rs`); per-species biome/light/Y/
      grass rules (creature light ≥9, bat ≤3 & y≤63, squid water y46–62 per
      the §1.1 inventory notes), chunk-eligibility counting;
      natural-spawn persistence replaces debug `persistence_required=true`.
      **Edge/height guard belongs here:** W5 animals wander off edges
      (pig void-fall, §5/G34) — W6 spawning/placement owns the guard
      (edge rejection at spawn and/or ledge-aware wander rules), plus any
      height rules the fixtures assume.
- [ ] **Screenshot-compare harness** — the arbiter for every LOW row:
      fixed camera per animal (adult+baby × 4 yaw angles), independent
      tiny rasteriser fed the same part tables (no Mojang binaries), diff
      threshold + human-reviewed live shots; fix part tables until pass.
      Carried LOW list (§5 #18): W5 rabbit placements/hind-leg identities
      + 44 remnant px, bat wing remnant, **horse geometry** (body/neck/
      mane placements, chestnut row-68 px — the wave's biggest unknown,
      spec §15 R-1), wolf tail-droop-by-health, ocelot snout absence +
      leg anomaly; W4 cow udder, chicken legs/col-36 line, sheep 2×6
      strip + ears, pig snout, horn tilt, baby head-ratio ×1.35.
      W5 claims plausible models only until this arbiter passes.
- [ ] **Polish carried from W5:** sheep wool colours by metadata;
      hurt-flash curve; death poof with particles; baby grow-up already
      live in W5 (continuous scale) — tune against the arbiter. Chicken
      jockey explicitly **excluded** (needs hostile + passenger
      mechanics, Wave 39+).

**Certification reruns owed before/with Wave 6 (all unchecked at log
time):** competitor-free window (50795 + 202963 closed by their owners) →
RD=3-pinned certifying release walk + classifier PASS (CERTIFIED only on
a certifying-condition PASS), RD=3 idle control, debug walk 180 s if
load stays <3 (D1/D2), radius-6 spot-check, clean 0-vs-8-animal pair;
runbook §8.2 G4 parameterization landed **first** (G30) so the reruns
judge against in-tree text; a µs/entity probe if hitch attribution is
wanted (PERF1: stats currently discarded at `play.rs:3161`).

**Still required before Wave 6 opens (all unchecked at log time):**
PERF2/D2/Safety/Verifier landed (§5 #1–3) with `gate.sh` default+release
exit 0 on the settled tree and the 803 recount confirmed (G36); I8
`wave-05-animals.md` + runbook §11.2 landed (G30/G31); R4 verdict file
re-landed complete (G32); R2 C3 decision + C4 accept/document recorded,
R3 doc corrections applied, R4 minors ticketed (G35); live wolf-tame /
ocelot / horse-coat / panic / graze frames captured on a workable seed
or formally transferred (G33); integrator independent rebuild + tally
(incl. FIXKB) + countersign. Wave-2 addendum (G22) remains owed docs
debt in parallel.

Already in place (reviewer-verified unless noted): pitch-128 atlas, 42
sprites, blocks bit-identical (I1/R1); model core + 10 new species
tables with derivation gates (I2/I5/I6, R1/R3); sim bridge II + goals II
with RNG contract intact as amended (I3/I4/FIXKB, R2/T1/T2); breeding +
`interact()` precedence (I3, R2); sounds mapper extended + verified
against `sounds.json` (I8-sounds, R4 summary); `play.rs` showcase II +
pick/interact with consume rules (I7, R4); Batch-C 18/18 headless (T2);
RD3+RD6 oracles exact on this tree (PERF1) — certification itself OPEN.

## Appendix — evidence snapshot (2026-12-15, D1 read-only checks)

- Docs read in full: `docs/waves/wave-05-spec.md`, `wave-05-r1.md`,
  `wave-05-r2.md`, `wave-05-r3.md`, `wave-05-r4.md` (289 lines on disk;
  see G32), `wave-05-t1.md`, `wave-05-t2.md`, `wave-05-perf1.md`,
  `wave-04-log.md` (template + G24–G27/G22 carry), `docs/PROGRESS.md`
  (19 lines), and `wave-02-fps-runbook.md` §8.2 (read `:505-594` + grep).
  Scoped greps by D1: runbook G4/radius text (old wording confirmed,
  `:531`); `animal_goals.rs` killer-row amendment
  (`Rabbit goal count 11 -> 12`, index-2 test); `animal_sounds.rs`
  header tables; `*_PARAMS` canonical re-exports in the four sim files.
  Directory listing of `docs/waves/` verified: **no** `wave-05-animals.md`,
  `wave-05-perf2.md`, `wave-05-safety.md`, `wave-05-verifier.md`, D2, or
  FIXKB report files in-tree at log time. No cargo run, no live game run,
  no code edit, no commit by D1; the only file written is this log.
- Evidence gaps found by D1 (Wave-2 G6–G14, Wave-3 G15–G23, Wave-4
  G24–G27 stand as recorded in their logs; G22 carried at §5 #17):
  - **G28** — No PERF2, D2, Safety, or Verifier files in-tree; exit items
    1/4 (§1) unsigned. Verifier's settled-tree recount (803?) is the
    first outstanding gate step (§4).
  - **G29** — Restated bound **NOT-CERTIFIED**: PERF1 blocked by
    competitors 50795+202963 at all 25 polls (483 s); no certifying
    release walk, debug walk, bare/legacy (G5), or clean animal pair
    exists. Oracles exact (RD3 five-centre + spawn rows; RD6
    502/169/1137728/502) — host-condition block, third consecutive wave.
  - **G30** — Runbook §8.2 G4 radius-parameterization (spec §11.2) **not
    landed**: grep shows `:531-533` still "G4 settle oracle unchanged…",
    no `r = min(clamp(…))` formula, no r=6/1137728 row. PERF1 applied the
    §11.2 rule from the spec brief, not from in-tree runbook text — the
    edit is owed before certification reruns judge against it.
  - **G31** — `docs/waves/wave-05-animals.md` (I8-doc, spec §11.3) absent
    from the tree; the landed I3/I5/I6 tables have no reference-doc
    transcription to re-diff (R4's doc-consistency check has no file to
    check).
  - **G32** — `wave-05-r4.md` truncates mid-§A4 on disk (literal
    `...[truncated 7518 chars]` tail): §A5 and §B bodies missing. Headline
    verdicts survive in the summary table + execution evidence; detail
    beyond §A4 is asserted here only at summary level (§3.7/§3.8).
  - **G33** — Live evidence incomplete: wolf tame, ocelot, horse-coat
    close-up, bat hang (by fixture construction), and live panic/graze
    frames NOT VERIFIED (seed-7 ridge dispersion/occlusion; zero interact
    lines in T2's runs). All behaviours headless-proven (§3.10); live
    retries owed on a workable seed/fixture.
  - **G34** — Pig void-fall / wander-off-edge: brief-supplied only; no
    corroborating run in the R/T/PERF files D1 read. Assigned to Wave-6
    spawning's edge/height guard (§7); not a W5 goal/bridge claim either
    way.
  - **G35** — Open reviewer decisions/tickets: R2 C3 (bat floor clamp
    accept-or-fix) + C4/O1–O6 accept/document + C1 successor edit +
    C2 formal re-review; R3-A1/B1 doc corrections + B4 test-strength
    nit; R4-1 log-line cosmetic + R4-2 stale `animal_ids`. None are
    hidden defects — each is documented in its verdict file (§5 #12–14).
  - **G36** — Settled-tree test total (803) is **UNVERIFIED as a gate
    figure**: T1 as-executed 785 (start snapshot) + post-drift
    supplementary sim 247 (both rounds) + T2's independent 247. Full
    `gate.sh` (default + `--release`) on the settled, committed tree is
    the Verifier's owed recount.
  None of these were filled by invention; each is assigned an owner in
  §2/§5/§7, and anything D1 could not verify from files is flagged
  above — chiefly the R4 tail (G32), the live frames (G33), the void-fall
  observation (G34, brief-only), and the settled-tree recount (G36).
