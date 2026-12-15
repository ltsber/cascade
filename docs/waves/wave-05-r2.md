# Wave 5 — Reviewer R2 (I3 sim framework II + I4 goals II)

Repo: `/home/ltsber/minecraft-1.8.9-rust` @ HEAD `d924ce5` + uncommitted
Wave-5 tree. Scope read first: `docs/waves/wave-05-spec.md` §12 R2
(`:667-670`), §I3 (`:323-393`), §I4 (`:395-446`), §3 frozen signatures
(`:178-275`), §6.1 bridge (`:325-366`), §7.2 priority tables (`:425-442`).
Audit method: read-only full read of `animals.rs` (3403 lines),
`animal_goals.rs` (3008 lines), and the `AiContext` / `can_despawn` /
`AttackOnCollide` sections of `entities.rs`; `git diff -p HEAD` segment
diff for `entities.rs` (additive-only proof); live test + clippy runs
(`CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp … --offline`).
No code was modified by this review; this file is the only write. No commit.

## Verdict summary

| Item | Verdict |
|---|---|
| A1 — `AnimalKind` 14 kinds, spawn ids, `SpeciesParams` §3.1 appended fields/order/defaults + §3.5 tables | **PASS** |
| A2 — `AnimalState` §3.2, `AiContext` §3.3, events, `InteractOutcome`, `tick_with_input`/`tick`, `spawn_with_variant`, render-state additions | **PASS** |
| A3 — Bridge §6.1: probes, target priority, sitting skip, movers + hang snap, damage, teleport, despawn draws | **PASS** (observations O1–O3) |
| A4 — Breeding sweep §6.1.7 | **PASS** (test gap O4) |
| A5 — `interact()` precedence §6.3 incl. horse food-roll dominance | **PASS** (observation O5) |
| A6 — Growth continuous scale §3.2 | **PASS** |
| B1 — §7.2 scheduler tables (counts + indices, wild and tamed rows) | **PASS** |
| B2 — New goals semantics (`HopMove`, `AvoidPlayer`, `FollowOwner`, `MateNear`, `SquidSwim`, `BatFlutter`) | **PASS**, except B3 |
| B3 — `BatFlutter` floor clamp | **CONDITIONAL** (documented deviation C3) |
| B4 — Prey wiring via existing `AttackOnCollide`; killer-bunny inconsistency | **CONDITIONAL** (spec-owned flag C2, documented by I4) |
| B5 — §7.3 Batch-C integration deliverable (`tests/animals_wave5.rs` + `follow_parent_inert` update) | **FAIL** — deliverable absent (condition C1) |
| **R2 overall** | **CONDITIONAL** — conditions C1–C3 below |

I3 code conforms to every frozen signature and bridge rule audited. I4 goal
code and scheduler tables conform; the conditions are (C1) missing
Batch-C integration evidence, (C2) a spec-owned killer-bunny contradiction
that must be decided before any killer-bunny behaviour is claimed, and
(C3) the documented bat floor-clamp omission that needs integrator
acceptance or a probe. None of C1–C3 is a hidden defect: each is visible in
the landed code/docs, and C2/C3 are flagged in `animal_goals.rs` itself.

## A. I3 — `animals.rs` + additive `entities.rs`

### A1. `AnimalKind`, spawn ids, `SpeciesParams` — PASS

- `AnimalKind` (`animals.rs:157-172`) has exactly the 14 frozen kinds.
  `spawn_type()` (`:176-193`): Pig 90, Sheep 91, Cow 92, Chicken 93, Bat 65,
  Squid 94, Wolf 95, Ocelot 98, Horse/Donkey/Mule/SkeletonHorse/ZombieHorse
  all 100, Rabbit 101 — matches `MOB_TABLE`. `all()` (`:218-235`) returns all
  14 grouped by spawn id; `params()` (`:197-214`) maps each kind to its
  canonical const (single home, F8).
- `SpeciesParams` (`:245-283`) appends the §3.1 fields in exact spec order
  after the Wave-4 fields: `mover, breed_foods, prey_kinds, aggro_range,
  heal_foods, tame_item, tame_chance, tempt_requires_sneak, growth_ticks,
  tex_w, tex_h`. `Mover` (`:145-151`) is `{Land(default), Squid, Flight}`.
- Wave-4 consts (`:286-384`) carry the frozen defaults: `Land`,
  `breed_foods == tempt_foods`, `prey_kinds: []`, `aggro_range: 0.0`,
  `heal_foods: []`, `tame_item: None`, `tame_chance: 0.0`, sneak `false`,
  `growth_ticks: 24000`, tex 64×32.
