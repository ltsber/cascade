# Worldgen R2 — Noise-construction fixes (exact-worldgen fitting lane)

Status: lane complete for `noise.rs`; terrain integration and golden
re-pinning belong to the integrator (see Follow-ups). No commit made.
Scope obeyed: **only** `crates/mc189-worldgen/src/noise.rs` (plus this
doc) changed by this lane. `biome.rs` / `terrain.rs` / `lib.rs` untouched.
All pre-existing public signatures in `noise.rs` are unchanged
(`ImprovedNoise::{with_seed,from_random,permutation,sample}`,
`NoiseOctaves::{new,with_seed,sample,sample_scaled,sample2d}`, fields
`octaves`, `x/y/z_offset`); one additive type was added.

Source of truth for the fixes: `docs/waves/worldgen-deep-research.md`
§2.3, §3 row 5, cause #2, §8 R2. Evidence tags as in that report:
CONFIRMED (this repo, on disk / test runs), PUBLIC-KNOWLEDGE (report's
`gai`-sourced reconstruction, confidence-tagged).

---

## The three fixes

### 1. Shared-stream octave seeding (cause #2a) — CONFIRMED bug, fixed

Before (`noise.rs:196-202` pre-R2):

```rust
let seed = rand.next_long();
octaves.push(ImprovedNoise::with_seed(seed, variant));
```

Each octave consumed one `nextLong()` and then built a *fresh*
`Random(seed)`. Vanilla passes the **same** `Random` object into every
octave constructor in sequence — no `nextLong()` inside the wrapper
(report §2.3, PUBLIC-KNOWLEDGE MED-HIGH; §3 row 5).

After (`NoiseOctaves::new`):

```rust
octaves.push(ImprovedNoise::from_random(rand, variant));
```

Octave *i+1*'s shuffle and offsets continue the stream exactly where
octave *i* stopped. The `nextLong()` form is deleted; the updated test
`octaves_single_equals_base_and_sums` asserts the old form now
explicitly does **not** match.

### 2. Bound-1 draw consumed (cause #2b) — CONFIRMED bug, fixed

Before (`noise.rs:81-85` pre-R2): at `i=255`, bound `256-i == 1` took a
skip branch (`j = i`) and made **no** draw.

Java semantics: `nextInt(1)` takes the power-of-two path
(`(1 * next(31)) >> 31 == 0`) but still consumes one `next(31)` LCG
step. Skipping it shifted all three offset draws by one stream
position, even inside a single octave (report §2.3).

After (`ImprovedNoise::from_random`, `ForwardRemaining` arm):

```rust
i + rand.next_int_bound((256 - i) as i32) as usize   // always draws
```

Consequences, all pinned by test (Python-derived, see below): the
permutation is unchanged (the `i=255` swap is a self-swap), but the
offsets move. Seed 7, `ForwardRemaining`:

| | x_offset | y_offset | z_offset |
|---|---|---|---|
| before (skip) | 22.257360527767474 | 205.1570398950076 | 206.3912797360525 |
| after (consume) | 132.65691681440234 | 16.956641411651333 | 162.59270469356224 |

and every sample value moved with them (e.g. `sample(0,0,0)`:
`0.4683434024889664` → `-0.2550342107761528`).

Caveat kept in code docs: this assumes the vanilla loop is inclusive
`i = 0..=255` (report §2.3). If golden fitting shows `i < 255`, this
one draw flips back — it is a named, single-place hypothesis.

### 3. Vanilla object order/counts incl. 10-octave main (cause #2c) — fixed in `noise.rs`, terrain wiring pending

Report §2.3/§3 row 5 (PUBLIC-KNOWLEDGE MED): the chunk provider builds,
from its one constructor stream in order — low 16, high 16, selector 8,
**surface 4, main 10**, depth 16 (plus a reported 8-octave mob-spawner
noise). The pre-R2 candidate built low/high/selector/**depth**/surface
in `terrain.rs` and had no main noise at all, permuting every stream
position after the swap point.

Added to `noise.rs` (additive, no signature changed):

- `VANILLA_LOW/HIGH/SELECTOR/SURFACE/MAIN/DEPTH_OCTAVES` =
  `16/16/8/4/10/16`;
