# Wave 6 (Animals III) — Log

- **Wave:** 6 of 100. Scope per `docs/PLAN_100_WAVES.md:57-66` as quoted in
  the spec header: Waves 4–6 = ALL 1.8.9 animals; **Wave 6 = mooshroom +
  variants polish, natural spawning, screenshot-compare** (`wave-06-spec.md`
  header). Prior: `wave-04-spec.md` §§12–13, `wave-05-spec.md` header/§14,
  `wave-05-log.md` §5/§7, KD#20/#24/#27/#28 (spec header).
- **INTEGRATOR GATE SIGNATURE (2026-12-15): Wave 6 gate = PASS-WITH-EXCEPTIONS.**
  Both gates exit 0 live (Verifier, `wave-06-verifier.md`); 849 tests zero-lost.
  Bound/bare cert BLOCKED-EXCEPTION (50795+202963 at every PERF poll; RD3 oracle
  exact both auditors) — owed competitor-free reruns carried to Wave 7.
  §14.3 live PARTIAL-PASS (natural spawn log/probe PASS; pose set PASS via delay
  runner — in-tree delay fix + compare_animals scene-bg/F1 fixes + horse
  WRONG-EXTENT model fix owed). Not a clean PASS; no §5 certification claimed.
- **INTEGRATOR GATE SIGNATURE: none at log time.** `docs/PROGRESS.md`
  (read by D1) still carries Wave 5 as its latest wave row
  (PASS-WITH-EXCEPTIONS, 803 tests, bound/bare cert BLOCKED-BY-COMPETITOR,
  RD3/RD6 oracles exact) and a cumulative **118 / 2100** launched tally
  (`PROGRESS.md:4`); no Wave-6 gate row exists. The Wave-5 integrator
  signature stands as recorded in `wave-05-log.md` (PASS-WITH-EXCEPTIONS;
  bound cert BLOCKED-EXCEPTION with reruns carried to Wave 6; live §14.3
  PARTIAL-PASS) — not re-adjudicated here.
- **Spec:** `docs/waves/wave-06-spec.md` (S1, §§1–15; frozen cross-agent
  types §3, exit gate §14). I7 (`play.rs`) is Batch C serialized — starts
  only after Batch-A render+sim land and the integrator confirms no
  in-flight `play.rs` work (spec header). No agent commits; no parallel
  cargo; `CARGO_BUILD_JOBS<=2`, `TMPDIR=/home/ltsber/.cache/mc189-tmp`,
  `--offline`; concurrency cap ~6 (spec header).
- **Review base cited by R1/R2:** HEAD `1bdca80` (Wave-6 spec commit) +
  uncommitted Wave-6 tree (`wave-06-r1.md:5-6`, `wave-06-r2.md`
  scope header). D1 performed no git audit in this pass; commit state of
  the Wave-6 tree at log time is **not claimed** here.
