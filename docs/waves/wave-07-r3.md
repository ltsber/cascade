# Wave 7 — Reviewer R3 verdict (I5 tools + I6 bridge tests)

- **Role/scope:** R3 per `docs/waves/wave-07-spec.md` §12 ("R3 I5+I6:
  own-window-only, delay placement, two-bg synthetics, F1/F2 hunks
  doc-only; tests use real bridge, ≥10 tests"), auditing I5 (§8) and
  I6 (§9) against the frozen decisions/invariants (§1–§2). Spec §R3 in
  the brief maps to §12 R3 + §8 (I5) + §9 (I6) in this file's numbering.
  Read-only audit; this file is the only write. No commits.
- **Tree audited:** HEAD `40120c8` + the uncommitted Wave-7 batch
  (I5 tool/doc hunks and new `crates/mc189-sim/tests/animals_wave6.rs`
  present). Tool/doc diffs measured with `git diff -p` vs HEAD.
- **Method:** full reads of `tools/pose_shot.py`,
  `tools/compare_animals.py`, `docs/waves/wave-06-animals.md`,
  `crates/mc189-sim/tests/animals_wave6.rs`; targeted greps
  (present-delay, pid-match/elimination, scene-backgrounds, thresholds,
  PENDING-I7 strings, play.rs envs/tokens, coat chain); gates below.

## Gate results (this audit, run 2026-12-15)

| Command | Result |
|---|---|
| `python3 tools/pose_shot.py --self-test` | **40 PASS, 0 FAIL**, exit 0 |
| `python3 tools/compare_animals.py --self-test` | **18 PASS, 0 FAIL**, exit 0 |
| `python3 tools/pose_shot.py --present-delay -1` / `--present-delay nan` | both **exit 3** (`ERROR: --present-delay must be >= 0`) |
| `CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp cargo test -p mc189-sim --test animals_wave6 --offline` | **11 passed, 0 failed** |
| `CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp cargo clippy -p mc189-sim --all-targets --offline -- -D warnings` | **clean, exit 0** (stricter than required: includes test targets) |
| Extra rabbit-context check: `cargo test -p mc189-sim --test animals_wave5 rabbit_hop_arc_airborne_phases_and_displacement --offline` | **1 passed** (see B-rabbit note) |

---

## A) I5 — Tools (§8): **PASS**

### A1. `pose_shot.py` present-delay — PASS

- **Default 1.6 per spec:** `DEFAULT_PRESENT_DELAY = 1.6`
  (`pose_shot.py:94`); parser `--present-delay type=float
  default=DEFAULT_PRESENT_DELAY` with help citing W6-T2 (ready line
  precedes first present on a contended display; stock ≥19/55
  defective, 1.5 s runner 55/55; 0 = legacy) (`:594-603`); module doc
  likewise (`:11-16`).
- **Sleep placement:** in `take_shot`, after the ready-match check
  (`ready_matches` false → `READY-MISMATCH` return, `:382-386`) and
  before Phase 2 winid resolution (`:396`): Phase 1b comment +
  `present_delay_sleep(proc, args.present_delay, deadline)` at
  `:388-392`. Exactly spec §8 ("slept after ready-match before winid
  phase").
- **Chunked settle semantics:** `present_delay_sleep` (`:305-318`)
  sleeps in 0.1 s slices, polls the child each slice and breaks on
  child exit, caps the end at `min(start+delay, deadline)`, and
  `delay <= 0` returns `0.0` (legacy). Verified by reading and by an
  ad-hoc probe (stub proc exiting after 3 polls, requested 30 s →
  slept 0.20 s; `inf` delay bounded by deadline). Self-test covers
  live/deadline/zero branches (`:558-566`) but its stub never exits —
  minor coverage gap only; the exit branch is correct by inspection
  (`:315-316`) and by the probe above.
- **Recorded in result dict:** `present_delay_requested_s` and
  `present_delay_s` (rounded actual) at `:393-394`, assigned before
  the winid phase so they survive later capture failures; OK detail
  string also reports slept/requested (`:432-434`).
- **Negative/NaN rejected exit 3:** `if not args.present_delay >= 0`
  (also rejects NaN) → stderr + `return 3` (`:624-627`), live-verified
  for `-1` and `nan` (table above). Trivial note: validation sits
  after the `--self-test` return (`:622-623`), so a combined
  `--self-test --present-delay -1` invocation would not exercise it;
  the live-shot path validates before any display/binary work.
- **Pid-match discipline unchanged (own-window-only):** the diff
  touches no targeting code. `resolve_own_winid` (`:230-242`) still
  returns a window only when `w["pid"] == pid` matches exactly one
  window; >1 candidates → ambiguous `None`; none → `None` (no
  fallback). Grep for `eliminat` in the file: zero hits; no
  elimination-only / sole-remaining-window targeting was added
  anywhere (diff hunks are delay + docs only). Cleanup still verifies
  `pgid == proc.pid` before `killpg` (`:261-302`, untouched).
- **Self-test:** 40 PASS (run above), including the 6 new delay
  checks at `:543-566` (default 1.6, explicit 0, explicit 2.5,
  sleep-≈requested, 0 no-op, deadline stop). Spec §8's
  BLOCKED-ON-I7 strings (`:29,:346` in W6) are replaced — status note
  (`:32-39`) and NO-READY-LINE detail (`:372-377`) now state the envs
  landed W6 I7. Grep `BLOCKED-ON-I7` in `tools/`: zero hits.

### A2. `compare_animals.py` F1 + scene backgrounds — PASS

- **F1 `horse_black` palette — chain verified end-to-end:**
  pose specimen spawns `spawn_with_variant(params, spawn_pos, baby, 0, 0)`
  (variant 0) at `play.rs:2675`; render picks
  `horse_coat_model(state.variant, ...)` (`play.rs:1613`) →
  `horse_model(horse_coat_texture(coat), ...)`
  (`model_horse_wolf_ocelot.rs:525-526`) → `HORSE_COAT_TEXTURES[0] =
  "entity/horse/horse_black"` (`:226-227`, pinned by
  `horse_coat_texture(0)` assert at `:1046`). `TEXTURES["horse"]`
  is now `"entity/horse/horse_black"` with the F1 comment (`:92-96`);
  no `horse_brown` mapping remains for horse. Brown is coat 1
  (`:228`) — present only if a variant-1 specimen were shot, which
  the pose harness never spawns.
- **`scene_backgrounds` = median top-3/bottom-3 ROI rows:**
  `scene_backgrounds` (`:259-279`) takes `roi_bounds`, samples only
  ROI columns `x0..x1`, per-channel medians of rows
  `y0..y0+3` (top/sky) and `y1-3..y1` (bottom/ground), reusing the
  pre-existing `_median`. `corner_median_bg` is gone (function
  deleted in diff; only prose references to the old W6 behaviour
  remain).
- **Both-background foreground logic, shared:** `is_foreground`
  (`:282-290`) returns foreground iff RGB distance exceeds
  `MASK_DIST` (24) from **both** backgrounds (`dist² <= 24²` against
  either → background). Used by both `silhouette` (`:312`) and
  `palette_match_frac` (`:349`, via `sil["bgs"]` at `:338`); the
  silhouette dict key is renamed `bg`→`bgs` (`:300-303,:329`) — no
  `sil["bg"]` remains (grep). Report wording updated (`:488-491`,
  plus the verdict footer `:509-512` dropped its PENDING-I7 premise).
- **Thresholds unchanged:** diff shows no value changes —
  `ASPECT_TABLE` untouched (no hunk), `ASPECT_TOL = 0.15` (`:81`),
  `MASK_DIST = 24` (`:107`, comment only), `ROI_*`/`MIN_MASK_PX`
  (`:108-110`), `PALETTE_FACTORS/TOL/PASS_FRAC` (`:112-114`) all as
  before. Spec §8 "thresholds unchanged" met.
- **Self-test:** 18 PASS (run above), including the new two-tone
  sky/ground synthetic (subject straddling the skyline; asserts
  `scene_backgrounds == (sky, ground)`, both-bg `is_foreground`,
  front mask == 71×100 subject px — not the 120×140 ROI — and aspect
  within ±15%) and the F1 synthetic black-coat horse PASS
  end-to-end (`:600-646`). Existing uniform synthetics still pass,
  as spec required.

### A3. `wave-06-animals.md` F2 sweep — PASS

- **No stale strings in scope:** grep `PENDING-I7|BLOCKED-ON-I7` in
  `docs/waves/wave-06-animals.md` → **zero**; in `tools/` → **zero**
  (tool premise strings in both files were swept too: pose_shot
  status/detail, compare footer + missing-shots-dir error). Repo-wide
  grep still finds the strings only in historical W6 records
  (`wave-06-log.md`, `wave-06-r4.md`, `wave-06-verifier.md`, `TODO.md`)
  — dated history, not operative premises, and outside the §8 F2
  hunk list. Also confirmed landed: no "specced, not in tree" /
  "absent" env claims remain in the doc.
- **Env wording accurate vs `play.rs`:** header/sources now state
  LANDED-I7 W6 Batch C, grep-verified W7-I5 (`:3-12`, `:21-25`, conf
  key `:28-31`); §4 natural-spawn wiring LANDED-I7 with the exact
  director expression `seed ^ 0x5350_4157` (`:143-149` vs `play.rs:2751`
  — same value, underscores only) and walk-bounds rect from the
  loaded set (vs `walk_bounds_for_loaded_chunks` `play.rs:1209`,
  used at `:3222`); §5 env table (`:167-174`) matches tree:
  `CASCADE_POSE_SHOT` parse (`play.rs:2558`, `:1329-1340`) + ready
  line in `new()` (`:2682-2686`, doc `:176-177`), `CASCADE_POSE`
  (`:2570`) applied via `pose_override` in the render loop
  (`:3385`, doc `:164-165`), `CASCADE_POSE_YAW_DEG` (`:2571`),
  `CASCADE_POSE_SHOT_EXIT_TICKS` default 40 / 0 = never
  (`:1350-1354`, gate `exit_ticks > 0` at `:3808` — doc `:172`
  exact), `CASCADE_SPAWN_ANIMALS3=1` showcase-III (`:2552,:2652-2653`),
  `CASCADE_NATURAL_SPAWN=1` default off (`:2555`). §6 harness prose
  updated for present-delay, scene backgrounds, 40/18 self-test
  counts (both live-verified above), T2 delay-runner captures and
  the artefact-proven W6 FAIL×15 (`:183-250`) — all consistent.
- **M-3 resolved note present and correct:** `:289-293` —
  `POSE_KIND_TOKENS` (15 lowercase, snake_case `skeleton_horse`/
  `zombie_horse`, `play.rs:1307-1323`) exactly matches harness
  `KINDS` (`pose_shot.py:66-70`, same order/spelling), pinned by
  `pose_shot_token_table_15_kinds_and_garbage` (`play.rs:6011`).
- Minor non-blocking observations (outside the §8 F2 hunk list,
  both dated/historical in form): §8's closing "carried … pending
  the §11.3 arbiter" (`:275-276`) and §9 M-2's dated "fails to
  compile (observed 2026-12-15)" (`:283-288`) were not swept; M-2's
  breakage is in fact fixed in tree (wave5 tests compile/pass —
  see gate table). Optional integrator touch-up; neither affects
  the env/M-3 wording audited here.

**I5 overall: PASS** (§8 accept met: both `--self-test` PASS —
40 and 18 — delay placement/default/validation correct, pid-match
untouched, F1 chain proven, two-bg logic shared, thresholds frozen,
F2 strings gone in scope).

---

## B) I6 — `tests/animals_wave6.rs` (§9): **PASS** (spec §9 list; see rabbit note)

### B0. Bridge-not-fake discipline — PASS

Every test drives the real `AnimalWorld` bridge: `spawn_animal`
installs the production `species_scheduler(state.params)` and
`persistence_required = true` (`:101-107`); ticks go through
`w.tick` / `tick_with_input` (`:109-125`), where `tick` is the
bridge shorthand over `tick_with_input` with `walk_bounds: None`
(`animals.rs:1134-1149`). Grep finds **no** direct `AiContext` /
goal-`tick` usage in the test file — no goal-only fakes. Two
documented, justified fixture exceptions, neither vacating the
unit under test:

- Ridge prey sheep spawns with an empty scheduler (`:479-480`) —
  the wolf is the unit under test and a wandering prey would reset
  the stall tracker by decreasing distance; the test asserts the
  prey stays exactly stationary every tick (`:519-523`), so the
  fixture assumption is itself pinned.
- Breed growth uses `debug_set_growth_left` (`:271,:277`) to inject
  mid/end growth times instead of ticking 24 000 times; the
  `GrownUp` event and scale asserts still run through the bridge
  tick (`:278-286`).

11 tests present (spec §9's (1)–(10), with (9) split in two); all
11 pass (gate table). Per-test audit:

### B1. Mooshroom settle/wander 200 t — PASS (loose bounds noted)

`mooshroom_settles_and_wanders_flat_200_ticks` (`:159-190`): asserts
grounded at y=64.0 with `on_ground` **every** tick, `kind ==
Mooshroom`, health 10.0, net XZ displacement > 1.0 and
`walk_phase > 2×5.2` after 200 ticks on the production scheduler.
Non-vacuous (a non-wandering or airborne mooshroom fails), though
the bounds are loose against the measured values recorded in the
comment (net 25.63, phase 176.90 at `:171`) — a severe wander
regression (net ≈2) would still pass. Minor pin-strength note only.

### B2. Tempt 296 closes to stop band — PASS

`mooshroom_tempt_wheat_closes_to_stop_band` (`:192-214`): player
10 blocks east holding wheat (296); asserts the exact measured
close tick `t == 31` and resting distance in the stop band
(1.5, 2.0] (measured 1.8625). Exact-tick pin — strong.

### B3. Breed → Born / growth / cooldown — PASS

`mooshroom_breed_born_growth_cooldown_full_cycle` (`:216-287`):
both parents `FedLove{consume:true}` + `love_ticks == 600`; next
tick exactly one `Born{Mooshroom}`; baby `is_baby`, kind Mooshroom,
position exactly the parents' midpoint, `parent_id == Some(a)`,
`growth_left_ticks == 24000`, progress 0.0, height 0.65 (scale 0.5);
parents' love consumed and `breed_cooldown_ticks ==
BREED_COOLDOWN_TICKS` (constant pinned `== 6000`); re-feeding
blocked (`None`, love stays 0); injected halfway (12000) gives
progress 0.5 / height 0.975; timer end emits `GrownUp`, adult,
progress 1.0. Full spec (3) row, exact values throughout.

### B4. Bowl 320 → Stewed + Milked — PASS

`mooshroom_bowl_stews_and_queues_milked` (`:289-311`): pins
`ITEM_BOWL == 320`, interact → `Stewed{consume:true}`, next tick
exactly one `Milked{cow}` queued, kind/health unchanged. Spec (4).

### B5. Shears 359 ×3 → MooshroomSheared ×3, stays Mooshroom — PASS

`mooshroom_shears_thrice_stays_mooshroom` (`:313-343`): pins
`ITEM_SHEARS == 359`; three iterations each assert
`MooshroomSheared{consume:false}`, a queued `Shear{cow}` event on
the following tick, kind still Mooshroom, `!sheared`,
`wool_regrow_ticks == 0`, health 10.0. Spec (5) exactly.

### B6. Bucket 325 → NotApplicable adult + baby — PASS

`mooshroom_bucket_not_applicable_adult_and_baby` (`:345-366`):
pins `ITEM_BUCKET == 325`; adult and baby both `NotApplicable`;
following tick queues no `Milked`; both animals still present.
Spec (6).

### B7. WalkBounds confined 600 t (+ probe-ahead comment) — PASS

`walk_bounds_confined_600_ticks_stays_in_rect_and_moves`
(`:381-433`): bounds −4..4 (`:372-379`); 600 ticks of
`tick_with_input(..., Some(bounds))` asserting **every tick**
centre-in-rect+0.25 and grounded at y=64; max spawn distance
> 2.0 (measured 4.115, `:416-419`) proves real wandering; the
probe-ahead rationale is documented at `:383-390` (2.0-block probe
ahead of feet centre, repick step ≤ one walk step 0.21, hence the
+0.25 tolerance) as spec (7) requires. (`walk_phase > 0` at
`:428-432` is weak alone but redundant given the distance assert.)

### B8. None-bounds control exits, same seed — PASS

`walk_bounds_none_control_exits_rect_within_600_same_seed`
(`:435-455`): identical world/seed/spawn as B7, only
`walk_bounds: None`; asserts exact measured exit tick `t == 19`
and `t <= 600`. Clean controlled comparison — spec (8).

### B9. Ridge stall 201/100 arithmetic — PASS

`ridge_wolf_no_damage_200_then_cooldown_suppresses` (`:466-576`)
(second half of spec (9)):

- Wolf runs the production wild-wolf row; `PreyAttack` is row
  index 1 (`Swim, PreyAttack, WanderLand, …`,
  `animal_goals.rs:1680-1703`, slot `:1698`), pinned as
  `Some(1)` (`:462-464`). Wolf x ≤ 3.7 (ridge face x=4 minus
  half-width 0.3) asserted every tick; prey stationary (above).
- Tick arithmetic cross-read against `PreyAttack::tick`
  (`animal_goals.rs:1423-1438`): first targeted tick counts as
  progress (`last_dist = +∞` baseline), so the 201st consecutive
  non-progress tick (`since_progress > 200`, constants `:1291-1297`)
  lands on bridge tick 202, which arms
  `cooldown_until = tick + 100` and zeroes velocity without
  delegating. Hence measured/ asserted: still chasing at tick 200
  (`running == Some(1)`, health full 8.0 — asserted `:524-530`),
  first suppressed scheduler tick 203, resume tick 302
  (`(fs, rs) == (203, 302)` exact at `:549-553`), `rs − fs == 99`
  (99 suppressed scheduler ticks + the zeroing trigger tick =
  100 non-chase ticks, `:564-568`). The prompt's "201-trigger"
  is the 201st non-progress tick; bridge-tick 202 is correct and
  the test comment (`:543-548`) explains it accurately.
- Suppression-vs-target-loss: max wolf↔prey distance while
  suppressed ≤ 16.0 (aggro range) asserted (`:569-573`), inside
  the walled west compartment (`:63-94`), so suppression is
  observed as `running_goal != 1` with prey still in range.
  Zero `Attack{wolf→sheep}` events and sheep health 8.0 at
  tick 200 and at end of the 360-tick run. Spec (9) first half ✓.

### B10. Flat control kill ≤50 t, exact 2 hits — PASS

`flat_control_wolf_kills_sheep_within_50_ticks` (`:578-615`):
both animals on production schedulers (prey moves here, unlike
B9); counts only `Attack{amount: 4.0, wolf→sheep}` events;
asserts exact measured kill tick `t == 21`, `t <= 50`,
`attacks == 2` (two 4.0 hits = 8 hp sheep), and bridge removal
of the dead sheep. Spec (9) second half ✓.

### B11. Determinism twins, seeds 42/777 — PASS

`determinism_twins_mixed_species_seeds_42_777_600_ticks`
(`:621-659`): six species (mooshroom/pig/sheep/chicken/rabbit/
horse) on production schedulers, 600 ticks per run; for each of
seeds 42 and 777, twin runs must be bit-identical in
`(pos, yaw, walk_phase)` tuples (exact `assert_eq!` on f64/f32),
and every animal's `walk_phase > 70` (quoted minima: rabbit
79.30 seed 42, 71.40 seed 777 — a strong travelled check, not a
bare >0). Spec (10) ✓ (zero-draw pin stays W6 unit-level, as
spec'd).

### B-rabbit. Rabbit hop counts — NOT PRESENT in this file (spec-vs-brief discrepancy)

No dedicated rabbit hop-count test exists in
`animals_wave6.rs`: rabbit appears only as a determinism-twin
member (`:631`) with the `walk_phase > 70` bound above — there are
no airborne-tick / landing / crouch counters in this file (grep
`hop` hits only the ridge wolf's jump-assist comments). The
dedicated bridge hop-count cover lives pre-existing in
`animals_wave5.rs:195-248`
(`rabbit_hop_arc_airborne_phases_and_displacement`: airborne ≥20,
landings ≥3, crouch ≥20, max_y > surface+0.3, net >2.0, over
600 ticks, seeds 42/1234) and passes in the current tree (gate
table). Spec §9's enumerated list (1)–(10) does **not** include a
rabbit hop test for Wave 6 — so against the spec text this is not
a §9 failure, but against the R3 brief's parenthetical ("rabbit
hop counts") the wave6-file item is **FAIL-missing**. Flagged for
the integrator: either accept the wave5 cover as the hop-count
evidence (recommended — the behaviour is Wave-5 §7.1/§7.3, landed
and green) or require I6 to add a wave6 hop test; the 11-test
count and all spec-(1)–(10) scenarios are unaffected either way.

### B12. R2-1 PreyAttack docstring (animal_goals.rs) — PASS

Doc-only hunk (the 15-line diff touches comments only). The
tracker doc now reads (`animal_goals.rs:1322-1328`): "Losing the
target resets the tracker … — but only for direct `tick` callers:
the production scheduler never ticks this goal targetless,
because `can_use` delegates to the inner goal's target gate, so
in production the tracker simply goes stale while no target is
carried and the next targeted tick is judged against the last
targeted distance" — exactly the R2-1 correction spec §9 requires
(the stale "first tick after construction/target-loss starts from
+∞" phrasing was also fixed at `:1309-1310`). Code behaviour
unchanged (`reset_tracker` on targetless direct tick at
`:1416-1421` matches the new doc).

**I6 overall: PASS-WITH-NOTE** — spec §9 accept met (≥10 → 11
real-bridge tests, all green; clippy clean; R2-1 doc landed).
The single note is B-rabbit: hop-count assertions are absent from
`animals_wave6.rs` (present and passing in `animals_wave5.rs`).
If the integrator rules the brief's rabbit item binding on this
file, re-grade B-rabbit (and narrowly I6) **FAIL-missing-test**
per the R1 B5 precedent; on the §9 spec text as written, I6 passes.

---

## Summary

| Item | Verdict |
|---|---|
| A1 pose_shot present-delay (default/placement/settle/record/exit-3/pid-match/40 PASS) | **PASS** (self-test lacks child-exit stub; code + probe verified) |
| A2 compare F1 `horse_black` chain (play variant 0 → coat table [0]) | **PASS** |
| A2 compare `scene_backgrounds` both-bg shared helper, `bg`→`bgs`, thresholds frozen, 18 PASS | **PASS** |
| A3 wave-06-animals F2 strings gone (doc + tools), env wording vs play.rs, M-3 resolved | **PASS** (2 minor dated-historical leftovers noted, out of F2 hunk list) |
| **I5 overall (§8)** | **PASS** |
| B0 bridge discipline (production scheduler + AnimalWorld tick; 2 justified fixture exceptions) | **PASS** |
| B1 mooshroom settle/wander 200 t | **PASS** (loose >1.0/>10.4 bounds vs measured 25.63/176.90) |
| B2 tempt stop band | **PASS** (exact tick 31, band (1.5, 2.0]) |
| B3 breed Born/growth/cooldown | **PASS** (exact parent/midpoint/24000/6000 values) |
| B4 bowl / B5 shear ×3 / B6 bucket rows | **PASS** (exact outcome enums + queued events) |
| B7 WalkBounds confined 600 t + probe comment | **PASS** |
| B8 None-bounds control exact exit tick 19 | **PASS** |
| B9 ridge stall (trigger bridge 202 = 201st non-progress; suppressed 203–301; resume 302; health@200 full; 0 attacks) | **PASS** |
| B10 flat control (kill tick 21 ≤50, exactly 2×4.0 hits) | **PASS** |
| B11 determinism twins seeds 42/777 bit-identical, phase >70 | **PASS** |
| B-rabbit hop counts in wave6 file | **FAIL-missing in this file** — dedicated cover exists and passes in `animals_wave5.rs:195-248`; not a §9-listed item |
| B12 R2-1 docstring target-loss direct-tick-only | **PASS** |
| **I6 overall (§9)** | **PASS-WITH-NOTE** (PASS on spec §9; FAIL only if the brief's rabbit item is ruled binding on this file) |
| Gates: pose-shot self-test 40/40, compare self-test 18/18, animals_wave6 11/11, sim clippy `-D warnings` clean | **PASS** |