- `ChunkProviderNoises::{from_random,with_seed}` — builds the six
  objects sequentially from one continuing `&mut JavaRandom` in vanilla
  order. Taking `&mut rand` (rather than a seed) is deliberate: the
  integrator can draw any pre-noise values from the same provider
  stream first (see Follow-ups #1).

Deliberately excluded: the 8-octave mob-spawner noise. Its stream
position is unverified (report §2.3: pin down by golden fit) and it
does not affect terrain; inserting it at a guessed position would
desync every terrain octave after it.

`terrain.rs` does **not** consume `ChunkProviderNoises` yet (lane
boundary). Its current five-object construction picks up fixes #1/#2
automatically because it calls the unchanged
`NoiseOctaves::new(&mut rand, …)` — but with the old (wrong) order and
no main noise until the integrator lands Follow-up #2.

### Discrepancy note: offset draw form

The lane brief's parenthetical suggested offsets via `nextInt(256)`
each, with "check report exact order". The report §2.3 states
`x = nextDouble()*256, y = nextDouble()*256, z = nextDouble()*256`
after the shuffle (MED-HIGH). The report form was implemented (it is
what the code already did); **not** `nextInt(256)`. Order x→y→z is
pinned by the seed-7 offset triple above.

Amplitude/frequency progression is unchanged and was already the
report's form: octave *i* at frequency `2^i`, amplitude `(1/2)^i`,
accumulated in octave order (`NoiseOctaves::sample_scaled`).

---

## Random provenance

`mc189-worldgen/Cargo.toml` already depends on `mc189-java-math`
(line 11), so **no local Random implementation was added** to
`noise.rs`. All streams use `mc189_java_math::JavaRandom` (the
oracle-tested 48-bit LCG: multiplier `0x5DEECE66D`, addend `0xB`,
mask `(1<<48)-1`; `crates/mc189-java-math/src/random.rs`).

Its bound-1 behaviour was verified in that dependency, not assumed:
`next_int_bound(1)` calls `next(31)` first, then the power-of-two path
`((1 * r) >> 31) == 0` — returns 0, state advanced.

Known-vector pins (added test `java_random_dependency_known_vectors`),
derived 2026-12-15 from the documented LCG spec in an independent
Python port, agreeing with the classic published Java examples:

| call | value |
|---|---|
| `Random(42).nextInt()` | `-1170105035` |
| `Random(42).nextDouble()` | `0.7275636800328681` |
| `Random(0).nextInt()` | `-1155484576` |
| `Random(42).nextLong()` | `-5025562857975149833` |

Method cross-check: the same Python port (JavaRandom + shuffle +
trilinear tree) with the bound-1 draw *skipped* reproduces the pre-R2
Rust pins bit-for-bit (samples and offsets in the table above), so the
updated Rust pins differ by exactly the one-step stream shift.

---

## Tests

Baseline before this lane (recorded 2026-12-15, offline, jobs=2):
`cargo test -p mc189-worldgen` → lib **57 passed, 2 ignored**;
`golden_baselines` **7 passed** — matching the research report.

`noise::` tests: **6 → 12, all passing** (run:
`cargo test -p mc189-worldgen --offline --lib noise::` → 12 passed,
0 failed; the final formatted file was also covered by the 63-pass
lib run in the full-suite retry below). Zero lost: all six pre-existing test names retained
(`permutation_is_bijection_and_doubled`,
`offsets_in_range_and_deterministic`,
`sample_is_finite_deterministic_bounded`,
`sample_matches_independent_python_reference_candidate` — expected
values updated to the bound-1-consumed form, above,
`octaves_single_equals_base_and_sums` — expectation updated to the
shared-stream form plus an explicit does-not-match check on the
deleted `nextLong` form, `shuffle_variants_differ`).
Added:

- `java_random_dependency_known_vectors` — dependency pins above.
- `bound_one_draw_consumes_stream_state` — `nextInt(1)` returns 0,
  `raw_seed()` advances; explicit sequence test: after bound-1,
  `nextInt()` = `234785527` vs `-1170105035` without it.
- `bound_one_skip_would_shift_offsets` — construction level: manual
  skip-form reproduction (same permutation, old offset
  `22.257360527767474`) vs consumed form (`132.65691681440234`).
- `octaves_share_one_stream_deterministically` — octave 0/1 equal
  manual continuing-stream construction; same seed identical, seed+1
  differs at octave 1.
- `ten_octave_main_noise_construction_smoke` — 10-octave main builds,
  finite/deterministic samples; all six `ChunkProviderNoises` counts.
- `chunk_provider_noises_vanilla_order_and_depth_position` — equals
  manual vanilla-order construction field-by-field; depth built 4th
  (old order) provably differs from depth built 6th.

Expected lib total after this lane (once the tree compiles again):
57 + 6 = **63 passed, 2 ignored**.

### Full-suite status at sign-off

First full attempt raced the parallel R1 lane mid-save (`biome.rs`
E0308 at `:1596`); that transient was outside this lane's boundary
and untouched. Retry after the biome lane's save settled:

- lib: **63 passed, 0 failed, 2 ignored** — exactly baseline 57 + 6
  new noise tests, zero lost, nothing else changed count (biome-lane
  tests pass as-is in the tree at retry time).
- `golden_baselines`: 2 passed, 5 failed — solely the five
  generated-chunk pins below, as predicted. Exit 101 is those pins,
  not a code failure.

### Golden baselines — stale by design, deliberately not re-pinned here

`tests/golden_baselines.rs` pins five generated-chunk hashes
(seeds `3364116392406593341`, `-4731273322343239275`,
`-3369461037977538742`, `42`@(0,0) and `42`@(-1,-1)) that depend on
terrain noise. Fixes #1–#3 legitimately change every generated chunk,
so those five pins **will** fail once the tree compiles; the FNV-core
and empty-chunk pins are noise-independent and unaffected.

They were **not** edited: this lane's scope is `noise.rs` only, and
the pin file itself instructs "do NOT silently re-pin — report the
mismatch". Computed values at the retry run (tree as of that run;
the biome lane was still active, so the integrator must recompute
at integration time rather than blindly copy these if R1 moved
biome output further):