- New consts (§8–9 tables, §3.5): `RABBIT_PARAMS` (`:397-419`, tempt
  391/396/37, breed 391/396, hp 3), `HORSE_PARAMS` (`:423-445`, breed
  296/353/260/322/396, shared heal table 296→1, 353→2, 260→3, 396→4, 322→10
  at `:389-390`, tex 128×128), `DONKEY_PARAMS` (`:449-471`, breed 322/396),
  `MULE_PARAMS` (`:474-496`, `breed_foods: []` sterile), skeleton/zombie
  (`:500-548`, hp 15/20, no tempt/breed/heal/tame), `WOLF_PARAMS`
  (`:553-586`, bone 352 at 1/3, heal list exactly §3.5 including
  364/320/366/424/413→4, prey `[Sheep, Rabbit, Chicken]` aggro 16.0 as a
  documented RECALL candidate), `OCELOT_PARAMS` (`:592-614`, tempt/breed
  349/460, `tempt_requires_sneak: true`, tame 349 at 1/3, prey
  `[Chicken, Bat]` candidate), `SQUID_PARAMS` (`:619-641`, `Mover::Squid`),
  `BAT_PARAMS` (`:646-668`, `Mover::Flight`, tex 64×64). Sizes match
  `MOB_TABLE` for every kind with spawn 100 sharing 1.4×1.6.
- Test pin: `species_params_match_mob_table` (`:2092-2161`) asserts
  kind/spawn/size/`baby_scale` for all 14 plus the §3.5 spot values above.
  Passed.

### A2. `AnimalState`, `AiContext`, events, outcomes, tick/spawn — PASS

- `AnimalState` Wave-5 fields (`animals.rs:721-751`) are appended in exact
  §3.2 order: `tamed, sitting, angry_ticks, variant, markings, saddled,
  armor, collar_color, breed_cooldown_ticks, growth_left_ticks, parent_id,
  tame_attempts, wool_regrow_ticks, hanging`. Spawn defaults
  (`:1002-1015`): `false/false/0`, variant/markings from the spawn call,
  `saddled: false`, `armor: 0`, `collar_color: 14` (red, spec default),
  cooldown 0, `growth_left_ticks = growth_ticks` if baby else 0,
  `parent_id: None`, attempts 0, wool 0, `hanging: false`.
- `AiContext` (`entities.rs:910-919`) appends §3.3 fields in exact order:
  `player_pos, player_sneaking, sitting, hanging, mate_pos, prey_pos,
  ceiling_dist`. `git diff -p HEAD -- entities.rs` is **+21 lines, insertions
  only**: the 7 fields + constructor defaults in `AiContext::new`
  (`entities.rs:943-949`): `None/false/false/false/None/None/16.0`.
  `with_rng` (`:953-957`) delegates to `new`, so both constructors carry the
  defaults. `can_despawn` (`entities.rs:809-820`) is byte-unchanged.
- Events (`animals.rs:828-851`) are verbatim §3.4:
  `Attack{id, target_id: Option<u32>, amount}` (`None` = player),
  `Bucked{id}`, `Tamed{id}`, `Born{id, kind}`, `Milked{id}`, `GrownUp{id}`,
  appended after the Wave-4 five (`:808-825`).
- `InteractOutcome` (`:862-877`) is verbatim §3.4 — same variants, payload
  names/types and order: `None, FedLove{consume}, Healed{consume},
  Grew{consume}, TameRoll{success, consume}, SitToggled{sitting}, Milked,
  Sheared{consume}, Saddled{consume}, Armored{consume}, Collared{consume},
  Bucked, Disturbed, NotApplicable`. The `None` vs `NotApplicable` split is
  documented (`:854-860`) and applied consistently in `interact` (A5).
- `AnimalTickInput{player_pos, held_item, sneaking}` (`:882-886`);
  `tick_with_input` (`:1077-1081`) is the new entry point; `tick`
  (`:1058-1072`) delegates with `sneaking: false` (Wave-4 signature kept).
  `spawn_with_variant(params, pos, baby, variant, markings)` (`:959-1017`)
  is new; `spawn` (`:950-952`) delegates with `(0, 0)`. Chicken egg-timer
  draw is the only spawn draw, unchanged. `debug_set_growth_left` /
  `debug_set_variant` (`:1872-1880`) match §3.4 signatures.
- `AnimalRenderState` appends the §3.4 twelve fields in order (`:906-919`)
  and `render_states` fills all of them (`:1562-1573`, `angry` from
  `angry_ticks > 0`).

### A3. Bridge §6.1 (probes / target / sitting / movers / damage / teleport / despawn) — PASS