- **Log date:** 2026-12-15 · **Author:** Docs Agent D1 (Wave 6)
- **Status at log time: IN PROGRESS — exit gate NOT met/written as passed.**
  R1 PASS (I1+I2); R2 PASS (I3+I4, cross-batch note); R3 PASS (I5+I6);
  **R4 / T1 / T2 / PERF1 / PERF2 / D2 / Safety / Verifier are PENDING**
  (no verdict files in-tree at D1's directory check, §2/Appendix).
  **I7 is finishing at write time:** D1 grep-verifies its Wave-6 surfaces
  are now present in `play.rs` (`CASCADE_SPAWN_ANIMALS3` at `:2356` +
  showcase call `:2453-2455`, `CASCADE_NATURAL_SPAWN` + director at
  `:2359`/`:2551`, `CASCADE_POSE_SHOT`/`pose_override` at `:2362`/`:1359`,
  `SpawnWorld` adapter at `:1164-1181`) — but no R4 verdict, no game-crate
  test run, and no live capture exists yet, so I7 is recorded as
  **landed-in-tree, UNVERIFIED** (§1.1/G38), not done-and-passed.
  I4's Batch-C integration file `tests/animals_wave6.rs` is **absent**
  at D1's directory check (G39); the successor edit inside
  `tests/animals.rs` is landed (R2 §B6). The banner stays **IN PROGRESS
  until the Verifier** runs the full gate on the settled tree (spec §14).

## How to read evidence in this log

| Tag | Meaning |
|---|---|
| `IN-TREE VERIFIED` | D1 read the named file in this pass (`wave-06-spec.md`, `wave-06-r1/r2/r3.md`, `wave-05-log.md`, `docs/PROGRESS.md`, the `docs/waves/` and `crates/mc189-sim/tests/` directory listings, `wave-02-log.md` head, `wave-02-fps-runbook.md` §8.2) and ran scoped greps of `play.rs`, `animal_sounds.rs`, `model_rabbit_squid_bat.rs`, `model_horse_wolf_ocelot.rs`, `model_cow_chicken.rs`, `tools/pose_shot.py`, `tools/compare_animals.py`, `wave-06-animals.md`. No cargo, no python run, no live game run was performed by D1 (brief: docs only, no cargo). |
| `AGENT-REPORTED` | Reported by the named reviewer/agent in its in-tree verdict file (R1–R3), or in the I8-authored `wave-06-animals.md` (harness self-tests, §3.9). Not independently re-run by D1. |
| `UNVERIFIED` | No authoritative in-tree re-run yet. All Wave-6 test totals are UNVERIFIED as gate figures (§4): no T1 recount exists, the game crate has no Wave-6 run in-tree, and no workspace total is claimed. |
| `PENDING` | Agent still running / verdict not yet in-tree at log time (R4, T1, T2, PERF1, PERF2, D2, Safety, Verifier; I7 verification; I4 Batch-C file). |
| `GAP Gn` | Evidence expected on disk was not found / not present in the sources read at log time. Numbering continues from Wave 5 (**G28–G36**, `wave-05-log.md` Appendix): Wave-6 gaps start at **G37** (§5/Appendix). Wave-2 gap **G22** (closeout addendum) is **carried, still owed** — D1 re-read `wave-02-log.md` head this pass and its banner is still IN PROGRESS (§5/G43). |

## 1. Goal and exit gate

**Goal (spec header, §§4–11):** finish the animals trilogy — mooshroom
(15th kind) on the frozen Wave-4/5 framework, an env-gated natural-spawn
director with its own RNG stream, live `play.rs` wiring
(repeatable shear/stew gives, natural spawn + loaded-chunk walk bounds,
pose-shot mode) — and build the screenshot-compare arbiter that adjudicates
every carried LOW model row with evidence, fixing only parts the
harness/extents prove wrong. Frozen decisions (spec header): **(D-a)**
natural spawning env-gated OFF by default (`CASCADE_NATURAL_SPAWN=1`);
**(D-b)** mooshroom shearing keeps it a mooshroom (MED, overrides the W4
§13 sketch, §15 R-1); **(D-c)** the screenshot arbiter is coarse by design
(silhouette aspect + palette, never pixel-diff vs Mojang — no Mojang
binaries, F1); **(D-d)** carried cert reruns are attempted-or-labelled —
competitor-blocked INCONCLUSIVE passes the gate, unattempted cert fails it.

**Exit gate (spec §14, all required; integrator signs — no
self-certification), scored at log time:**

1. `scripts/gate.sh` exit 0 default + `--release`; clippy `-D warnings`
   clean on render/sim/game. **NOT MET:** no Verifier file in-tree; no
   `gate.sh` run on the settled Wave-6 tree exists. Reviewer snapshots:
   render tests PASS / render clippy FAIL at R1 time (3
   `doc_lazy_continuation` lints in I6's `model_horse_wolf_ocelot.rs:39-41`,
   §4); sim tests+clippy PASS at R2; sim+render clippy clean at R3 — each
   a dated snapshot on a moving tree, none a gate run. The game crate has
   no Wave-6 run in-tree at all (R2 observed a mid-flight I7 compile error;
   D1's grep now shows the corrected `u16` adapter, §3.10/G38).
2. Tests **≥803 + Wave-6-new, zero lost**; §7.3 + §9 scenarios green (T2,
   ≥2 seeds). **NOT MET:** no T1/T2 recount; `tests/animals_wave6.rs`
   (§7.3) absent (G39). Reviewer-level figures only: render **110**,
   sim **275** (§4); game **137** is the Wave-5 figure, not a Wave-6
   recount. Zero-lost vs 803 is UNVERIFIED until T1/Verifier.
3. **Live:** mooshroom showcase-III shot + stew/shear logs; natural-spawn
   demo with ≥1 in-ring spawn logged + screenshot; pose-compare report
   with per-species verdict ×15 (PASS/FIXED-evidence/OPEN-KD — silent skip
   fails). **NOT MET:** no live shot, demo, or `wave-06-pose-report.md`
   in-tree at D1 check; `wave-06-animals.md`'s per-kind table is all
   PENDING-I7/LIMIT at its writing time (§3.9). The I7 envs the harness
   needs are now grep-present in `play.rs` (§3.10), so the live run is
   owed, not blocked on code absence (G41).
4. R1–R4 PASS-or-fixed; PERF1/2 attempts recorded (CERTIFIED or
   INCONCLUSIVE-contended, never absent); D1/D2/Safety in-tree;
   public-tree-history PASS. **NOT MET:** R1/R2/R3 PASS; R4, PERF1,
   PERF2, D2, Safety, Verifier PENDING (G37). This log is D1 only.

Frozen invariants for the whole wave (spec §2): **F1** no Mojang assets
committed, textures runtime-only; **F2** `Vertex` 32B, existing `Renderer`
signatures, `Mesh`, block-atlas layout, `can_despawn` RNG contract,
`MOB_TABLE`, `move_entity` — unchanged; additive-only; **F3** no f64-order
change in worldgen/noise/player; **F4** MSRV 1.74, no new deps (sim gains
**no** worldgen dep), no threads; **F5** one `JavaRandom`/`AnimalWorld`;
spawn draws use the director's **own** stream except the documented
`spawn()` chicken-egg draw; **F6** NEAREST/no-mip entities; **F7** tests
assert state/displacement; **F8** `MOOSHROOM_PARAMS` only in `animals.rs`,
legacy files re-export only.

### 1.1 Banner truth-check: I7 in tree, gate still open

I7 (`play.rs`, Batch C serialized) was mid-flight during R2's audit: R2
recorded `Stewed`/`MooshroomSheared` handling, `walk_bounds` wiring and
`health_frac` literals present, plus one then-outstanding game compile
error in I7's `SpawnWorld` adapter (`play.rs:1168`, `u8` where frozen
§3.5 wants `u16`; R2 cross-batch note, R2-5). At D1's grep this pass the
adapter reads `spawn_block_id(...) -> u16` (`play.rs:1165`) alongside
`spawn_biome_raw -> u8`, `spawn_light -> u8`, `spawn_chunk_loaded -> bool`
(`:1169-1181`, frozen §3.5), with adapter assertions at `:5506-5516`.
D1 therefore records: **the specific compile error R2 observed is no
longer present at the grepped site**, but with no cargo run in-tree the
game crate's compile/test state is **UNVERIFIED** — R4/integrator must
re-verify `mc189-game` on the settled tree (G38). Banner therefore reads:
**R1/R2/R3 PASS; Batch-A/B landed; I7 code in-tree pending verification;
R4/T1/T2/PERF/D2/Safety/Verifier pending; exit gate OPEN.**

## 2. Agent roster

Scope/files-owned are from spec §§4–12. "Evidence pointer" = the in-tree
artefact or §3/§4 result. Reviewer verdicts link their owned files.

| Agent | Scope | Files owned | Status at log time | Evidence pointer |
|---|---|---|---|---|
| **S1** Specifier | Wave-6 spec: inventory §1, frozen invariants §2, frozen types §3, I1–I8 briefs §§4–11, reviewers/testers/perf/docs §12, sequencing §13, exit gate §14, risks §15 | `docs/waves/wave-06-spec.md` (only deliverable) | **Done** | Spec file on disk (401 lines, read by D1). |
| **I1** Atlas | Insert `"entity/cow/mooshroom"` sorted (after `entity/cow/cow`): 43 sprites; signature/policy/body unchanged (§4) | `crates/mc189-render/src/atlas.rs` ONLY | **Done; R1 PASS (§3.1)** | `wave-06-r1.md` §A1–A6. |
| **I2** Model core | Append `PART_MUSHROOM_1..3`=29–31, `TEX_MOOSHROOM`, `PartPose.head_scale` (Default 1.0, exact-1.0 skip); literal updates in `quadruped_pose`/`chicken_pose` (§3.4/§5) | `crates/mc189-render/src/model.rs` + `lib.rs` mod line ONLY | **Done; R1 PASS (§3.2)** (notes N1/N2) | `wave-06-r1.md` §B1–B6. |
| **I3** Sim III | `AnimalKind::Mooshroom` + `MOOSHROOM_PARAMS`, `AnimalWorld::ids()`, §6.3 mooshroom interacts, §3.3 walk-bounds bridge + `health_frac` (§6) | `animals.rs` NEW-code, additive `entities.rs` §3.3, `lib.rs` line | **Done; R2 PASS (§3.3)** | `wave-06-r2.md` §A1–A11. |
| **I4** Goals III + Batch-C tests | Edge-aware `WanderLand`/`HopMove` (§7.1), new `PreyAttack` replacing `AttackOnCollide` in wolf/ocelot rows only (§7.2); Batch C: NEW `tests/animals_wave6.rs` + `tests/animals.rs` successor (§7.3) | NEW additions in `animal_goals.rs` + `lib.rs` line; Batch C: NEW test file + successor ONLY | **Goals done; R2 PASS (§3.4). Successor edit DONE (R2 §B6, renamed `…follows_live_parent_wave6`). Batch-C file `tests/animals_wave6.rs` ABSENT** at D1 directory check — **PENDING** (G39) | `wave-06-r2.md` §B1–B6; D1 listing of `crates/mc189-sim/tests/` (only `animals.rs`, `animals_wave5.rs`). |
| **I5** Mooshroom model + arbiter fixes | `mooshroom_model()` cow-clone at `TEX_MOOSHROOM`, caps gated §8.1 (colour-supported or ∅+KD); sim re-export line; Batch-C2 §8.2 evidence-gated fixes | NEW `model_mooshroom.rs`; `animal_cow_chicken.rs` re-export line; Batch C2: `model_pig_sheep.rs`/`model_cow_chicken.rs`/`model_rabbit_squid_bat.rs` + `model.rs` tables | **Done; R3 PASS (§3.5/§3.7)** — caps=∅ painted-only gated outcome; §8.2 items all dispositioned skip-documented, no geometry change claimed | `wave-06-r3.md` §A1–A4. |
| **I6** Spawn director + horse arbiter | NEW `animal_spawn.rs` (own-stream director, §9.2 algorithm, §9.3 validity, §9.4 61-id table); Batch-C2 §9.5 horse/wolf/ocelot dispositions | NEW `animal_spawn.rs` + `lib.rs` line; Batch C2: `model_horse_wolf_ocelot.rs` geometry hunks only | **Done; R3 PASS (§3.6/§3.7)** — director frozen-verbatim; horse arbiter genuinely doc-only (zero `PartBox` rows touched) | `wave-06-r3.md` §B1–B6. |
| **I7** `play.rs` integration (Batch C, serialized) | Mooshroom arm + `CASCADE_SPAWN_ANIMALS3` showcase + stew/shear gives; `CASCADE_NATURAL_SPAWN` director + `SpawnWorld` adapter + loaded-chunk walk bounds every tick; pose-shot envs + `pose_override`; §10.4 carried minors (clamped log, id pruning, wolf `health_frac`) | `crates/mc189-game/src/play.rs` ONLY | **Finishing at write time: code grep-present in-tree, verdict UNVERIFIED** (§3.10) — `SPAWN_ANIMALS3` `:2356`, director `seed^0x53504157` `:2551`, adapter `u16` `:1165`, prune `:1228`, wolf `health_frac` `:1658`. No R4/T1/T2 run in-tree | D1 greps this pass (§3.10); R2 cross-batch snapshot (R2-5). |
| **I8** Sounds + harness + doc fixes | Mooshroom=cow sound rows (§11.1); NEW `tools/pose_shot.py` + `tools/compare_animals.py` + `wave-06-animals.md`; §11.4 doc-only corrections (rabbit 854, chestnut 4627) | `animal_sounds.rs`, NEW tools + reference doc, doc-line edits ONLY in rabbit/horse model headers | **Batch B done; R4 pending** — sounds row in-tree (§3.8, D1 grep); both tools in-tree with `--self-test` PASS agent-reported (§3.9); `wave-06-animals.md` in-tree but its PENDING-I7 markings predate I7's landing (R4 to adjudicate, G44); rabbit/chestnut doc lines landed (§5/G44) | `wave-06-animals.md:201-204`; D1 greps of tools/sounds/headers. |
| **R1** Reviewer (I1+I2) | 43-allowlist vs §1.3; block diff-empty; `head_scale` 1.0 bit-identical | Read-only (+ scoped cargo); verdict → `wave-06-r1.md` | **Done: I1 PASS, I2 PASS**; render tests PASS (110), render clippy FAIL snapshot (attributed outside I1/I2, §3.1/§4) | [`wave-06-r1.md`](wave-06-r1.md) (320 lines). |
| **R2** Reviewer (I3+I4) | `entities.rs` additive-only; `can_despawn` untouched; interact precedence incl. §6.3; bounds math; `PreyAttack` zero-draws/indices; successor diff minimal | Verdict → `wave-06-r2.md` | **Done: I3 PASS, I4 PASS** (minors R2-1..R2-4 non-blocking; R2-5 cross-batch I7 note) | [`wave-06-r2.md`](wave-06-r2.md) (298 lines). Sim 275 (§4). |
| **R3** Reviewer (I5+I6) | Independent mooshroom PIL re-decode; cap-gate honesty; §9.4 61-coverage + §9.2 draw audit + validity fixtures; arbiter evidence rows | Verdict → `wave-06-r3.md` | **Done: I5 PASS, I6 PASS** (non-blocking notes §5/G45) | [`wave-06-r3.md`](wave-06-r3.md) (347 lines). Sim 275 / render 110 (§4). |
| **R4** Reviewer (I7+I8) | `play.rs` confined; envs-off bit-identical; adapter honesty; `pose_override` tests; harness own-window only; thresholds frozen; doc hunks doc-only | Verdict → `wave-06-r4.md` | **PENDING** — no file in-tree (directory listing verified by D1) | §5/G37. |
| **T1** Tester (full matrix) | `gate.sh` both profiles, counts vs **803** zero-lost, enumerate W6 tests | → `wave-06-t1.md` | **PENDING** — no file in-tree; **recount owed, no workspace total claimed** (§4) | §5/G37. |
| **T2** Tester (adversarial + live) | Bounds-None control, ridge re-run, mooshroom baby/bowl/shear×3, missing-assets boot, garbage pose envs; live natural-spawn demo (≥3 min, ≥1 in-ring spawn + screenshot); pose set → `wave-06-t2.md` | → `wave-06-t2.md` | **PENDING** — no file in-tree; live demo + pose captures owed after I7 settles (G41) | §5/G37/G41. |
| **PERF1** Auditor 1 | Bound-cert rerun **iff** competitor-free + load1<2 window (poll ≥8 min) else INCONCLUSIVE-contended; RD3 pin per runbook G4 (verify-only, landed §3.11); spawn-tick µs + pose cost | → `wave-06-perf1.md` | **PENDING** — no file in-tree. Attempted-or-labelled required by §14.4/D-d: absent fails, INCONCLUSIVE-contended passes | §5/G37/G40. |
| **PERF2** Auditor 2 | Bare/debug + legacy G5 attempt (same precondition/labelling); 0-vs-natural settled FPS if window allows; >5% explained/reverted | → `wave-06-perf2.md` | **PENDING** — no file in-tree | §5/G37/G40. |
| **D1** Docs (= this log) | `docs/waves/wave-06-log.md` | This file only | **Running (this file)** | — |
| **D2** Docs | TODO/KD final: mooshroom MED semantics, spawn RECALL list, bat-no-ceiling-rule, bat floor-clamp accept-as-KD (W5-R2-C3), hearts skipped (no particles until renderer waves), KD#27 amended (loaded-edge), KD#20/#24 per arbiter, #26 saddle stands, cert honest (spec §12) | `TODO.md` + `KNOWN_DIFFERENCES.md` | **PENDING** — no D2 artifact in-tree at D1 check | §5/G37. |
| **Safety** auditor | `check_public_tree.py --history`; no assets in diff; F2/F5/F8 audit (spec §12) | → `wave-06-safety.md` | **PENDING** — no file in-tree | §5/G37. |
| **Verifier** | `gate.sh` default + `--release` stage tables verbatim → go/no-go (spec §14.1); independent of integrator rebuild | → `wave-06-verifier.md` | **PENDING** — no file in-tree; settled-tree recount is its first job | §5/G37, §4. |
| Integrator (main agent, not counted as a wave agent) | Sequencing/Batch-C gate (I7 serialized launch); independent rebuild (plan gate #5); PROGRESS row + tally; signs exceptions | — | **In progress** | `docs/PROGRESS.md:4` tally 118/2100; no Wave-6 row (§1). |
| **FIXKB** (carried from W5) | W5 R2-C2 killer-bunny amendment agent (rabbit row 11→12, `KillerBunnyAttack` index 2) | W5 in-code (`animal_goals.rs`); no standalone report | **Done in W5; no W6 slice.** Recorded here per brief so the carry is explicit: the W6 rabbit scheduler keeps the post-FIXKB 12-goal row (R2 §B4/S5 context, mooshroom row = cow row added separately). W5's owed formal R2 re-review of FIXKB was not closed by any W6 file D1 read — it remains W5/G35 paperwork, not a W6 code item | `wave-05-log.md` §2/§3.4/§5 #12; `wave-06-r2.md` §B4. |
| User-requested reviewers (Wave 6) | — | — | **None named in the sources D1 read** (spec §12 roster; R1–R3 headers). If the integrator spawned any, their verdicts are owed in-tree — D1 invents no names | Directory listing: no wave-06 user-reviewer file. |

**Plan-tally note:** `docs/PROGRESS.md:4` at D1's read states 118/2100
launched (pre-plan excluded) with no Wave-6 breakdown D1 could reconcile
(template 21 roles in spec §12 + S1 + D1 itself + any user-requested
reviewers). Final tally is the integrator's at gate time.

## 3. Results

### 3.1 Entity atlas: single pitch-128 atlas, 43 sprites (I1) — R1 PASS

`ENTITY_ATLAS_ALLOWLIST` inserts `"entity/cow/mooshroom"` sorted (index 7,
immediately after `entity/cow/cow`, `atlas.rs:282` per R1) → **43 sprites**,
43 unique, strictly ascending (R1 §A1, mechanically parsed + in-tree
assert). On-disk mooshroom texture independently IHDR-verified **64×32**
by R1, with PIL opaque recount **1637 = 1637, alpha-diff 0** vs cow
(R1 §A2 — identical to spec §1.3). Packing: 43 + 1 `missingno` = **44
cells** → `cols=ceil_sqrt(44)=7`, rows 7 → 896×896 raw →
**1024×1024** canvas, unchanged from W5 (R1 §A3 recomputed). Synthetic
mooshroom rect **`[0,128,64,32]`** verified by grid math (index 7 →
col 0, row 1), downstream rect shifts recomputed exact, pairwise
non-overlap asserted (R1 §A4). Soft-skip counts 41 = 43−2 in all three
synthetic tests; whole-tree soft-skip = 43 (R1 §A5). **Block path
diff-empty:** the 215-line diff is docs + the one allowlist line + tests;
`build_atlas`/`AtlasBuilder`/`pack_tiles`/decode/signature/policy
untouched (R1 §A6). Oversize `Skip`/missing soft-skip frozen (spec §4).

**Clippy snapshot attribution (R1):** R1's
`cargo clippy -p mc189-render --all-targets -- -D warnings` FAILED with 3
`doc_lazy_continuation` errors at `model_horse_wolf_ocelot.rs:39-41` —
all in I6's Batch-C2 doc hunks (text pre-existing at HEAD, lines shifted
+2 by I6's rewrap), none in `atlas.rs`/`model.rs`; R1's scoped rerun with
only that lint allowed was clean EXIT=0, proving I1/I2 hunks clean.
R3's later full clippy run (sim+render) was clean exit 0 (§4). Both are
recorded as dated snapshots; the gate recount is T1/Verifier's (G37).

### 3.2 Model core extensions (I2) — R1 PASS

Appended frozen ids `PART_MUSHROOM_1=29, _2=30, _3=31` after
`PART_COLLAR=28` (`model.rs:202-206` per R1), **not head-group** (absent
from `is_head_group`, no leg slot → body-attached, own-pivot rotation +
`body_pitch` still apply; pinned by own-pivot test). `pub const
TEX_MOOSHROOM: &str = "entity/cow/mooshroom"` (`model.rs:218`) byte-identical
to the atlas entry. **`PartPose.head_scale: f32`** appended last, `Default`
1.0, helpers (`quadruped_pose`/`chicken_pose`) emit 1.0; builder stage
scales **head-group points only, about the `PART_HEAD` pivot, before**
`rot_x(head_pitch)`/`rot_y(head_yaw)`; non-finite/≤0 ⇒ 1.0; **exactly 1.0
⇒ no arithmetic at all** (else-branch returns the relative vector
untouched), so W5 meshes are bit-identical by diff construction (R1 §B5).
Guards pinned over `[NaN, +INF, −INF, 0.0, −0.0, −0.5, −1.0]` (R1 §B6).
Non-blocking notes: **N1** the bit-identical test is self-referential
within new code (no stored W5 golden bytes in-tree; proof rests on R1's
diff inspection); **N2** the `fits_in_texture` mushroom check uses
representative synthetic cap boxes, shipped parts being I5's/R3's purview
(caps shipped ∅, §3.5).

### 3.3 Sim III: mooshroom kind, interacts, bounds bridge (I3) — R2 PASS

`AnimalKind::Mooshroom` appended after Wolf (`animals.rs:181`, spawn **96**,
0.9×1.3 MOB_TABLE — the table entry pre-existed at `entities.rs:513`);
`all() -> [AnimalKind; 15]` in spawn-id order (Bat65 Pig90 Sheep91 Cow92
Chicken93 Squid94 Wolf95 **Mooshroom96** Ocelot98 Horse-family100 Rabbit101);
`species_params_match_mob_table` machine-checks all 15 vs `MOB_TABLE`
(R2 §A1). `MOOSHROOM_PARAMS` (`animals.rs:384-406`) matches frozen §3.1
field-for-field and is value-identical to `COW_PARAMS` except kind/spawn:
health 10.0, walk 0.21, panic 0.34, tempt/breed `[296]`, `Mover::Land`,
baby_scale 0.5, tex 64×32, growth 24000, no tame/prey/heal (R2 §A2). Item
consts `ITEM_BOWL=320`, `ITEM_RED_MUSHROOM=40`, `ITEM_MUSHROOM_STEW=282`
appended; `InteractOutcome::Stewed{consume}`/`MooshroomSheared{consume}`
appended (no variant reordered); `AnimalWorld::ids()` returns spawn order
(R2 §A3–A4).

**Mooshroom interacts (§6.3, first-match after sheep-shear, before
bucket/cow; R2 §A10):** shears-359 + adult → `MooshroomSheared{false}` +
queued `Shear`, **no persistent state** (kind stays Mooshroom, repeatable
×3 pinned; baby ⇒ `None`); bowl-320 + adult → `Stewed{true}` + queued
`Milked` (documented event reuse §3.2; baby ⇒ `None`); bucket + mooshroom
(adult and baby) → `NotApplicable`, never `Milked` (cow-only category,
frozen); wheat falls through to the existing foods path (love/grow — zero
new code). Dead/missing/squid/bat unchanged. Breeding sweep untouched:
wheat same-kind pair → `Born{Mooshroom}` baby variant 0 with `parent_id`,
cooldown applied (R2 §A11).

**Bounds bridge (§3.3; R2 §A5–A9):** `WalkBounds{min_x,max_x,min_z,max_z}`
(inclusive rect); `AnimalTickInput.walk_bounds: Option<WalkBounds>`
appended last, `tick()` delegate passes `None` (single site, grep-verified
by R2) ⇒ W5 path bit-identical. `AiContext::ahead_out_of_bounds` appended
in `entities.rs` (**6 insertions, 0 deletions**; both constructors default
false by delegation; `can_despawn`/`AttackOnCollide`/`MOB_TABLE`/
`move_entity` untouched). Probe = pos + forward(yaw)·2.0 outside the rect
(pre-scheduler, pre-move); tamed teleport (>32, draw order unchanged)
destination clamped into the 1.0-inset rect **only when bounds set and
the inset rect is non-degenerate on both axes — degenerate on either axis
skips the whole clamp** (rect-level reading of §3.3, R2-verified).
`AnimalRenderState.health_frac` = `(health/params.health).clamp(0,1)`
filled in `render_states` (zero-health guard ⇒ 0.0; equivalent for all
shipped params; R2 note A7).

### 3.4 Goals III: edge guard + PreyAttack stall (I4/FIXKB context) — R2 PASS

**Edge guard (§7.1; R2 §B1–B2):** `WanderLand` and `HopMove` treat
`ctx.ahead_out_of_bounds` exactly like `ahead_blocked` — shared repick,
vel_xz = 0, return before the bout decrement (bout frozen), no new draw
shapes (pre-existing `repick_heading_value` only). `HopMove` reads the
probe only inside the grounded branch (airborne arc committed, neither
probe consulted). **Bounds are the loaded area only** — loaded-terrain
cliff falls stay vanilla (§15/D2 amends KD#27 text; Decision 5).

**PreyAttack (§7.2; R2 §B3):** NEW goal in `animal_goals.rs` replacing
`AttackOnCollide` at the **same indices only** — wolf wild idx 1 (5 goals),
wolf tamed idx 1 (6), ocelot wild idx 5 (9), ocelot tamed idx 1 (9);
`entities::AttackOnCollide` verbatim for hostiles. Semantics = inner
delegation (chase, melee ≤2.0, 20t inner cooldown, `damage_dealt`) + stall
tracker: progress iff `d < last − 0.05` (strict), else `since_progress += 1`;
trigger at `since_progress > 200` (the 201st tick): reset, cooldown
`tick+100` (absolute clock wins over the `cooldown_ticks_left` mirror),
vel_xz = 0, delegation skipped that tick; `can_use` false in cooldown.
**Zero RNG draws** on every path — pinned by raw-seed equality across
chase/melee/stall/cooldown/resume and by interleaving 300 prey probes into
a seeded WanderLand/IdleLook sequence (seeds 42/777, bit-identical).
Mooshroom scheduler row = cow row exactly (8 goals, **no Graze**; R2 §B5).

**Batch-C test state (split):** the `tests/animals.rs` successor edit **is
landed** — renamed `baby_pig_halved_aabb_follows_live_parent_wave6`,
halved-AABB asserts verbatim, live `parent_id` wired, first-tick asserts
`vel[0] > walk_speed` **and** the stronger FollowParent speed ≈1.25 (spec
minimum exceeded; R2 §B6) — closing the W5 C1 second half. The NEW
`tests/animals_wave6.rs` (§7.3: flat/pool/cave fixtures, confined-600t,
3-block ridge, determinism ×2 seeds) is **absent** at D1's directory check
(G39); many §7.3 behaviours are unit-pinned inside `animals.rs`/
`animal_goals.rs`/`animal_spawn.rs` per R2/R3, but the integration file
itself is owed and its tests are **not counted** in §4.

Non-blocking R2 minors (§5/G45): **R2-1** the target-loss tracker reset is
unreachable via `AiScheduler` (scheduler never ticks a non-`can_use` goal;
docstring true only at direct-tick level — overstates production path);
**R2-2** frozen-clock mirror expiry not pinned by a 100-direct-tick test
(read-verified); **R2-3** probe exact-edge + degenerate-z teleport not
directly asserted (read-verified); **R2-4** `health_frac` zero-guard note.

### 3.5 Mooshroom model: alpha-identical recolor, caps painted-only ∅ (I5) — R3 PASS

**Ground truth (spec §1.3, R3-independent PIL recount §A1):** mooshroom
and cow textures are both 64×32, **1637 opaque px each, alpha-diff 0 px**
(alpha ∈ {0,255} both). RGB diff = **1090 px**: browns→reds subtotal 1081
((63,48,36)→(160,15,16)×529, (53,42,31)→(148,14,15)×398,
(67,53,37)→(168,16,18)×111, (68,54,38)→(168,16,18)×42, (52,41,30)→
(146,14,15)×1) + 9 non-brown px (3 greys→red at head-top, 6 white/grey
head-north px→black). **New opaque colours = exactly 4** — refining spec
§1.3's "5" (module docs already record the correction with the 529+2+1 /
111+42 splits; spec erratum, code correct — R3 note). Consequences frozen:
**1.8.9 = red mooshroom only** (brown variant + lightning conversion are
1.13+, deferred); the brief's "white spots" do not exist in the 1.8.9 tex.

**Model (`model_mooshroom.rs`, R3 §A2):** `mooshroom_model()` is a true
clone-by-construction — `cow_model()` with only `texture: TEX_MOOSHROOM`
swapped (`..p` carries all other fields); `mooshroom_pose` delegates to
`cow_pose`. The clone test zips all parts asserting **all 8 non-texture
`PartBox` fields** + texture swap, no snout part, all layer 0; pose test
asserts equality over three tuples + diagonal gait + vertex leg behaviour.
No snout box (muzzle painted on head, cow precedent); udder rect cloned
unchanged (LOW carried, §3.7).

**Caps decision — the pixel gate fired ∅.** R3 recounts the cow
face-rect union at **1636/1637** mooshroom opaque px, the sole outside px
being (63,0) pink **inside the udder unfold** [52,0,12,7] ⇒ unfold union
**1637/1637 (100%), zero unclaimed alpha**; every cow face 100% opaque on
mooshroom except udder east/south (0%, attachment — identical to cow).
Body-top rect (28,4,12,10) = 74 new-red + 46 shared greys (cow's grey
patches, no distinct cap painting). Per §8.1 ("caps ship only if
colour-supported, else ∅ + KD painted-only"; §15 R-5 acceptable gated
outcome), shipped `caps = ∅`, pinned by `caps_painted_only_no_mushroom_parts`
(no ids 29–31, 9 parts). Sim side: `MOOSHROOM_PARAMS` re-exported
single-home (F8); R3 notes the value-equality assert is tautological by
construction (both names resolve to the same item — F8 working as
intended, harmless), and the shear gate is correctly via `interact`
(359+adult), **not** the sheep-only `try_shear_item` (R3 §A4).

### 3.6 Spawn director (I6) — R3 PASS

NEW `crates/mc189-sim/src/animal_spawn.rs`, frozen §3.5 API verbatim
(`SpawnWorld{spawn_block_id→u16, spawn_biome_raw→u8, spawn_light→u8,
spawn_chunk_loaded→bool}`; `SpawnCategory{Creature,WaterCreature,Ambient}`;
`SpawnEntry{kind,weight,min_group,max_group}`;
`biome_spawn_list(biome_raw:u8, cat)`; `spawn_category` → `None` for
Mule/SkeletonHorse/ZombieHorse; `SpawnDirector::new(seed)` own private
`JavaRandom`, `tick(...)`, R3 §B1). Sim gains **no worldgen dep** — the
table keys raw `u8` (worldgen `BiomeInfo` has no spawn lists; spec §1.6).

**Algorithm (§9.2, R3 §B2 step-for-step):** per tick, categories in order
Creature→Water→Ambient (monster omitted, no hostiles in W6). (1) Eligible
:= caller's `loaded_chunks` copied, **sorted+deduped**, filtered by
`spawn_chunk_loaded` ∧ 2D centre distance `(cx·16+8, cz·16+8)` ∈
**[24,128] inclusive**. (2) `caps = spawn_caps(eligible.len())`
(`floor(base·e/289)`, bases monster70/creature10/**water5**/ambient15 —
water 5 is the tree value over the brief's 15, §15 R-6); live counts via
`ids()`+`spawn_category`; count ≥ cap ⇒ skip with **zero draws** (pinned
by raw-seed equality). (3) ≤1 attempt/category: chunk `next_int_bound(n)`,
x, z `next_int_bound(16)`; empty biome list stops after exactly 3 draws.
(4) Weighted pick `next_int_bound(Σw)`, first cumulative-exceeds entry,
table order (boundaries pinned). (5) Group: `min` (**no draw**) if
min==max else `min+next_int_bound(max−min+1)`. (6) Leader validates at the
attempt (x,z) (bat y drawn after the group draw, before validation);
**invalid leader aborts with no further draws**; members 1.. get ≤3 tries
each (fresh x,z; bat fresh `next_int_bound(64)` y per try), first valid
wins. (7) Post-validation only: `spawn_with_variant` + `species_scheduler`
+ `persistence_required=false`; variant draws in member order — Horse coat
`next_int_bound(7)` **then** markings `next_int_bound(5)`, Rabbit one
`next_int_bound(7)` (0..6, never killer), else (0,0) no draws. Seed-42
first-tick hard pin (4 sheep at fixed positions) catches any draw-order
drift; 12-tick twin-run determinism pinned (R3 §B2).

**Validity (§9.3, R3 §B3):** Land — top-down first-non-air ground (snow
layer 78 ⇒ cell below), feet+head air, grounds: default `{2}`,
rabbit/horse/donkey `{2,12}`, mooshroom `{110,2}`; `spawn_light(feet) ≥ 9`
∧ 3D ring via `spawn_position_valid`. Squid — highest water cell y ∈
**[46,62]**, above air-or-water, no light rule. Bat — per-try
`next_int_bound(64)` (y 0..63), feet+head air, `light ≤ 3`, 3D ring,
**no ceiling rule** (KD). 20-case kind×ground table + light-8v9,
desert-sand, mushroom-mycelium, squid-band-edge (45/46/62/63), bat
light-0/3-pass vs 4/15-fail fixtures all pinned. Non-blocking: land scan
at build-limit y=255 (feet/head 256/257) untested — adapter totality
obligation per the trait contract, not a director defect.

**Biome table (§9.4, R3 §B4):** 61 ids in 19 families transcribed raw-u8;
coverage test machine-pins 61 unique ids, positive weights, sane groups,
entry↔category agreement, never-natural kinds nowhere. Creature rows
(weight·group): plains/savanna Sheep12·4 Pig10·4 Chicken10·4 Cow8·4
Horse5·2–6 Donkey1·1–3; desert Rabbit10·1–3 Horse5·2–6 Donkey2·1–3;
forest/swamp (shared) + birch (+Rabbit10·1–3); taiga (+Wolf5·1–4);
coldtaiga (Wolf5·1–4 Sheep12 Rabbit10·1–3); snow (Rabbit10·1–3 Sheep12);
jungle Chicken10·4; jungle-edge Chicken10·4 **+ Ocelot2·1–2**; exthills
Sheep12 Chicken10 Cow8; mesa Rabbit10·1–3; mushroom **Mooshroom8·4–8
only**; roofed Pig10·4 Wolf5·1–4; beach/river/ocean/dead ∅. Water:
ocean+river Squid10·1–3 else ∅. Ambient: Bat10·1–8 in **all 61** families
(RECALL-LOW incl. mushroom/ocean). Weights/groups are frozen RECALL-LOW-MED
(tests pin *this* table, §15 R-2); biome-membership restrictions HIGH
(mooshroom↔mushroom-only pinned exactly-{14,15}; ocelot exactly {23,151} —
spec §9.4's HIGH shorthand "ocelot↔jungle/edge" is loose vs its own table,
code follows the table, R3 note).

**Stream independence (F5, R3 §B5):** `director_draws_do_not_consume_
animalworld_stream` proves both halves — 30-tick persistent-pig trace
bit-identical with/without a ticking no-spawn director, and director
desert spawns (variant draws on the director stream) leave the world
stream untouched (proven via the following chicken's egg timer). The one
documented exception stands: a director-spawned *chicken* draws its egg
timer from the world stream inside `spawn_with_variant`, exactly as a
caller-side `spawn()` does.

### 3.7 Arbiter doc-only outcomes: chestnut 4627, (80,0) plate, wolf tail, ocelot snout (I5/I6 Batch C2) — R3 PASS

Batch-C2 outcome on current evidence is **doc-only, no geometry change**
(every §8.2/§9.5 item dispositioned with recounts; zero `PartBox` builder
rows touched in the horse file per R3's diff read):

- **Horse chestnut 4627 (fixed header):** six coats 4620 opaque px,
  chestnut **4627 px, +7 at row 68 cols {2,3,4,51–54}** (alpha 1–2) —
  R3 PIL recount exact; the old false "all 7 alpha-identical (4620)"
  sentence replaced; "18 files" corrected to 15+3 armor. D1 grep-verifies
  the landed header (`model_horse_wolf_ocelot.rs:27-30`, 15+3 at `:37-38`).
  Still one geometry, coat = texture swap.
- **(80,0) plate stays omitted:** cols80–115 rows0–11 recount **296/432
  opaque** in brown (exact), ear-right unfold claims cols80–83 rows1–6,
  no recalled part claims the remainder; a plate box would double-sample
  claimed texels. No (80,0) part exists in `horse_model` (`:63`, `:91-96`).
- **Horse neck/muzzle/ears/tail placements stay RECALL LOW-MED:** pixels
  pin sizes/UVs, not pivots; zero-pose extents pinned (horse x[-10,10]
  y[0,36] z[-14.84,25] ⇒ **20×36×39.84**, aspects .56/1.11; wolf
  13×17.79×20.93, .73/1.18; ocelot 10×19×19.65, .53/1.03 — R3
  spot-recomputed exact) **exceed the §11.3 RECALL-LOW ±15% tripwire for
  horse/wolf** — flagged for the I8 capture arbiter, explicitly *not*
  treated as proof against the HIGH PIL box evidence; no placement moved
  on the tripwire alone (`:84-91`).
- **Wolf tail split stands** (6,9,6)+(13,4,2): tail rect cols21–50 rows7–12
  recounts **180/180 opaque**, candidate splits alpha-identical over the
  same union ⇒ §9.5's "only if extents discriminate" condition unmet, KD
  stands (`:97-100`). Tail droop already parameterised by `health_frac`
  in `wolf_model`; play-side wiring is I7 §10.4 (§3.10 grep: `:1658`).
- **Ocelot snout stays omitted:** cols0–15 rows10–15 recount **40 jagged
  opaque px** (exact; refines the older ~48px table estimate); FR/BR leg
  anomaly re-verified — (8,16) rect opaque rows16–20, transparent
  rows21–23, (0,16) opaque throughout; dy=6 kept so feet reach the ground
  plane (`:103-108`).

I5's §8.2 dispositions (R3 §A3, per item at `model_mooshroom.rs:100-120`):
cow udder cloned unchanged (stray (63,0) inside udder unfold); horn tilt
Rz∓0.35 unchanged (HIGH dims/LOW tilt); chicken legs + col-36 line recount
5px, every candidate ≤1 painted face, not modelled; sheep 2×6 strip recount
12px, best ear candidate steals a body px, ears omitted; **rabbit
854/898 + 44px remnant** (header corrected 864→854 in
`model_rabbit_squid_bat.rs`, D1 grep `:35/:49` — geometry untouched); bat
wing remnant 107px stands; **baby head ×1.35 not applied** — `head_scale`
field landed (I2) but 1.0 carried: §8.2's condition (side-extent support)
was not produced, and every species still sets 1.0 (pinned). Squid/pig
snout capture-only per §8.2. All skips evidence-gated, none silent — but
**no §11.2 captures exist yet**, so every LOW row's verdict awaits the
live arbiter (§5/G41–G42); R3 doc nit: `model_cow_chicken.rs:55` still
says the ×1.35 ratio "cannot be expressed", stale since I2 (D1
grep-verifies the line still present; G44).

### 3.8 Sounds: mooshroom row shares cow keys (I8 Batch B) — R4 pending

No `mob.mooshroom.*`/`mob.mushroom.*` keys exist in `sounds.json` (246
keys, spec §1.4 HIGH) — mooshroom **shares the cow keys**
(`mob.cow.{say,hurt,step}`) per spec §11.1. Landed row (D1 grep of
`animal_sounds.rs`): Ambient `mob.cow.say` (key DIRECT, assignment
FALLBACK/MED, `:154`), Hurt `mob.cow.hurt` DIRECT/MED (`:185`), Died
`mob.cow.hurt` FALLBACK/MED mirroring cow (`:214`), Milked (bowl→stew,
spec §6.3) `mob.cow.say` FALLBACK/MED (`:308`, cow|mooshroom arm), Shear
(mooshroom) `mob.cow.say` FALLBACK/LOW (`:265`; shear queues `Shear`, the
5 red-mushroom drops are the item outcome, not a sound). Tests in-tree:
`mooshroom_shares_cow_keys_except_shear` (`:746`) pins variant-independent
cow keys, stew/shear rows, and silence elsewhere; the 15-kind grid
assertions (`:838-850`, `:932`) pin mooshroom's 8 distinct contributions
as cow keys only. **No R4 sound verification exists yet** (R4 pending);
D1 records code+tests as in-tree, verdict owed. No audio playback (Wave
72 owns audio).

### 3.9 Pose/compare harness self-tests; live shots pending (I8 Batch B)

Both tools landed (D1 read headers): **`tools/pose_shot.py`** (§11.2) —
per-shot own-process release-binary launches with the §3.6 envs, waits for
the `cascade-pose-shot: ready` stderr line, captures **its own child's
window only** (pid-resolved, foreign windows never touched/signalled,
cleanup signals only the child's verified pgid), saves to
`/tmp/opencode/pose-shots/<kind>_<age>_<pose>_yaw<deg>.png`. Frozen shot
set as enumerated sums to **55** (spec text "≈47" — the tool documents
the enumerated list as normative, `pose_shot.py:18-24`); no-display ⇒
exit 2 with the Rust-extent fallback labelled. **`tools/compare_animals.py`**
(§11.3a) — centre-ROI mask (dist >24 from corner-median bg), aspect vs the
frozen memory table ±15% (pig .71/1.14 … bat .8/.7, RECALL-LOW tripwire),
palette = species top-5 runtime colours × shading {1,.8,.6,.51} ±12,
PASS ≥0.50 mask px; per-kind PASS/FAIL/LIMIT → `wave-06-pose-report.md`
(default output path); never a pixel-diff vs Mojang (D-c).

**Self-tests PASS (agent-reported):** both tools ship `--self-test`
(pure-surface shot-set/env/filename/ready-line checks; synthetic-PNG
writer/decoder round-trip) and `wave-06-animals.md:201` records **"both
self-tests PASS"** at I8's writing time — D1 did not re-run them (no
python in brief), so this is AGENT-REPORTED, with all non-None mooshroom
palette names verified against the runtime `sounds.json`/textures only
at spec level. **Live captures are still owed (G41):** `wave-06-animals.md`
records its I8-time probe run returned NO-READY-LINE (expected
BLOCKED-ON-I7, `:203-204`) and its per-kind table is uniformly
PENDING-I7 → LIMIT (`:214-228`). D1's grep now shows the §3.6 envs present
in `play.rs` (§3.10), so that blocker is code-resolved at the grepped
sites — the live pose set + natural-spawn demo runs remain T2's to execute
and the report's verdicts ×15 remain unwritten (no
`wave-06-pose-report.md` in-tree). The reference doc itself
(`wave-06-animals.md`, 15-kind table incl. stew/shear, §9.4 pointer, envs,
KD list) is in-tree, but its "PENDING-I7 … specced, not in tree" markings
(`:25`, `:127-154`) **predate I7's landing** and are now stale against the
grepped tree — updating/adjudicating that disagreement is R4's (§11.4:
disagreement = R4 finding; G44).

### 3.10 Play integration (I7, Batch C serialized) — in-tree, UNVERIFIED

D1 grep-verifies the following Wave-6 surfaces in `play.rs` at log time
(no cargo/live run by D1; R4/T2 verdicts pending): showcase-III —
`CASCADE_SPAWN_ANIMALS3` parsed `:2356`, `spawn_showcase_animals3` call
`:2453-2455` (adult+baby at centre±2.5x per §10.1, persistence per the
showcase pattern); gives — `outcome_consumes` covers
`Stewed{consume}`/`MooshroomSheared{consume}` (`:793-794`), stew logs
`gives=282(mushroom_stew)` (`:855`), shear logs
`gives=40(red_mushroom)x5 dropped` (`:859`), all under the existing
consume rule (slot-match ∧ no tempt-override, §10.1); natural spawn —
`CASCADE_NATURAL_SPAWN` `:2359`, `SpawnDirector::new(seed ^ 0x53504157)`
`:2551` (frozen seed-xor literal), adapter over `&VoxelWorld` store
`:1164-1181` (block=store.block→u16, biome=store.biome, light=max(sky,
block), loaded=`is_chunk_loaded`; adapter asserts `:5506-5516`), tick
before `tick_with_input` with `cascade-spawn: kind=.. pos=..` log under
animals_log (`:2908`); walk bounds — `walk_bounds_for_loaded_chunks`
`:1205`, computed every tick from the loaded-desired set (`:2891`,
empty⇒`None` asserted `:5521`), independent of the natural-spawn env;
pose-shot — `CASCADE_POSE_SHOT`/`POSE`/`POSE_YAW_DEG`/`POSE_SHOT_EXIT_TICKS`
parse `:2362-2377` (unknown kind ⇒ off+log), specimen at centre+[0,surface,
4.0] with yaw/persistence/scheduler `:2471-2484` (once-line ready format
matches the harness regex), pure `pose_override` (`:1359`, walk⇒
`walk_phase=2.0`, graze⇒`head_pitch=0.85`, sit/hang/swim arms, tests ×7 at
`:5466-5497`); §10.4 carried minors — R4-1 clamped log values
(`animal_variant.min(6)`/`animal_markings.min(4)`, `:2446-2449`),
R4-2 `animal_ids` prune atop tick (`:1228` retain-on-`get`) plus Died
removal (`:2940`), wolf passes `state.health_frac` (`:1658`, tests
`:5306-5314`; `collar_color` tint remains documented LIMIT).

Recorded honestly: R2's mid-audit snapshot caught one game compile error
in this same file (adapter `u8` vs frozen `u16`); D1's later grep shows
`u16` at the site — but **no in-tree test compile of `mc189-game` for
Wave 6 exists**, exhaustive-match coverage of the 15-kind render dispatch
and envs-off bit-identical behaviour are unverified, and I7 finishing
concurrently with this log means the tree may still move. I7 status =
**landing/landed-in-tree, pending R4 + T1 + T2** (G38). **§14.3 live items
(mooshroom showcase-III shot + stew/shear logs, natural-spawn demo) have
no capture in-tree** — the code paths are grepped present, the evidence
is not (G41).

### 3.11 Runbook G4 parameterization — LANDED (carried W5 G30 closed)

D1 read `wave-02-fps-runbook.md:542-580` this pass: §8.2 G4 is now
**parameterized by effective stream radius** —
`r = min(clamp(render_distance, 2, 32), 6)` (`:545`); per-radius-only
oracle rule with cross-radius mismatch labelled INCONCLUSIVE (`:550-553`);
**r=3 table** (historical: `loaded=49, vertices_desired=369012`, walk
centres, `:558-563`); **r=6 default** (`loaded=169`,
**`vertices_desired=1137728`** at `:565`, walk centres not a fixed table);
RD=3 pin rule (full-defaults file, two-way pin verification, restore
after, `:571-580`). D1 grep-verifies `1137728` at runbook `:247/:323/:476/
:565/:635`. This closes the carried W5 gap G30 (verify-only per W6 spec
§1.7 — no W6 edit owed or made); certification itself remains host-window
blocked (§5/G40), now judgeable against in-tree text. Classifier still
encodes G1–G3/D1 only, stated in-tree (`:593-594`).

### 3.12 Carried Wave-5 exceptions — status at log time

From `wave-05-log.md` §1/§3.12/§5: (1) **Bound/bare certification** —
Wave-5 BLOCKED-EXCEPTION (competitors 50795+202963) carried into W6 with
attempted-or-labelled rule (D-d); PERF1/2 this wave PENDING, so no attempt
or INCONCLUSIVE label exists in-tree yet (G40). Oracles RD3/RD6 exact on
the W5 tree; runbook text now landed (§3.11). (2) **Runbook G4** —
**CLOSED** (§3.11). (3) **§15.3 live partial** (W4 tempt / live panic /
live graze / wolf-tame frames) — superseded in form by W6 §14.3's live
package (pose set + natural-spawn demo + showcase-III), still **unrun**
(G41); headless proofs stand from W5-T2. (4) **In-code doc fixes** —
rabbit 854/44 **landed** and chestnut 4627 (+7 row68) **landed** (D1
greps, §3.7/G44); residual stale ×1.35 line open (G44). (5) **`tests/
animals.rs` successor** — **landed** this wave by I4 (R2 §B6), closing
the W5 C1 edit half; the new `animals_wave6.rs` file remains owed (G39).
(6) **R4-1/R4-2 play minors** — grep-present fixes in I7 (§3.10), pending
R4 verification. (7) **LOW model rows → screenshot arbiter** — harness
landed (§3.9), verdicts pending (G42). (8) **Wave-2 addendum G22** —
still owed (G43).

## 4. Test counts (R-file sourced; T1 recount PENDING — no workspace total claimed)

D1 ran **no cargo** (brief). Counts below are the reviewers' executed
scoped runs at their audit snapshots. **No settled-tree workspace total
is claimed as gate-proven:** there is no T1/Verifier recount, the §7.3
integration file is absent, and the game crate has no Wave-6 run in-tree.
The Wave-5 settled figure **803** (`wave-05-log.md` §4, Verifier-signed)
is the zero-lost baseline T1 must reconcile against — not a W6 result.

| Scope | Count | Evidence status |
|---|---:|---|
| `mc189-render` | **110 passed, 0 failed** | R1 full run (110 lib + 1 ignored doc/other) **and** R3 agrees (110 total; `model_mooshroom` subset 5 passed / 105 filtered). ⊆: 5 atlas entity tests, 6 W6 model-core tests, I5's 5 mooshroom tests, arbiter extent pin 1 (R1/R3). Brief arithmetic "109 + mooshroom 5 ≈ 110ish" is *not* used — 110 is the executed figure at both snapshots. |
| `mc189-sim` | **275 passed, 0 failed** = 249 unit + 8 `tests/animals.rs` + 18 `tests/animals_wave5.rs` + 0 doc | R2 live run + re-run identical; R3 recount agrees, explicitly **including** the 12 `animal_spawn` tests *inside* the 249 (not 275+12). `animal_spawn` subset alone: 12 passed (R3). No `animals_wave6.rs` in this total (file absent, G39) — W6-new integration tests will raise it when landed. |
| `mc189-game` | **137 — Wave-5 figure, NOT a Wave-6 recount** | W5 R4/T1 (`wave-05-log.md` §4). I7's Wave-6 tests exist in-tree (`play.rs` asserts grepped §3.10: stew/shear gives, adapter, walk-bounds, pose_override×7, wolf health_frac) but **no game run is in-tree**. Count PENDING T1/G38. |
| All other crates | **unchanged, not re-run in W6 evidence read by D1** | No R-file in-tree recounts them for W6. |
| **Workspace total** | **NOT CLAIMED** | **PENDING T1 recount** vs the 803 zero-lost baseline (spec §14.2: ≥803+W6-new). Adding R-file crate figures across snapshots on a moving tree would be fabrication. |
| Clippy `-D warnings` | **Mixed snapshots** | R1: render FAIL (3 doc lints, I6 file outside R1 scope; scoped rerun clean). R2: sim clean exit 0. R3: sim+render clean exit 0 (later snapshot). Game: no snapshot. Gate recount owed to T1/Verifier (G37). |
| Harness self-tests (python) | **PASS agent-reported** | `pose_shot.py --self-test`, `compare_animals.py --self-test` PASS per `wave-06-animals.md:201` (I8-written). D1 ran no python. Live shot set unrun (G41). |

Reviewer cargo discipline (all runs): `CARGO_BUILD_JOBS=2`/`-j 2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`, rustc/clippy 1.99.1
(R1/R2/R3 headers agree). **T1 and Verifier recounts are PENDING** —
no t1/verifier files in-tree at log time (G37).

## 5. Remaining / known items at log time

| # | Item | Owner | Evidence / status |
|---|---|---|---|
| 1 | **R4 owed.** I7+I8 verdict: `play.rs` confinement, envs-off bit-identical, adapter honesty (biome/light/loaded sources), `pose_override` tests, harness own-window-only, frozen thresholds, doc hunks doc-only; adjudicate `wave-06-animals.md` PENDING-I7 staleness vs landed I7 (§3.9) and re-verify `mc189-game` compiles/tests after I7 settles (R2-5/G38). | **R4** | No `wave-06-r4.md` in-tree. GAP G37. |
| 2 | **T1 owed.** `gate.sh` both profiles on the settled tree, counts vs **803** zero-lost, enumerate W6 tests (incl. the absent §7.3 file when landed, G39); clippy recount settling the R1-vs-R3 snapshots (§4). | **T1** | No `wave-06-t1.md` in-tree. GAP G37. |
| 3 | **T2 owed.** Adversarial set (bounds-None control, ridge re-run, mooshroom baby/bowl/shear×3, missing-assets boot, garbage pose envs) + **live natural-spawn demo** (`CASCADE_NATURAL_SPAWN=1 CASCADE_ANIMALS_LOG=1`, ≥3 min, ≥1 in-ring spawn logged w/ kind+pos + screenshot) + full pose set (§11.2) → `wave-06-t2.md`; ≥2 seeds for §7.3/§9 scenarios (§14.2). | **T2** | No `wave-06-t2.md`, no shots, no demo log in-tree. GAP G37/G41. |
| 4 | **PERF1/PERF2 owed (attempted-or-labelled, D-d).** Bound cert iff competitor-free + load1<2 window (poll ≥8 min; W5 pids 50795/202963 may differ — never touch foreign windows) else INCONCLUSIVE-contended; RD3 pin per landed runbook G4 (§3.11); spawn-tick µs + pose cost (PERF1). Bare/debug + legacy G5 attempt, 0-vs-natural FPS pair if window allows, >5% explained/reverted (PERF2). Absent attempt fails §14.4; labelled INCONCLUSIVE passes. | **PERF1 / PERF2** | No perf files in-tree. GAP G40. |
| 5 | **D2 owed.** TODO/KD final per spec §12: mooshroom MED semantics (shear-stays, drops-5, no-bucket), spawn RECALL list (weights/groups, sand/mycelium allowances, bat-in-all-biomes, bat-no-ceiling-rule KD), bat floor-clamp accept-as-KD (W5-R2-C3), hearts skipped (no particles until renderer waves), KD#27 amended (loaded-edge only), KD#20/#24 per arbiter outcome, KD#26 saddle stands, cert honest; plus R1/R2/R3 minors below as KD-or-fix. | **D2** | No D2 artifact in-tree. GAP G37. |
| 6 | **Safety + Verifier owed.** Safety: `check_public_tree.py --history` PASS, no-assets audit, F2/F5/F8 audit. Verifier: `gate.sh` default+`--release` stage tables verbatim → go/no-go (§14.1), settled recount vs 803. Integrator independent rebuild; no self-certification. | **Safety / Verifier** / integrator | Neither file in-tree; banner stays IN PROGRESS (§1). GAP G37. |
| 7 | **I7 verification owed (finishing at write time).** Settle `play.rs`, then R4 reviews and T1 runs `mc189-game`: compile (R2 observed the adapter `u8` error mid-flight; D1 greps `u16` now, §3.10), 15-arm dispatch exhaustiveness, envs-off bit-identical pin, pose-shot ready-line/exit behaviour vs harness. Any post-grep I7 edit is unrecorded here until R4. | **I7 → R4/T1** | D1 greps only; no run in-tree. GAP G38. |
| 8 | **I4 Batch-C integration file owed.** `crates/mc189-sim/tests/animals_wave6.rs` (§7.3: flat/pool/cave + bounds-rect-over-flat + 3-block ridge fixtures; mooshroom settle/wander/tempt296/breed/bowl/shear×3/bucket; confined-600t edge; ridge stall/cooldown/flat-control; determinism ×2 seeds incl. zero-new-draws pin) absent at D1 check. Unit pins cover much behaviour (R2/R3), but the file + its count are owed before §14.2 can be scored. | **I4** (serialized Batch C) / integrator | D1 listing: `tests/` holds only `animals.rs` + `animals_wave5.rs`. GAP G39. |
| 9 | **Bound + bare cert reruns owed (competitor windows).** Carried W5 G29 exception, now under D-d attempted-or-labelled: competitor-free window → RD=3 certifying walk (landed G4 rule, §3.11), RD=3 idle control, debug walk, legacy G5, clean 0-vs-showcase/natural pairs; restore pin (absent→absent). Oracles RD3/RD6 exact on W5 tree; no W6 cert attempt in-tree yet. | Integrator / window owners → **PERF** rerun | PERF1/2 pending (#4). GAP G40. |
| 10 | **Live arbiter captures owed.** `pose_shot.py` live run of the frozen 55-shot set (all 15 kinds × poses/yaws §3.9) **after I7 settles** — the §3.6 envs are grep-present now, so expected outcome is captures, not BLOCKED-ON-I7; plus natural-spawn demo (§14.3), mooshroom showcase-III shot + stew/shear log lines, and `compare_animals.py` → `wave-06-pose-report.md` with per-species verdict ×15 (PASS/FIXED-evidence/OPEN-KD; silent skip fails §14.3). Kind-token spellings vs I7 parser verified in tree by R4 (I8 note M-3). | **T2** (+ I8 report) | Harness + self-tests in-tree (§3.9); zero live shots in-tree. GAP G41. |
| 11 | **LOW model parts → screenshot arbiter (this wave's harness, verdicts pending).** Carried list: cow udder slab, chicken legs/col-36 line, sheep 2×6 strip + ears omitted, horn tilt Rz∓0.35 RECALL, baby head-ratio ×1.35 (field landed, 1.0 carried, §3.7), horse neck/muzzle/ears/tail placements + (80,0) plate + chestnut row-68 px, rabbit placements/hind-leg identities/44px remnant, bat wing remnant 107px, wolf body/tail split + tail-droop-by-health (now wired in play, §3.10), ocelot snout omission + FR/BR leg anomaly, pig snout (HIGH, excluded), squid (capture-only, clean 1208/1208). Current dispositions are doc-only skips with recounts (§3.7); the capture/extent verdicts (FIXED-evidence or OPEN-KD per part) are owed — W6 claims plausible models, not pixel parity, until they land. | **T2/I8 arbiter** → I5/I6 fixes if proven | §3.7; `wave-06-animals.md` all-LIMIT placeholder table. GAP G42. |
| 12 | **R3/R4 minor doc corrections — status.** **LANDED:** rabbit header 864/34 → **854/898, 44px** (`model_rabbit_squid_bat.rs:35,49`, D1 grep; geometry untouched); horse chestnut **4627** caveat + 15+3 count (`model_horse_wolf_ocelot.rs:27-38`, D1 grep; geometry untouched, R3 §B6 diff-verified). **Still open:** stale "×1.35 cannot be expressed" line (`model_cow_chicken.rs:55`, D1 grep; R3 nit); `wave-06-animals.md` PENDING-I7 markings now stale vs I7 tree (R4 adjudication, §3.9); PreyAttack target-loss docstring (R2-1, §3.4). | Integrator / I8 / R4 | D1 greps this pass. GAP G44. |
| 13 | **Wave-2 closeout addendum still owed (CARRIED G22).** D1 re-read `wave-02-log.md` head this pass: banner still **"IN PROGRESS — exit gate NOT met"** (`:7-11`, "banner stays IN PROGRESS until the Verifier…"). The PROGRESS Wave-2 row (PASS-WITH-WAIVER) does not close the log banner. Append the closeout (banner flip ref `a045cfc`, verbatim verdict harvest, unsupplied items SESSION-ONLY-UNRECOVERABLE) remains owed; neither closed nor re-adjudicated by this log. | Wave-3 D1 addendum pass / integrator | `wave-02-log.md:1-22` read by D1 this pass. GAP G43 (carried G22). |
| 14 | **Reviewer minors register (all non-blocking, none hidden).** R1: N1 self-referential bit-identical test, N2 synthetic `fits_in_texture` caps. R2: R2-1 PreyAttack reset unreachable via scheduler (docstring), R2-2 frozen-clock test gap, R2-3 exact-edge/degenerate-z test gaps, R2-4 health-guard note. R3: spec §1.3 "5 colours"→4 erratum (docs correct), §9.4 jungle-edge shorthand vs table (code follows table), land-scan build-limit adapter obligation. Dispositions KD-or-fix owed to D2/integrator (spec §12). | **D2** / integrator | `wave-06-r1.md` notes; `wave-06-r2.md` register; `wave-06-r3.md` closing notes. GAP G45. |
| 15 | **Carried W5 live items folded into #10/#11.** W5 §15.3 remainder (live tempt-follow frames, live panic/graze, wolf-tame live frame, bat-hang live fixture) is not separately closed by any W6 file; the W6 pose set (walk/graze/sit/hang/fly/swim poses §3.9) + natural-spawn demo are the vehicle — T2 successor / integrator to capture or formally transfer. Bat floor-clamp (W5-R2-C3) decision rides D2 (#5). | **T2 successor** / D2 / integrator | `wave-05-log.md` §5 #9/#10/#12. GAP G41/G42. |

## 6. Decisions log

1. **Single entity atlas at pitch 128, 43 sprites (spec §4).** Mooshroom
   inserted sorted → 44 cells → 7×7 → **1024²** canvas, one upload —
   identical canvas to W5's 42-sprite atlas. Oversize `Skip`+record and
   soft-skip/`missingno` frozen; block path diff-empty (R1 §A6). Per-mesh
   `tex_w/tex_h` handles mooshroom 64×32 natively. Production pitch-128
   call site already I7's since W5.
2. **Mooshroom caps = ∅, painted-only (pixel gate, spec §8.1/§15 R-5).**
   Caps ship only if colour-supported; R3's recount shows zero unclaimed
   alpha (1637/1637 unfold coverage, sole stray (63,0) inside the udder
   unfold) and no distinct cap painting on the body-top rect — so no
   `PART_MUSHROOM_*` boxes are emitted despite I2 freezing the ids. A
   painted-only mooshroom is the acceptable gated outcome, recorded as KD,
   never silent (§3.5).
3. **Shear ⇒ stays mooshroom, repeatable (MED override, spec §6.3/§15
   R-1).** Adult + shears-359 → `MooshroomSheared{false}` + queued `Shear`
   event, **no persistent state** (no regrow timer — documented
   simplification KD), kind unchanged, repeatable ×3 pinned. This
   **explicitly overrides** the W4 §13 sketch "shear ⇒ cow" (which may
   reflect Bedrock/pre-1.8 behaviour; KD-wire). Frozen confidences:
   bowl→stew HIGH, drops-5-red MED, stays-mooshroom MED, no-bucket
   (cow-only `NotApplicable`) MED. Lightning red↔brown conversion is
   1.13+ (absent in 1.8.9; →cow is Bedrock) with no lightning system —
   deferred entirely.
4. **Spawn director separate RNG stream (F5, spec §3.5/§9.2).** The
   director owns a private `JavaRandom` (`SpawnDirector::new(seed)`);
   play seeds it `seed ^ 0x53504157` (§10.2). All attempt/pick/group/
   member/variant draws stay on that stream; **zero draws at cap**, no-draw
   min==max groups, ≤3 member retries, leader-invalid abort, variants
   post-validation only — order frozen and seed-pinned (R3 §B2/B5). The
   single documented exception: a director-spawned chicken's egg timer
   draws from the `AnimalWorld` stream inside `spawn_with_variant` (as
   any caller-side `spawn()` does). Env-off (`CASCADE_NATURAL_SPAWN`
   unset) ⇒ director unused, zero draws, bit-identical (R4 to pin).
5. **Edge guard = loaded-bounds only (spec §7.1/§15, amends KD#27).**
   `WanderLand`/`HopMove` repick+stop on `ahead_out_of_bounds` exactly as
   on `ahead_blocked`, but bounds are the **loaded-desired-chunk rect
   computed every tick** in play (§10.2) — animals can still fall at
   loaded-terrain cliffs (vanilla). This is the W6 answer to the W5
   pig-void-fall observation (W5 G34): guard against leaving the loaded
   area, not against in-world edges. `tick()` (no bounds) is bit-identical
   to W5.
6. **PreyAttack zero-draw stall (KD#28, spec §7.2).** Wolf/ocelot rows swap
   `AttackOnCollide`→`PreyAttack` at identical indices (hostiles keep the
   verbatim `entities.rs` goal): strict epsilon 0.05 progress test,
   trigger on the 201st non-progress tick, 100t suppression with dual
   cooldown clocks, delegation skipped on the trigger tick, **zero RNG
   draws** on all paths (strongest pin: 300-probe interleave, R2 §B3).
   This closes the W5-T2 live observation (wolf never killed a rabbit in
   ~10k seed-7 ticks — ridge stall now provokes give-up + cooldown instead
   of permanent pushing), subject to T2's ridge re-run (#3).
7. **Horse ride deferred to Wave 39+ (carried, spec §9.3/W5 Decision 3).**
   W6 adds mooshroom + natural spawn + pose-shot around horses but no
   mount/passenger/camera/input coupling: saddle remains state-only for
   the horse family (no saddle texture exists; pig saddle overlay is the
   emitted exception), skeleton/zombie `NotApplicable` for tame/saddle.
   The Wave-39 mechanics wave owns riding.
8. **Arbiter coarse-by-design; doc-only Batch-C2 (spec D-c/§11.3/§§8.2,9.5).**
   Screenshot verdicts = silhouette aspect (±15% RECALL-LOW tripwire) +
   palette match, never pixel-diff vs Mojang (F1). Geometry fixes require
   harness/extent proof; on current PIL evidence every LOW item's
   disposition is **skip-documented with recounts, zero `PartBox` edits**
   (§3.7) — tripwire exceedance for horse/wolf is a flag for captures, not
   proof. Fine truth stays PIL unfolds + Rust zero-pose extents (§11.3b).
9. **Carried spec decisions (unchanged this wave):** F1–F8 (§1); natural
   spawn env-gated OFF by default (D-a — persistence/save waves own
   default-on; cert/FPS scenes gain no animals); water cap **5** (tree
   value over brief's 15, R-6); **red mooshroom only** in 1.8.9 (brown +
   lightning deferred, Decision 3); bat has **no ceiling rule** in the
   director (KD, §9.3) and bats are rare on the surface by construction
   (R-4, honest); love hearts skipped (no particle system — renderer
   waves own it, D2); stage caps from loaded r≤6 are smaller than vanilla
   289 (creature cap ≲4 at r≤6 — R-3, fixtures primary, demo may fill
   slowly); single-home `MOOSHROOM_PARAMS` re-export only (F8).

## 7. Wave 7 readiness (foundation cont., then renderer Waves 9–18)

Readiness means: Wave 6's gate items close (§1/§5) **without** pulling
Wave-7+ scope forward, on the frozen contracts — `can_despawn` RNG contract,
`MOB_TABLE`, `move_entity`, block/entity atlas layouts, `Vertex`/
`Renderer` additive-only growth, the director's own-stream contract (F5),
single-home params (F8), pitch-128 entity atlas, layer semantics (W5
Decision 2), and the `interact()`/event surfaces (I7/I8 exhaustive-match
owners updated per new variant — `Stewed`/`MooshroomSheared` already wired
in-tree per §3.10, R4 to verify).

**Wave 7–8 (plan: foundation cont.; next spec decides — not this wave):**
close the carried foundation debt in the order the §5 register presents
it — R4/T1/T2 verdicts on the settled W6 tree, PERF1/2 attempts
(attempted-or-labelled per D-d) in the first competitor-free window,
D2/Safety/Verifier sign-off with the 803+ recount, the §7.3 integration
file (G39), and the live arbiter package (G41/G42) converted to
FIXED-evidence or OPEN-KD per LOW part. The W6 harness (pose sets,
compare thresholds, extent pins) is the standing tool for any later
model claim — reuse it rather than re-deriving a fifth arbiter.

**Waves 9–18 (renderer; per plan sketch + carried GLITCHHUNT tickets):
texture filtering/gutter** (atlas filter flip-flop / no-gutter — gutter
texels at pitch boundaries interact with the frozen NEAREST entity path),
**translucent sort** (insertion-order ticket — the alpha-ordered pass the
entity/overlay layers will eventually need), **eviction** (unbounded
retention ticket), **near-plane/depth precision** (depth_mask/clear-order
follow-ups). These land on the frozen `Vertex`/`Renderer`/atlas-layout
contracts above; W6's entity atlas (43 sprites, `Skip` policy) and
mooshroom/overlay geometry are inputs to, not blockers of, that work.
Hearts/particles (skipped in W6 Decision 9) belong to the renderer waves'
particle ownership, as D2 records.

**Still required before Wave 7 opens (all unchecked at log time):**
R4/T1/T2/PERF1/PERF2/D2/Safety/Verifier landed (§5 #1–6) with `gate.sh`
default+release exit 0 on the settled tree and the ≥803+W6 recount
confirmed; I7 settled + R4-verified (G38); `animals_wave6.rs` landed and
green ≥2 seeds (G39); bound/bare cert attempts recorded CERTIFIED or
INCONCLUSIVE-contended, never absent (G40); live pose set + natural-spawn
demo + pose-report ×15 verdicts in-tree (G41/G42); R3 doc corrections
residuals + R2-1 docstring closed or KD'd (G44/G45); integrator
independent rebuild + tally + countersign. Wave-2 addendum (G43/G22)
remains owed docs debt in parallel.

Already in place (reviewer-verified unless noted): pitch-128 atlas, 43
sprites, blocks bit-identical (I1/R1); model core `head_scale` +
mushroom ids (I2/R1); mooshroom sim + bounds bridge (§3.3, I3/R2);
edge guard + `PreyAttack` + successor test (§3.4, I4/R2); mooshroom
model caps∅ gated (§3.5, I5/R3); spawn director + 61-id table (§3.6,
I6/R3); arbiter doc-only dispositions + extent pins (§3.7, I5/I6/R3);
mooshroom sound row (§3.8, I8 — R4 pending); pose/compare harness +
self-tests agent-reported PASS (§3.9, I8); `play.rs` W6 surfaces
grep-present (§3.10, I7 — UNVERIFIED); runbook G4 parameterized (§3.11,
carried W5 G30 closed).

## Appendix — evidence snapshot (2026-12-15, D1 read-only checks)

- Docs read in full: `docs/waves/wave-06-spec.md`, `wave-06-r1.md`,
  `wave-06-r2.md`, `wave-06-r3.md`, `wave-05-log.md` (template +
  G28–G36/G22 carry), `docs/PROGRESS.md` (tally line + wave rows), and
  `wave-02-log.md` head (`:1-80`) + `wave-02-fps-runbook.md` §8.2
  (`:535-594`). Scoped greps by D1: `play.rs` (`SPAWN_ANIMALS3`/
  `NATURAL_SPAWN`/`POSE_SHOT`/`pose_override`/`Stewed`/`MooshroomSheared`/
  adapter `u16`/`walk_bounds`/`health_frac`/clamped-log/prune — line
  refs in §3.10); `animal_sounds.rs` mooshroom rows (`:42-932`, §3.8);
  `model_rabbit_squid_bat.rs` 854 (`:35,49`); `model_horse_wolf_ocelot.rs`
  chestnut 4627 (`:27-30`) + arbiter block (`:78-108`); stale
  `model_cow_chicken.rs:55` ×1.35 line; `tools/pose_shot.py`/
  `compare_animals.py` headers + `--self-test` sites; `wave-06-animals.md`
  harness/PENDING-I7/self-test lines (`:9-228`); runbook `1137728`
  (`:247/:323/:476/:565/:635`).
  Directory listings verified: `docs/waves/` holds **no**
  `wave-06-r4.md`, `wave-06-t1.md`, `wave-06-t2.md`, `wave-06-perf1.md`,
  `wave-06-perf2.md`, `wave-06-safety.md`, `wave-06-verifier.md`,
  `wave-06-pose-report.md`, or D2 files at log time (it does hold
  `wave-06-animals.md`); `crates/mc189-sim/tests/` holds only
  `animals.rs` + `animals_wave5.rs` (**no `animals_wave6.rs`**). No cargo
  run, no python run, no live game run, no code edit, no commit by D1;
  the only file written is this log.
- Evidence gaps found by D1 (Wave-2 G6–G14, Wave-3 G15–G23, Wave-4
  G24–G27, Wave-5 G28–G36 stand as recorded in their logs; G22 carried
  at §5 #13):
  - **G37** — No R4, T1, T2, PERF1, PERF2, D2, Safety, or Verifier files
    in-tree; exit items 1/2/4 (§1) unsigned. T1/Verifier settled recount
    vs 803 is the first outstanding gate step (§4). Includes the
    workspace-total UNVERIFIED state: no total is claimed anywhere here.
  - **G38** — I7 landed-in-tree but UNVERIFIED: `play.rs` W6 surfaces
    grep-present (§3.10) with the R2-observed adapter error corrected at
    the site (`u16`, `:1165`), yet no `mc189-game` compile/test run, no
    R4 verdict, and no envs-off bit-identical pin exists in-tree. I7 was
    finishing at write time; post-grep edits are unrecorded until R4.
  - **G39** — `tests/animals_wave6.rs` (§7.3 Batch-C integration file)
    absent; successor edit in `tests/animals.rs` landed (R2 §B6). §7.3
    scenarios are unit-pinned piecemeal (R2/R3) but the file, its
    fixtures (pool/cave/ridge/confined-600t), and its test count are owed
    before §14.2 scoring.
  - **G40** — Bound/bare certification: no W6 PERF attempt in-tree
    (carried W5 G29). Under D-d a competitor-blocked INCONCLUSIVE passes
    §14.4 and an absent attempt fails it — as of this log no attempt has
    been recorded either way. Runbook G4 text is landed (§3.11); oracles
    were exact on the W5 tree. Host-condition block, competitor windows
    owed.
  - **G41** — Live §14.3 package entirely unrun: pose-shot live set
    (55 shots), natural-spawn demo (≥3 min, in-ring spawn + screenshot),
    showcase-III shot + stew/shear logs, `wave-06-pose-report.md` verdicts
    ×15. Harness self-tests PASS agent-reported (§3.9); I8's probe predated
    I7 (NO-READY-LINE). No live frame exists in-tree for any W6 live claim.
  - **G42** — LOW model parts carry doc-only skip dispositions (§3.7);
    live/extent arbiter verdicts (FIXED-evidence or OPEN-KD per part,
    §14.3) pending. Includes baby ×1.35 (field landed, 1.0 carried),
    wolf tail-droop live (health now wired in play, capture owed), and
    the W5 §15.3 live remainder folded in at §5 #15.
  - **G43** — **G22 carried:** `wave-02-log.md` banner still IN PROGRESS
    at head (`:7-11`, D1 read this pass). Closeout addendum (banner flip
    ref `a045cfc`, verdict harvest, SESSION-ONLY-UNRECOVERABLE items)
    still owed; PROGRESS Wave-2 row does not close it.
  - **G44** — Minor doc corrections split: rabbit 854/44 and chestnut
    4627/15+3 **landed** (D1 greps, §3.7); still open — stale ×1.35
    "cannot be expressed" (`model_cow_chicken.rs:55`), `wave-06-animals.md`
    PENDING-I7 markings stale vs landed I7 (R4 adjudication), PreyAttack
    target-loss docstring (R2-1). None affect geometry or counts.
  - **G45** — Reviewer minors register open for D2/integrator: R1 N1/N2,
    R2-1..R2-4, R3 notes (spec colour-count erratum, jungle-edge
    shorthand, build-limit adapter obligation) — each documented in its
    verdict file (§5 #14), none load-bearing on current evidence.
  None of these were filled by invention; each is assigned an owner in
  §2/§5/§7, and anything D1 could not verify from files is flagged
  above — chiefly I7's unverified landing (G38), the absent §7.3 file
  (G39), the unrun live package (G41), and the unclaimed workspace
  recount (G37).