| seed, chunk | pinned (pre-R2) | computed (retry run) |
|---|---|---|
| 42 @ (0,0) | `0xb7156b1deae5d08b` | `0xe132cad65547a3c1` |
| 3364116392406593341 @ (0,0) | `0x0e6321bad54763fd` | `0x08a19af3baad9c5b` |
| -3369461037977538742 @ (0,0) | `0x0d0e0735962bf51f` | `0x3206d932293bdb07` |
| 42 @ (-1,-1) | `0xb10abf6cc94b92c0` | `0x58cf1ecdce6d31a5` |
| -4731273322343239275 @ (0,0) | `0xd1cf0f3ef64e83e7` | `0xc7cba07fe43f7660` |

Integrator: after R1+R2 compile together, recompute each pin
(`assert_pin` failure output, or
`cargo run --offline -p mc189-worldgen --example golden_hash -- --seeds … --radius 0 --csv`),
update `tests/golden_baselines.rs` and
`docs/waves/wave-01-golden-baselines.md` deliberately in the
integrating change, labelled candidate baselines (not vanilla
goldens), per report §7/§8 R9.

### Clippy / fmt

- `cargo clippy -p mc189-worldgen --offline --all-targets -- -D warnings`
  (jobs=2, `TMPDIR=/home/ltsber/.cache/mc189-tmp`): **exit 0**, no
  warnings in any target — run on the final `noise.rs` (before the
  biome-lane tree break above).
- `rustfmt --edition 2021 --check crates/mc189-worldgen/src/noise.rs`:
  clean.

Deja recall was attempted before the first edit and again before
sign-off; no relevant hit to noise seeding was returned (index still
building) — nothing here depends on it.

---

## Remaining PUBLIC-KNOWLEDGE gaps (golden-fit knobs, report §7)

1. Shuffle variant: `ForwardRemaining` (default candidate) vs
   `AnySwap`. Both kept; delete the loser when stage-2 goldens decide.
2. Shuffle loop inclusivity `0..=255` vs `0..255` — flips fix #2.
3. Mob-spawner 8-octave noise: count MED, stream position unverified;
   excluded from `ChunkProviderNoises` until pinned.
4. Object counts/order (16/16/8/4/10/16) MED — if stage-2 correlation
   does not jump, permute order/counts one at a time as fitting knobs
   (report §7/R2 acceptance).
5. `sample2d` (y=0) semantics for the 2D depth/main noises — unchanged
   here, belongs to R2/R3 fitting.

---

## Integrator follow-ups (`terrain.rs`, R3 lane)

1. **Provider-constructor stream order — decide first.** Report §2.1
   describes the vanilla provider constructor Random as drawing the
   population multipliers *first* and then constructing all noise
   objects "from that same continuing stream"; §2.6 gives
   `a,b = nextLong()/2*2+1`. Current `terrain.rs:233-237` instead draws
   `a,b` from a *fresh* `JavaRandom(seed)` (and forces odd with `|1`,
   report cause #6: likely `/2*2+1`, differs for negative odd draws).
   These give different noise streams (two `nextLong()` = four
   `next(32)` steps of shift). `ChunkProviderNoises::from_random(&mut rand, …)`
   accepts a pre-advanced stream precisely so either form can be
   built; discriminate by stage-2 golden fit / MCP memory before
   wiring, do not assume the fresh-stream form.
2. **Adopt the set**: replace `terrain.rs:225-251`'s five-object
   construction with `ChunkProviderNoises::from_random(&mut rand, variant)`,
   add a `main: NoiseOctaves` field to `TerrainGenerator`, delete the
   now-stale comment at `terrain.rs:220-224` (describes the deleted
   `nextLong` seeding and old order), and replace the private
   `LOW/HIGH/SELECTOR/DEPTH/SURFACE_OCTAVES` consts
   (`terrain.rs:84-88`) with the `VANILLA_*` consts or add `MAIN_OCTAVES`.
   Wire `main` into the density function in R3 (2D sampling; report
   §2.4 — not R2 scope).
3. **Re-export** (optional, `lib.rs:15`): add `ChunkProviderNoises`
   and the `VANILLA_*` consts if external crates should name them;
   internal `crate::noise::…` paths work without it.
4. **Re-pin golden baselines** as described above; note
   `examples/bench_noise.rs` compiles unchanged (signatures stable)
   but its printed checksum will differ — no pin to update there.
5. **Stage-2 acceptance** (report §7): heightmap correlation must jump
   once R1+R2+R3-density land together; if it does not, the
   construction-order hypothesis (gap #4) is the first knob to vary.

## Files changed by this lane

- `crates/mc189-worldgen/src/noise.rs` — fixes #1–#3, additive
  `ChunkProviderNoises` + `VANILLA_*` consts, 2 tests updated in place,
  6 tests added. No public signature changed.
- `docs/waves/worldgen-r2.md` — this report.