- **Probes (§6.1.1, `animals.rs:1122-1162`):** `ceiling_dist` from
  `ceiling_bottom_above` (`:1949-1964`, first solid at/above head top,
  capped 16.0, `None` ⇒ 16.0); `mate_pos` = nearest adult same-kind with
  `love_ticks > 0` within 8.0 (`:1140-1142`, `nearest_where` inclusive ≤8,
  excludes self); `prey_pos` = nearest `prey_kinds` animal within
  `aggro_range`, `None` when range is 0 (`:1143-1149`); `parent_pos` = live
  parent via `parent_id`, missing/dead ⇒ `None` (`:1150-1155` — FollowParent
  goes live, proven by `bridge_ctx_parent_mate_and_ocelot_sneak_tempt`);
  tempt target only when held ∈ `tempt_foods` and the sneak gate passes
  (`:1160-1162`). Ctx fills `player_pos/sneaking/sitting/hanging/mate/prey/
  ceiling_dist` per tick (`:1229-1235`); `hanging` copies back after the
  scheduler (`:1237-1242`), as §3.3 requires.
- **Target priority (§6.1.2, `:1169-1189`)** — first hit wins, exactly
  killer-bunny > retaliation > prey > tempt: rabbit variant 7 + `entity.named`
  within 16.0 ⇒ player (`target_is_player = true`); else tamed Wolf/Ocelot
  with `panic_ticks > 0` (≡ `hurt_recently`) and a stored attacker ⇒ attacker;
  else `prey_pos` when `aggro_range > 0 && !sitting`; tempt fills only a
  still-`None` target. The ocelot extension of the retaliation branch (spec
  §6.1.2 says "tamed wolf") is a documented clarification at `:73-76` citing
  §6.2; see O1.
- **Sitting (§6.1.3, `:1191-1196`):** sitting animals skip the scheduler,
  horizontal velocity zeroed; gravity/collision still run in step 3 so they
  settle. Test `sitting_animal_skips_scheduler_and_stays_put` (`:3387-3402`)
  pins pos/vel xz invariance over 10 ticks with a walking goal installed.
- **Movers (§6.1.4, `:1287-1346`):** `Land` takes the Wave-4 path verbatim
  (dry gravity pre-move `(vy−G)·0.98`, liquid post-move `vy·0.8−0.02`);
  `Squid` is the same code (`mover != Flight` gates both branches) with the
  goal owning `vel_y` in water and ordinary gravity settling it dry — no
  extra branch, per spec; `Flight` skips gravity pre-move and liquid drag,
  goal owns all velocity, collision still mirrors through `move_entity`,
  jump-assist disabled for Flight (`:1342-1346`). **Hang snap** (`:1334-1339`):
  Flight + `hanging` + probed ceiling ⇒ `pos_y := ceiling_bottom − eff_h`,
  `vel_y := 0`; no ceiling ⇒ no snap (inert flag). Note `clamp_fall` still
  runs for Flight, but the only Flight species (bat) has `fall_clamp 0.0`,
  so it is a no-op in practice.
- **Damage (§6.1.5, `:1254-1277`):** after the scheduler, `damage_dealt > 0`
  resolves to the nearest other animal within 1.0 of the (pre-scheduler
  snapshot) target position (`nearest_index_within`, `:1907-1924`, never
  self, earlier spawn wins ties) ⇒ `hurt`-equivalent via
  `apply_bridge_damage` (`:1930-1940`, replicating `hurt()` incl. panic window
  and wolf/ocelot anger) + `Hurt` then `Attack{target_id: Some(_)}`; player
  targets (killer bunny) ⇒ `Attack{target_id: None}` only, no player damage,
  no self-damage. Test `wolf_prey_damage_and_killer_bunny_player_attack`
  (`:3193-3254`) pins both paths plus the variant-6 control. See O2/O3.
- **Teleport (§6.1.6, `:1426-1435`):** tamed && !sitting && Wolf|Ocelot &&
  `dist > 32.0` (**strictly greater**, `TELEPORT_DIST`) ⇒
  `player_pos + [(d·2−1)·2, 0, (d·2−1)·2]` with **x drawn before z**, two
  `next_double` draws, y = player y. Runs post-move, spawn order, after
  timers, before despawn. Test `teleport_threshold_boundary_and_tamed_no_despawn`
  (`:3147-3190`) pins ==32.0 no-teleport, the 40-block teleport against a
  replicated stream (first two doubles, seed 31, empty scheduler), sitting
  never teleports.
- **Despawn (§6.1.8, `:1438-1448`):** `persistent = entity.is_persistent() ||
  tamed` folds tamed into `can_despawn`, whose persistent early-return
  consumes **no draw** — the one documented stream change. All other draw
  order/counts are Wave-4 verbatim (dead animals consume no draw: removal
  branches `continue` before the despawn call). Untamed control at 500 blocks
  despawns while the tamed sitting wolf does not (same test).
- **Post-move timers (§6.1.6, `:1402-1421`):** `angry_ticks` saturating −1;
  sheared sheep wool regrow −1 ⇒ `sheared = false` at 0 (6000 set at shear);
  babies `growth_left −1` ⇒ 0 ⇒ adult + `GrownUp`. `hurt()` extension (§6.2,
  `:1042-1047`): wolf/ocelot with attacker and amount > 0 ⇒
  `angry_ticks = 100`; other kinds unchanged.

Observations (non-blocking):

- **O1:** Retaliation covers tamed ocelot as well as wolf (`:1175-1182`).
  §6.1.2 literally says wolf; §6.2 groups wolf/ocelot for anger, and the
  tamed-ocelot row's `AttackOnCollide` needs an attacker target source.
  Documented at `:73-76`. Accept as clarification.
- **O2:** Damage player-detection conflates killer-bunny and tempt targets:
  any `target_is_player` (including a tempt-filled target) emits
  `Attack{None}` if a damage goal fires. Only ocelot carries both Tempt and
  `AttackOnCollide`, so at tempt stop distance (≤2.0) its attack goal can
  emit event-only `Attack{None}` against the tempting player. No damage is
  applied to anything; spec §6.1.5 wording ("if `ctx.target` is the player
  (killer bunny)") arguably intends killer-only. Integrator to accept or
  gate by target reason (C4).
- **O3:** Retaliation against a bare attacker *position* (e.g. a player
  position handed to `hurt`) resolves through the same ≤1.0 nearest-animal
  search, so it silently deals no damage and emits no event when no animal
  stands there. This is the spec §15 R-3 positions-only ambiguity, already
  KD-noted in the spec; likewise `nearest_where` does not filter
  dead-pending animals. Accept/document (C4).

### A4. Breeding sweep (§6.1.7, `:1452-1531`) — PASS

- Runs after the per-animal loop over a snapshot length (`sweep_len`), pairs
  `i < j` in scan order. Conditions (`:1471-1482`): same kind, both adult,
  both `love > 0`, both `breed_cooldown == 0`, `dist ≤ 2.0`, neither sitting,
  ocelot requires both tamed, plus the documented extra gate
  `!breed_foods.is_empty()` (sterile kinds — mule, undead, wolf, squid, bat —
  never breed; `:75-76`). Baby spawns at the exact midpoint via
  `spawn_with_variant(..., true, variant, markings)`, gets
  `species_scheduler(params)` installed and `parent_id = i`
  (`:1515-1520`). Parents consumed: `love = 0`, `cooldown = 6000`
  (`BREED_COOLDOWN_TICKS`, `:1521-1525`), so each pair breeds at most once
  per tick and consumed parents fail later pair checks. `Born{id, kind}`
  emitted (`:1526`).
- Variant inheritance (`:1501-1514`): Horse draws coat `next_int_bound(7)`
  then markings `next_int_bound(4)` — **2 draws, coat before markings**,
  before the spawn call; Rabbit/Ocelot (and Donkey) inherit the first
  parent's variant/markings with no draws; all other kinds `(0, 0)`.
  Donkey inheritance is unspecified in §6.1.7 but harmless (donkey variants
  are 0 by spawn).
- Tests: `breeding_love_to_baby_growth_and_cooldown` (`:2787-2840`, pig:
  midpoint, parent recorded, `growth_left 24000`, parents love 0/cooldown
  6000, re-feed blocked ⇒ `None`, `debug_set_growth_left(1)` ⇒ `GrownUp`)
  and `breeding_ocelot_requires_both_tamed` (`:2843-2871`, untamed pair
  blocked, tamed pair breeds, baby inherits first parent's variant 2).
  **O4 (test gap):** no test pins the horse foal's two draws or a donkey
  birth; code inspection confirms the order. Fold into C1.

### A5. `interact()` precedence (§6.3, `:1614-1805`) — PASS

First-match-wins order verified branch by branch against the spec chain
**shear > milk > saddle > armor > dye > tame > empty-hand > foods**:

1. Shears 359 + sheep (`:1653-1662`): unsheared ⇒ `sheared`, wool timer
   6000, `pending_shear`, `Sheared{consume:false}` (Shear event next tick);
   already sheared ⇒ `None`.
2. Bucket 325 + cow (`:1664-1670`): adult ⇒ `Milked` + queued `Milked`
   event; baby ⇒ `None`.
3/4. Saddle 329 (`:1672-1681`): pig unsaddled or tamed living horse-family ⇒
   `Saddled{consume:true}`; undead ⇒ `NotApplicable`; already saddled or
   untamed horse ⇒ `None`.
5. Armor (`:1683-1697`): iron 418→1, gold 420→2, diamond 419→3 on living
   horse-family (no tamed gate, per §6.3 literal), tier replaces,
   `Armored{consume:true}`; undead ⇒ `NotApplicable`.
6. Dye 351 + wolf (`:1700-1707`): tamed ⇒ `collar_color = (c+1)%16`,
   `Collared{consume:true}`; untamed ⇒ `None`.
7. Tame items (`:1710-1723`): wolf bone 352 any sneak state; ocelot fish 349
   requires sneaking else `Disturbed` (no consume, **no draw** — pinned by
   stream replication in `tame_rolls_seeded_wolf_ocelot_horse`). Roll is one
   `next_float() < tame_chance`, consume either way; success ⇒ tamed,
   `sitting = true`, `tamed_scheduler` installed, `Tamed` queued; ocelot
   success additionally draws the cat morph `next_int_bound(3)` after the
   roll (`tame_roll`, `:1812-1842`). Already-tamed wolf + bone ⇒ `None`.
8. Empty hand (`:1726-1748`): tamed wolf/ocelot ⇒ `SitToggled`; untamed
   adult rideable horse ⇒ §9.3 roll `p = min(0.85, tame_chance +
   0.05·tame_attempts)` (`horse_roll`, `:1848-1861`; `tame_chance` is the
   0.25 base in the horse-family consts) — attempts +1 on fail with queued
   `Bucked` and outcome `Bucked`, reset to 0 on success with queued `Tamed`
   and outcome `TameRoll{success:true, consume:false}`; baby horse ⇒ `None`.
9. Foods (`:1749-1803`): heal applied (clamped to max) whenever the item is
   a heal food; outcome priority adult-breedable (`!baby`, breed food,
   `love == 0`, cooldown 0, ocelot tamed-gated ⇒ `love = 600`,
   `FedLove{consume:true}`) > baby-breed (`growth_left −= growth_ticks/10`,
   `Grew{consume:true}`) > heal-only (damaged ⇒ `Healed{consume:true}`);
   recognized-but-blocked ⇒ `None`, unrecognized ⇒ `NotApplicable`.

Horse food-roll dominance (§9.3): an untamed adult rideable horse fed a
breed/heal food rolls **once, after** heal/love application (`:1784-1796`);
when a food outcome exists it dominates the return value while the roll's
`Tamed`/`Bucked` events still fire; with no food outcome the roll outcome
surfaces. This adopted reading is documented (`:76-77`) and pinned both
ways (failing seed ⇒ `FedLove` + `Bucked` event + attempts 1; succeeding
seed ⇒ `FedLove` + tamed) in `tame_rolls_seeded_wolf_ocelot_horse`
(`:3121-3144`). Guard rails: missing/dead/squid/bat ⇒ `NotApplicable` with
no draws and no state change (`:1615-1629`), verified in
`interact_precedence_table` (`:2874-2996`).

- **O5:** a food-triggered failed roll with no food outcome surfaces as the
  unit `Bucked` outcome, which carries no `consume` flag, so play.rs cannot
  tell from the outcome alone whether to decrement the food stack. This is
  the frozen §3.4 outcome shape (spec-owned); R4/I7 to pin the convention
  (C4).

### A6. Growth continuous scale (§3.2, `:763-797`) — PASS

`scale()`: adults exactly 1.0; babies
`baby_scale + (1 − baby_scale)·(1 − min(growth_left, total)/total)` —
the spec formula verbatim, with `growth_left == growth_ticks` at spawn
giving exactly `baby_scale` (0.5, Wave-4 spawn tests unaffected).
`effective_width/height` scale both dims by it; `growth_progress()` is the
same fraction in 0..1 (adults 1.0). Pinned at spawn (0.45 piglet), halfway
(`growth_left 12000` ⇒ scale 0.75, height 0.675) and at adulthood in A4's
test.

**A overall (I3): PASS** (observations O1–O5 non-blocking).

## B. I4 — `animal_goals.rs`

### B1. §7.2 scheduler tables — PASS

Factory code (`animal_goals.rs`): `build_scheduler` (`:1206-1225`) =
Swim, Panic, MateNear, Tempt×n, FollowParent, WanderLand, IdleLook,
WatchClosest{6}, Graze iff flag; `rabbit_scheduler` (`:1241-1253`) swaps
WanderLand→HopMove and always grazes; `horse_family_scheduler`
(`:1260-1274`) adds MateNear only for Horse/Donkey, Tempt×n from params
(zero for undead), always grazes; `wolf_wild_scheduler` (`:1411-1419`),
`ocelot_wild_scheduler` (`:1281-1299`), `wolf_tamed_scheduler`
(`:1303-1315`), `ocelot_tamed_scheduler` (`:1319-1333`),
`squid_scheduler` (`:1393-1398`), `bat_scheduler` (`:1423-1428`);
`species_scheduler` (`:1351-1372`) dispatches per kind (sheep-only graze on
the Wave-4 row); `tamed_scheduler` (`:1442-1448`) swaps wolf/ocelot rows
and falls back to the wild row otherwise (horse taming keeps the wild row,
matching `horse_roll` which installs nothing).

Counts derived from §7.2 and pinned by
`scheduler_counts_all_14_kinds_wild_rows` (`:2806-2849`) — all passed:

| Kind | Row arithmetic | Count | Expected (brief) |
|---|---|---|---|
| Pig | 7 base + Tempt×2 | 9 | 9 ✓ |
| Sheep | 7 + Tempt×1 + Graze | 9 | 9 ✓ |
| Cow | 7 + Tempt×1 | 8 | 8 ✓ |
| Chicken | 7 + Tempt×3 | 10 | 10 ✓ |
| Rabbit | Swim/Panic/MateNear/Tempt×3/FollowParent/HopMove/Idle/Watch/Graze | 11 | 11 ✓ |
| Horse | 7 (incl. Graze) + MateNear + Tempt×1 | 9 | 9 ✓ |
| Donkey | 7 + MateNear + Tempt×2 | 10 | 10 ✓ |
| Mule | 7 + Tempt×1 (no MateNear) | 8 | 8 ✓ |
| Skeleton/Zombie horse | 7 (no MateNear, no Tempts) | 7 | 7 ✓ |
| Wolf wild / tamed | 5 / +FollowOwner | 5 / 6 | 5/6 ✓ |
| Ocelot wild / tamed | Swim/AvoidPlayer/Panic/Tempt×2/Attack/Wander/Idle/Watch = 9; tamed swaps AvoidPlayer+Panic→FollowOwner+MateNear = 9 | 9 / 9 | 9/9 ✓ |
| Squid / Bat | goal + WatchClosest | 2 / 2 | 2/2 ✓ |

Index-level pins (not just counts): rabbit HopMove at index 7 with
Tempt-at-3 and Panic-at-1 precedence (`scheduler_rabbit_hopmove_at_index_7`,
`:2852-2885`); horse MateNear at 2 vs mule Tempt at 2 vs skeleton WanderLand
at 3 (`:2888-2921`); ocelot wild AvoidPlayer 1 / Tempt 3 and tamed
FollowOwner 2 for both cat and wolf, sitting wolf falling to WanderLand 3
(`:2924-2976`); wolf wild Swim 0 / Attack 1 / Wander 2 with no Panic
(`:2449-2502`); squid/bat rows (`:2979-3007`); Wave-4 row indices shifted
correctly by the MateNear insertion (cow Tempt 3, FollowParent 4, Wander 5).
Graze flag = sheep + horse-family + rabbit exactly as §7.2 requires.

### B2. New goal semantics — PASS

- **`HopMove` (`:605-770`):** crouch rest `pick_range(20, 60)` with xz
  vel 0 and `can_use` false (LOOK goals run — WanderLand rest parity,
  documented); hop bout (candidate 10–30t, only the crouch window is frozen)
  — grounded ticks set `vel_y = 0.42` (`HOP_VEL_Y`) + full
  `heading_velocity(speed)`, airborne ticks set horizontal ×0.35 and never
  touch `vel_y` (bridge gravity owns the arc, rabbit mover is `Land`);
  heading re-picked per bout via the shared WanderLand helpers;
  `ahead_blocked` on grounded ticks repicks, zeroes xz, launches no hop and
  does not advance the bout clock; stuck re-pick parity. Tests
  (`:2109-2317`): first-tick crouch in 20..=60 and rest expiry boundary,
  grounded launch speed/yaw/clock, airborne drift 0.35 with untouched
  `vel_y`, a simulated bridge-gravity arc (apex 0.5–1.1 above floor, lands,
  displaces >0.8, next crouch), blocked turn-away, bout-expiry crouch.
  Minor: on the bout-expiry tick `begin_crouch` zeroes xz but the grounded
  tick already set `vel_y = 0.42`, so that one tick launches a small
  vertical hop in place (O6, C4).
- **`AvoidPlayer` (`:888-926`):** `can_use` iff `player_pos` present,
  dist < `range` (factory 6.0, **strict** — ==6.0 tested out), and not
  (sneaking && held ∈ `fish`); tick flees via `move_away_from` at
  `flee_speed`. Sneak-alone and fish-alone both still flee; both fish ids
  (349/460) exempt. Boundary + exception matrix pinned in
  `avoidplayer_triggers_under_6_with_sneak_fish_exception` (`:2542-2579`).
- **`FollowOwner` (`:941-979`):** `stop_dist` 2.5 (`FOLLOW_OWNER_STOP_DIST`);
  usable iff dist > 2.5 (**strict**, ==2.5 tested out) **and `!sitting`** —
  the goal-level sit gate the bridge also enforces by skipping the
  scheduler. Teleport correctly absent (bridge-side). Pinned in
  `followowner_stops_at_25_and_sitting_blocks` (`:2584-2614`).
- **`MateNear` (`:989-1022`):** mutex MOVE|LOOK; usable iff `love_ticks > 0
  && mate_pos.is_some()`; moves toward `mate_pos`. Love gate, no-mate and
  love-expiry exits pinned (`:2619-2641`), plus scheduler-level
  MateNear-beats-Tempt only in love (`:2644-2671`). Absent from wolf (no
  breed), mule/undead horse rows, wild ocelot (tamed-only breeding), squid
  and bat rows — all consistent with §7.2/§3.5.
- **`SquidSwim` (`:797-872`):** dry ⇒ `can_use` false; rise 10–30t at
  `vel_y +0.08` / speed 0.06, sink 20–60t at `vel_y −0.06` / speed 0.03,
  first phase always rise, heading repicked per phase, **no surface-seeking
  term** (sink verified at y = 8/64/200). Run-length encoding over 600t
  asserts both ranges and per-tick velocities (`:2347-2395`).
- **`BatFlutter` (`:1061-1174`):** constants frozen at spec values
  (`:1030-1052`: hang <2.0, re-hang <1.2, provoke <4.0, min flight 100,
  bout 40–120, speed 0.18, turn 0.06 rad/t = 3.4377468°, `sin(tick·0.3)·0.06`
  bob, ceiling margin 0.5). Hang entry writes `hanging = true`, vel 0, for
  never-flown bats under any close ceiling; stably-hanging bats yield
  `can_use` to LOOK goals (documented adaptation); provoked (<4.0) breaks
  the hang into flight; re-hang requires has-flown + ≥100 flight ticks +
  ceiling <1.2 + expired bout timer (rerolled 40–120 on flight ticks);
  flight heading turns ± per rng draw each tick, deterministic per seed.
  Tests (`:2676-2801`): hang hold + provoked flight, unclamped sin bob,
  ceiling-clamped `vel_y` (0.55 ceiling ⇒ 0.05), re-hang gates, determinism.
  **B3:** the spec's floor side of the clamp (`floor+0.5 ≤ y`) is **not**
  implemented — see Condition C3.

### B3. Bat ceiling/floor clamp — CONDITIONAL (C3)

Ceiling clamp is implemented as a per-tick `vel_y` cap
`ceiling_dist − 0.5` (`:1164-1169`), which is the correct translation of
`y ≤ ceiling − eff_h − 0.5` through the head-top-referenced `ceiling_dist`.
The floor clamp has no probe: §3.3 froze only `ceiling_dist`, and goals see
no world, so descent is bounded only by bridge floor collision. This
deviation is **documented, not silent**: module header (`:42-48`) and the
`BatFlutter` struct docs (`:1054-1060`) both state it and name the fix
(a future `floor_dist` probe). Rating CONDITIONAL, not FAIL: the frozen
§3.3 context made the spec's own clamp unimplementable as written; the
integrator must either accept the omission as KD (descent bounded by
collision) or add the probe. The bridge hang snap itself is I3's and is
verified in A3.

### B4. Prey wiring + killer-bunny flag — CONDITIONAL (C2, spec-owned)

Prey wiring is reuse, verified end to end at the seams: bridge computes
`prey_pos` and assigns `ctx.target` (§6.1.2, A3); the factory inserts the
**existing, untouched** `AttackOnCollide` (`entities.rs:1151-1184`: target
chase, ≤2.0 melee, 20t cooldown, `damage_dealt` accounting) at wolf wild
index 1, wolf/ocelot tamed index 1, ocelot wild index 5, with factory-pinned
candidate damage (wolf 4.0, ocelot 3.0, `animal_goals.rs:1229-1231` — no
damage field exists on `SpeciesParams`, RECALL-LOW documented) and attack
speed `walk·1.25`. `LeapAtTarget` is correctly absent (no §7.2 row contains
it). Unit pin: prey chase + `damage_dealt == 4.0` at 1.5 blocks
(`:2477-2489`); bridge pin: sheep health 8→5 with `Attack{Some(sheep), 3.0}`
(A3). The goal is keyed purely on `ctx.target`, so it serves prey and
attacker targets alike, exactly as §6.1.2/§6.1.5 intend.

Killer bunny: the §7.2 rabbit row contains **no attack goal**, so with the
production `species_scheduler` a killer bunny gets `ctx.target = player`
from the bridge but no goal that approaches or damages the player
(`HopMove` wanders on its own heading; Tempt engages only with food held).
The bridge path itself works — `wolf_prey_damage_and_killer_bunny_player_attack`
proves `Attack{None}` — but only with a manually installed `AttackOnCollide`
that no production scheduler contains. I4 flags this inconsistency in the
module header (`animal_goals.rs:55-58`: "flagged for the integrator, not
silently 'fixed' here"). Per the R2 brief this is **spec-owned, not an I4
defect**: §7.2 froze the rabbit row at 11 goals while §6.1.2 assigns the
killer target. CONDITIONAL C2: the integrator must amend the table (add an
attack goal / count 12) or drop the killer-bunny claim for Wave 5 before
T2's "killer bunny approaches player" check (§12) can pass; until then no
killer-bunny behaviour may be claimed.

### B5. §7.3 Batch-C integration — FAIL (C1)

`crates/mc189-sim/tests/` contains only `animals.rs`. There is **no
`tests/animals_wave5.rs`**, and the Wave-4 test
`baby_pig_halved_aabb_follow_parent_inert_wave4` (`tests/animals.rs:373`)
is un-updated — it still passes only because its manually spawned baby has
`parent_id = None`, not because the §7.3 "baby follows live parent" scenario
was added. Consequences for evidence:

- Real-goal bridge composition is unproven for `HopMove`, `SquidSwim`, and
  `BatFlutter`: the in-file bridge tests use stand-ins (`SquidCycle`,
  `BatHangOrFly` at `animals.rs:2645-2722`), and goal unit tests drive
  goals through bare `AiContext`s. Squid pool amplitude/surface behaviour
  and bat hang→provoked flight through the `Flight` mover with the real
  goals have no end-to-end run.
- Wolf/ocelot prey damage through the *production* schedulers (rather than
  a manually installed `AttackOnCollide`), ocelot sneak-approach vs flee,
  wolf sit-freeze-100t / follow-to-≤3 / teleport-at-40-tick, and horse
  graze+tame composition lack §7.3 integration runs (each seam is unit-pinned
  separately, as noted in A3/A4/B4).
- Two-seed determinism with the new kinds through the bridge is unproven.

This is an evidence FAIL against §7.3/§14.2, not a code-semantics FAIL:
every scenario's constituent seams are unit/in-file tested and passing.
CONDITIONAL C1: land `tests/animals_wave5.rs` (fixtures per §7.3: flat
y=64, pool, solid ceiling y≥70, bat cave box) through `species_scheduler`
covering hop airborne phases + panic ≥3 blocks/30t, horse graze pitch +
seeded tame, wolf seeded tame ≤30 / sit freeze / follow ≤3 / teleport ≤1t
at 40 / angry flag / prey damage, ocelot flee vs sneak-fish approach +
chicken damage, squid amplitude >0.8 with `max_y` below surface, bat
hang invariance → provoked displacement >2 never below floor, pig breeding
`Born` → cooldown 6000 → `GrownUp`, the horse-foal two-draw pin (O4), and
×2-seed determinism; update the `follow_parent_inert` test to the live-
parent scenario. Spec §14.2 cannot be signed until this lands green.

**B overall (I4): CONDITIONAL** — goal/table code PASS; B5 FAIL on the
missing Batch-C deliverable; B3/B4 conditional on integrator decisions
C2/C3. Observation O6 (HopMove expiry-tick vertical launch, B2) is
non-blocking.

## Tests & clippy (executed by this review)

Environment: `CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp`,
`--offline`.

- `cargo test -p mc189-sim --offline` → **219 passed** (lib) + **8 passed**
  (`tests/animals.rs`), 0 failed; doc-tests 0. Total 227. This matches the
  brief's expectation of 219+8 exactly — recount confirms there is no
  `animals_wave5.rs` target to add. Lib breakdown includes 25 `animals::`
  and 50 `animal_goals::` tests; all R2-pinned tests named above passed,
  including `scheduler_counts_all_14_kinds_wild_rows`,
  `species_params_match_mob_table`, `interact_precedence_table`,
  `tame_rolls_seeded_wolf_ocelot_horse`, `breeding_*`,
  `teleport_threshold_boundary_and_tamed_no_despawn`,
  `wolf_prey_damage_and_killer_bunny_player_attack`, and
  `bat_flight_no_gravity_and_hang_snap`.
- `cargo clippy -p mc189-sim --offline -- -D warnings` → **clean, exit 0**.
  Also run with `--all-targets` → clean, exit 0.

## Conditions for unconditional PASS

- **C1 (blocking, I4 Batch C):** land `tests/animals_wave5.rs` per B5 and
  update the `follow_parent_inert` test; re-run `cargo test -p mc189-sim`
  green. Until then §7.3/§14.2 evidence is incomplete.
- **C2 (blocking for any killer-bunny claim, spec-owned):** integrator
  decision on the §6.1.2 vs §7.2 contradiction (B4) — amend the rabbit row
  or withdraw the Wave-5 killer-bunny claim. I4's documentation of the flag
  (`animal_goals.rs:55-58`) satisfies I4; the decision is the integrator's.
- **C3 (accept-or-fix, bat clamp):** accept the documented floor-clamp
  omission as KD (bridge collision bounds descent; add `floor_dist` later)
  or add the probe + symmetric clamp (B3).
- **C4 (accept/document, non-blocking):** O1 ocelot retaliation extension;
  O2 tempt-close `Attack{None}` event-only wart; O3 attacker-position /
  dead-pending nearest-query ambiguity (spec R-3); O5 food-`Bucked`
  consume convention for I7/R4; O6 HopMove expiry-tick vertical launch.

With C1 landed and C2/C3 decided/recorded, R2 has no remaining findings:
I3 (A1–A6) and I4 goal/table code (B1, B2, B4 seams) pass as specified.

— Reviewer R2, Wave 5. Read-only audit; only this file written. No commit.
