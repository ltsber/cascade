//! Improved Perlin noise — candidate implementation for 1.8.9 compatibility.
//!
//! The mathematical family (permutation-doubled lattice, fade curve
//! t³(t(6t−15)+10), 16-case gradient selection, trilinear interpolation)
//! is the canonical public Perlin improved-noise definition. What is
//! **UNVERIFIED** (Agent 10 P0 #1/#2) is Mojang's exact permutation-shuffle
//! loop. The shuffle is therefore parameterized by [`ShuffleVariant`]; the
//! default candidate must be confirmed or replaced by golden heightmap
//! fitting before any worldgen claim. See WORLDGEN.md.
//!
//! ## Construction form (R2, docs/waves/worldgen-deep-research.md §2.3/§3/§8)
//!
//! Construction now follows the report's vanilla form (PUBLIC-KNOWLEDGE
//! MED-HIGH for shuffle/offsets/shared-stream; counts MED):
//!
//! - one shared `java.util.Random` stream is passed through every octave
//!   constructor in sequence — there is **no** per-octave `nextLong()`
//!   reseeding (the previous candidate form, deleted in R2);
//! - the forward Fisher-Yates shuffle draws for `i = 0..=255`, including
//!   the bound-1 draw at `i = 255`: Java `nextInt(1)` always returns 0
//!   but still consumes one `next(31)` step, so skipping it shifts all
//!   three offset draws by one stream position;
//! - offsets are drawn after the shuffle, in x/y/z order, as
//!   `nextDouble() * 256` each (the report's order — not `nextInt(256)`);
//! - [`ChunkProviderNoises`] builds the terrain noise objects in vanilla
//!   order/counts (16/16/8/4/10/16) from one continuing stream.
//!
//! Remaining PUBLIC-KNOWLEDGE gaps (fit from goldens, R2/R3): whether the
//! shuffle loop is inclusive `0..=255` as assumed here (if vanilla loops
//! `i < 255` the bound-1 draw flips), the ForwardRemaining vs AnySwap
//! variant, and the mob-spawner noise's position/count in the stream.

use mc189_java_math::JavaRandom;

/// How the 256-entry permutation is shuffled from a seeded Random.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShuffleVariant {
    /// Forward remaining-range swap: for i in 0..=255, swap p[i] with
    /// p[i + rand.nextInt(256 - i)]. At i=255 the bound is 1: the draw
    /// is **consumed** (Java `nextInt(1)` returns 0 but advances the
    /// 48-bit LCG state by one `next(31)` step) — see
    /// [`ImprovedNoise::from_random`].
    /// (Candidate A; standard Fisher-Yates forward form used by public
    /// improved-noise ports. UNVERIFIED against 1.8.9 goldens: if vanilla
    /// loops only `i < 255`, the bound-1 consumption flips.)
    ForwardRemaining,
    /// Swap with any index: for i in 0..256, swap p[i] with p[rand.nextInt(256)].
    /// (Candidate B, kept so golden fitting can discriminate.)
    AnySwap,
}

pub struct ImprovedNoise {
    permutation: [u8; 512],
    pub x_offset: f64,
    pub y_offset: f64,
    pub z_offset: f64,
}

#[inline]
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

#[inline]
fn perm_at(permutation: &[u8; 512], idx: usize) -> u8 {
    debug_assert!(idx < 512, "permutation index out of range: {idx}");
    // SAFETY: every call site in `ImprovedNoise::sample` passes an index
    // proven <= 511: lattice coords are masked with `& 255` (0..=255),
    // every table entry is a `u8` (0..=255), so `a`/`b` (entry + coord)
    // are <= 510 and `aa`/`ab`/`ba`/`bb` are likewise <= 510; the `+1`
    // forms are therefore <= 511 < 512. See the proof comment in `sample`.
    unsafe { *permutation.get_unchecked(idx) }
}

#[inline]
fn grad(hash: u8, x: f64, y: f64, z: f64) -> f64 {
    let h = hash & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    (if h & 1 == 0 { u } else { -u }) + (if h & 2 == 0 { v } else { -v })
}

impl ImprovedNoise {
    pub fn with_seed(seed: i64, variant: ShuffleVariant) -> Self {
        Self::from_random(&mut JavaRandom::new(seed), variant)
    }

    pub fn from_random(rand: &mut JavaRandom, variant: ShuffleVariant) -> Self {
        let mut p = [0u8; 256];
        for (i, v) in p.iter_mut().enumerate() {
            *v = i as u8;
        }
        for i in 0..256usize {
            let j = match variant {
                // Always draw, including bound == 1 at i == 255. Java
                // `nextInt(1)` returns 0 via the power-of-two path but
                // still consumes one `next(31)` LCG step; skipping that
                // draw (the pre-R2 candidate) shifts the three offset
                // draws below by one stream position.
                ShuffleVariant::ForwardRemaining => {
                    i + rand.next_int_bound((256 - i) as i32) as usize
                }
                ShuffleVariant::AnySwap => rand.next_int_bound(256) as usize,
            };
            p.swap(i, j);
        }
        let mut permutation = [0u8; 512];
        permutation[..256].copy_from_slice(&p);
        permutation[256..].copy_from_slice(&p);
        // Offsets drawn after the shuffle, in x/y/z order, each
        // `nextDouble() * 256` (report §2.3, MED-HIGH). This order keeps
        // the draw stream shared with the next octave's shuffle.
        let x_offset = rand.next_double() * 256.0;
        let y_offset = rand.next_double() * 256.0;
        let z_offset = rand.next_double() * 256.0;
        Self {
            permutation,
            x_offset,
            y_offset,
            z_offset,
        }
    }

    pub fn permutation(&self) -> &[u8; 512] {
        &self.permutation
    }

    pub fn sample(&self, x: f64, y: f64, z: f64) -> f64 {
        let x = x + self.x_offset;
        let y = y + self.y_offset;
        let z = z + self.z_offset;

        // Java MathHelper.floor_double semantics for the ranges noise sees
        // (floor toward -inf). f64::floor matches for finite inputs.
        let xi = x.floor() as i64;
        let yi = y.floor() as i64;
        let zi = z.floor() as i64;
        let xf = x - xi as f64;
        let yf = y - yi as f64;
        let zf = z - zi as f64;
        let x = (xi & 255) as usize;
        let y = (yi & 255) as usize;
        let z = (zi & 255) as usize;

        // Hoisted permutation slice local; all indices go through
        // `perm_at` (`get_unchecked`). Safety proof: `x`/`y`/`z` above are
        // in 0..=255 (`& 255`) and every entry is a `u8`, so
        // `a = p[x] + y` and `b = p[x + 1] + y` are <= 510, and
        // `aa`/`ab`/`ba`/`bb` (entry + `z`) are likewise <= 510. Hence
        // every index used below, including the `+ 1` forms, is <= 511.
        let p = &self.permutation;
        let a = perm_at(p, x) as usize + y;
        let aa = perm_at(p, a) as usize + z;
        let ab = perm_at(p, a + 1) as usize + z;
        let b = perm_at(p, x + 1) as usize + y;
        let ba = perm_at(p, b) as usize + z;
        let bb = perm_at(p, b + 1) as usize + z;
        debug_assert!(aa + 1 < 512 && ab + 1 < 512 && ba + 1 < 512 && bb + 1 < 512);

        let u = fade(xf);
        let v = fade(yf);
        let w = fade(zf);
        // Same subtractions the original inlined per `grad` call, hoisted
        // so each is computed once; the values are bit-identical.
        let xf_m1 = xf - 1.0;
        let yf_m1 = yf - 1.0;
        let zf_m1 = zf - 1.0;

        // Trilinear interpolation tree (candidate form, Agent 10 P0):
        //   lerp(w, lerp(v, lerp(u, gAA, gBA), lerp(u, gAB, gBB)),
        //           lerp(v, lerp(u, gAA1, gBA1), lerp(u, gAB1, gBB1)))
        let a1 = lerp(
            u,
            grad(perm_at(p, aa), xf, yf, zf),
            grad(perm_at(p, ba), xf_m1, yf, zf),
        );
        let a2 = lerp(
            u,
            grad(perm_at(p, ab), xf, yf_m1, zf),
            grad(perm_at(p, bb), xf_m1, yf_m1, zf),
        );
        let a3 = lerp(
            u,
            grad(perm_at(p, aa + 1), xf, yf, zf_m1),
            grad(perm_at(p, ba + 1), xf_m1, yf, zf_m1),
        );
        let a4 = lerp(
            u,
            grad(perm_at(p, ab + 1), xf, yf_m1, zf_m1),
            grad(perm_at(p, bb + 1), xf_m1, yf_m1, zf_m1),
        );
        lerp(w, lerp(v, a1, a2), lerp(v, a3, a4))
    }
}

/// Octave wrapper: sum of ImprovedNoise octaves, frequency ×2 and
/// amplitude ×½ per octave.
///
/// Seeding (R2 fix, report §2.3/cause #2a): every octave is constructed
/// directly from the one shared Random passed to [`NoiseOctaves::new`],
/// in octave order, so octave *i+1*'s shuffle/offsets continue the
/// stream exactly where octave *i* stopped. The previous candidate form
/// seeded each octave with a fresh `Random(rand.nextLong())`; that form
/// is deleted.
pub struct NoiseOctaves {
    pub octaves: Vec<ImprovedNoise>,
    /// Per-octave `(freq_factor, amp_factor)` = `(2^i, (1/2)^i)`, built
    /// alongside `octaves` in [`NoiseOctaves::new`] by the same repeated
    /// `*= 2.0` / `*= 0.5` steps the sampling loop used to perform per
    /// call. Invariant: `scales.len() == octaves.len()`.
    scales: Vec<(f64, f64)>,
}

impl NoiseOctaves {
    pub fn new(rand: &mut JavaRandom, count: usize, variant: ShuffleVariant) -> Self {
        let mut octaves = Vec::with_capacity(count);
        let mut scales = Vec::with_capacity(count);
        let mut freq_factor = 1.0f64;
        let mut amp_factor = 1.0f64;
        for _ in 0..count {
            // Shared stream: no nextLong(), no fresh Random per octave.
            octaves.push(ImprovedNoise::from_random(rand, variant));
            scales.push((freq_factor, amp_factor));
            freq_factor *= 2.0;
            amp_factor *= 0.5;
        }
        Self { octaves, scales }
    }

    pub fn with_seed(seed: i64, count: usize, variant: ShuffleVariant) -> Self {
        Self::new(&mut JavaRandom::new(seed), count, variant)
    }

    /// Sum over octaves: octave i sampled at (x·2^i·scale, ...) with
    /// amplitude (½)^i · amp. Starting scale/amp are call-site parameters
    /// in 1.8.9 (several overloads exist); defaults here are 1.0/1.0.
    pub fn sample(&self, x: f64, y: f64, z: f64) -> f64 {
        self.sample_scaled(x, y, z, 1.0, 1.0)
    }

    pub fn sample_scaled(&self, x: f64, y: f64, z: f64, scale: f64, amp: f64) -> f64 {
        debug_assert_eq!(self.octaves.len(), self.scales.len());
        let mut result = 0.0;
        // Sequential accumulation in octave order. Freq factors are exact
        // powers of two (multiplying by 2^i is bit-identical to iterated
        // doubling for finite scales). Amp is halved ITERATIVELY from the
        // caller's amp (not amp * (1/2)^i): the two forms differ by 1 ulp
        // in the subnormal range, and bit-exactness wins over the table
        // lookup here (R2 review).
        let mut octave_amp = amp;
        for (oct, &(freq_factor, _amp_factor)) in self.octaves.iter().zip(self.scales.iter()) {
            let freq = scale * freq_factor;
            result += oct.sample(x * freq, y * freq, z * freq) * octave_amp;
            octave_amp *= 0.5;
        }
        result
    }

    /// 2D sampling candidate: y fixed at 0 (UNVERIFIED overload semantics).
    pub fn sample2d(&self, x: f64, z: f64) -> f64 {
        self.sample(x, 0.0, z)
    }
}

/// Octave counts of the vanilla chunk-provider terrain noises, in
/// construction order (PUBLIC-KNOWLEDGE MED, report §2.3/§3 row 5):
/// low 16, high 16, selector 8, surface 4, main 10, depth 16.
pub const VANILLA_LOW_OCTAVES: usize = 16;
/// See [`VANILLA_LOW_OCTAVES`].
pub const VANILLA_HIGH_OCTAVES: usize = 16;
/// See [`VANILLA_LOW_OCTAVES`].
pub const VANILLA_SELECTOR_OCTAVES: usize = 8;
/// See [`VANILLA_LOW_OCTAVES`].
pub const VANILLA_SURFACE_OCTAVES: usize = 4;
/// See [`VANILLA_LOW_OCTAVES`]. The 10-octave main noise did not exist in
/// the pre-R2 candidate at all.
pub const VANILLA_MAIN_OCTAVES: usize = 10;
/// See [`VANILLA_LOW_OCTAVES`].
pub const VANILLA_DEPTH_OCTAVES: usize = 16;

/// The six terrain noise objects built by the vanilla chunk provider
/// from its constructor Random, in vanilla construction order.
///
/// Construction order matters because every octave draws from the one
/// shared stream: building depth 4th instead of 6th (the pre-R2
/// candidate's order in `terrain.rs`), or omitting `main`, permutes
/// every subsequently constructed octave. Field declaration order below
/// is *not* the construction order — [`ChunkProviderNoises::from_random`]
/// constructs sequentially low → high → selector → surface → main →
/// depth.
///
/// Deliberately excluded: the reported 8-octave mob-spawner noise. Its
/// position in the stream (interleaved with the terrain objects, or
/// built elsewhere) is unverified (report §2.3) and it does not affect
/// terrain; including it at a guessed position would desync every
/// terrain octave after it. Pin its position by golden fit before adding.
///
/// `terrain.rs` does not consume this set yet (R2 lane boundary: the
/// integrator swaps its five individually-built objects for this set,
/// adding the `main` field to `TerrainGenerator`). Confidence: counts
/// and order MED; any deviation is a stage-2 golden-fit knob (report §7).
pub struct ChunkProviderNoises {
    pub low: NoiseOctaves,
    pub high: NoiseOctaves,
    pub selector: NoiseOctaves,
    pub surface: NoiseOctaves,
    pub main: NoiseOctaves,
    pub depth: NoiseOctaves,
}

impl ChunkProviderNoises {
    /// Build all six objects from one continuing stream, in vanilla
    /// order (low, high, selector, surface, main, depth).
    pub fn from_random(rand: &mut JavaRandom, variant: ShuffleVariant) -> Self {
        let low = NoiseOctaves::new(rand, VANILLA_LOW_OCTAVES, variant);
        let high = NoiseOctaves::new(rand, VANILLA_HIGH_OCTAVES, variant);
        let selector = NoiseOctaves::new(rand, VANILLA_SELECTOR_OCTAVES, variant);
        let surface = NoiseOctaves::new(rand, VANILLA_SURFACE_OCTAVES, variant);
        let main = NoiseOctaves::new(rand, VANILLA_MAIN_OCTAVES, variant);
        let depth = NoiseOctaves::new(rand, VANILLA_DEPTH_OCTAVES, variant);
        Self {
            low,
            high,
            selector,
            surface,
            main,
            depth,
        }
    }

    /// [`ChunkProviderNoises::from_random`] on a fresh `Random(seed)` —
    /// the chunk-provider constructor stream for one world seed.
    pub fn with_seed(seed: i64, variant: ShuffleVariant) -> Self {
        Self::from_random(&mut JavaRandom::new(seed), variant)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permutation_is_bijection_and_doubled() {
        for variant in [ShuffleVariant::ForwardRemaining, ShuffleVariant::AnySwap] {
            let n = ImprovedNoise::with_seed(42, variant);
            let p = n.permutation();
            let mut seen = [false; 256];
            for i in 0..256 {
                assert_eq!(p[i + 256], p[i], "doubled table mismatch");
                assert!(!seen[p[i] as usize], "duplicate permutation entry");
                seen[p[i] as usize] = true;
            }
        }
    }

    #[test]
    fn offsets_in_range_and_deterministic() {
        let a = ImprovedNoise::with_seed(1234, ShuffleVariant::ForwardRemaining);
        let b = ImprovedNoise::with_seed(1234, ShuffleVariant::ForwardRemaining);
        assert_eq!(a.permutation(), b.permutation());
        assert_eq!(a.x_offset, b.x_offset);
        for off in [a.x_offset, a.y_offset, a.z_offset] {
            assert!((0.0..256.0).contains(&off), "offset {off}");
        }
        let c = ImprovedNoise::with_seed(4321, ShuffleVariant::ForwardRemaining);
        assert_ne!(a.permutation(), c.permutation());
    }

    #[test]
    fn sample_is_finite_deterministic_bounded() {
        let n = ImprovedNoise::with_seed(7, ShuffleVariant::ForwardRemaining);
        for (x, y, z) in [
            (0.0, 0.0, 0.0),
            (1.5, -2.25, 3.75),
            (100.3, 64.0, -50.7),
            (-999.9, 0.1, 888.8),
        ] {
            let v1 = n.sample(x, y, z);
            let v2 = n.sample(x, y, z);
            assert_eq!(v1, v2);
            assert!(v1.is_finite());
            assert!(v1.abs() <= 2.0, "perlin sample out of range: {v1}");
        }
    }

    #[test]
    fn sample_matches_independent_python_reference_candidate() {
        // Expected values computed 2026-12-15 by an independent Python
        // implementation of the SAME candidate algorithm (JavaRandom +
        // ForwardRemaining shuffle WITH the bound-1 draw at i=255
        // consumed + trilinear tree), written from the Java LCG spec
        // and the report §2.3 form. Cross-check of the method: the same
        // Python port with the bound-1 draw skipped reproduces the
        // pre-R2 pins exactly (0.4683434024889664, 0.04899957538799957,
        // -0.05450185358695751, 0.07889564884745641) and offsets
        // (22.257..., 205.157..., 206.391...), so the delta below is
        // exactly the one-step stream shift, nothing else. The
        // permutation is unchanged (the i=255 swap is a self-swap);
        // only the offsets — and hence every sample — moved.
        // This pins the Rust port to the candidate form; it does NOT
        // prove Mojang's variant (Agent 10 P0 — golden heightmap
        // fitting decides).
        let n = ImprovedNoise::with_seed(7, ShuffleVariant::ForwardRemaining);
        assert_eq!(n.x_offset, 132.65691681440234);
        assert_eq!(n.y_offset, 16.956641411651333);
        assert_eq!(n.z_offset, 162.59270469356224);
        let cases = [
            ((0.0, 0.0, 0.0), -0.2550342107761528),
            ((1.5, -2.25, 3.75), -0.5984564624993327),
            ((100.3, 64.0, -50.7), -0.06225044069660868),
            ((-999.9, 0.1, 888.8), -0.014035043759015639),
        ];
        for ((x, y, z), expected) in cases {
            let v = n.sample(x, y, z);
            assert!(
                (v - expected).abs() < 1e-12,
                "sample({x},{y},{z}) = {v}, expected {expected}"
            );
        }
        // Lattice-point invariant: sampling exactly at (-offset) hits a
        // lattice corner whose gradient dot (0,0,0) is 0.
        assert_eq!(n.sample(-n.x_offset, -n.y_offset, -n.z_offset), 0.0);
    }

    #[test]
    fn octaves_single_equals_base_and_sums() {
        // Shared-stream form (R2): a 1-octave wrapper on Random(99) is
        // exactly ImprovedNoise on Random(99) — no nextLong() reseed.
        let one = NoiseOctaves::with_seed(99, 1, ShuffleVariant::ForwardRemaining);
        let base = ImprovedNoise::with_seed(99, ShuffleVariant::ForwardRemaining);
        assert!((one.sample(3.3, 1.1, -2.2) - base.sample(3.3, 1.1, -2.2)).abs() < 1e-12);

        // The deleted pre-R2 form (fresh Random(nextLong()) per octave)
        // must NOT match: it is a different stream position.
        let old_form = ImprovedNoise::with_seed(
            {
                let mut r = JavaRandom::new(99);
                r.next_long()
            },
            ShuffleVariant::ForwardRemaining,
        );
        assert_ne!(one.octaves[0].permutation(), old_form.permutation());

        let many = NoiseOctaves::with_seed(99, 4, ShuffleVariant::ForwardRemaining);
        assert!(many.sample(3.3, 1.1, -2.2).is_finite());
        assert!(many.sample2d(10.0, 20.0).is_finite());
    }

    #[test]
    fn shuffle_variants_differ() {
        let a = ImprovedNoise::with_seed(42, ShuffleVariant::ForwardRemaining);
        let b = ImprovedNoise::with_seed(42, ShuffleVariant::AnySwap);
        assert_ne!(a.permutation(), b.permutation());
    }

    // -- R2: dependency Random provenance ----------------------------------
    // noise.rs does NOT implement Java Random locally: `mc189-java-math`
    // is already a dependency of this crate (Cargo.toml) and is used as
    // the shared stream everywhere above. The pins below pin that
    // dependency's documented 48-bit LCG behaviour (multiplier
    // 0x5DEECE66D, addend 0xB, mask (1<<48)-1) against values derived
    // 2026-12-15 from the LCG spec in an independent Python port, which
    // agree with the classic published Java examples
    // (Random(42).nextInt() / nextDouble()).

    #[test]
    fn java_random_dependency_known_vectors() {
        let mut r = JavaRandom::new(42);
        assert_eq!(r.next_int(), -1_170_105_035);
        let mut r = JavaRandom::new(42);
        assert_eq!(r.next_double(), 0.7275636800328681);
        let mut r = JavaRandom::new(0);
        assert_eq!(r.next_int(), -1_155_484_576);
        let mut r = JavaRandom::new(42);
        assert_eq!(r.next_long(), -5_025_562_857_975_149_833);
    }

    #[test]
    fn bound_one_draw_consumes_stream_state() {
        // Java nextInt(1) always returns 0 (power-of-two path:
        // (1 * next(31)) >> 31 == 0) but still consumes one next(31).
        let mut with = JavaRandom::new(42);
        let raw_before = with.raw_seed();
        assert_eq!(with.next_int_bound(1), 0);
        assert_ne!(
            with.raw_seed(),
            raw_before,
            "bound-1 draw must advance state"
        );

        // Explicit sequence test: the value AFTER a bound-1 draw differs
        // from the value at the same stream position without it.
        let after_with = with.next_int();
        let mut without = JavaRandom::new(42);
        let after_without = without.next_int();
        assert_eq!(after_without, -1_170_105_035);
        assert_eq!(after_with, 234_785_527);
        assert_ne!(after_with, after_without);
    }

    #[test]
    fn bound_one_skip_would_shift_offsets() {
        // Construction-level pin of bug #2: manually replicating the
        // pre-R2 skip of the i=255 draw yields the same permutation
        // (self-swap) but different offsets. The consumed form's
        // offsets are the Python-derived pins in
        // sample_matches_independent_python_reference_candidate.
        let mut rand = JavaRandom::new(7);
        let mut p = [0u8; 256];
        for (i, v) in p.iter_mut().enumerate() {
            *v = i as u8;
        }
        for i in 0..256usize {
            let j = if 256 - i <= 1 {
                i
            } else {
                i + rand.next_int_bound((256 - i) as i32) as usize
            };
            p.swap(i, j);
        }
        let skipped_x = rand.next_double() * 256.0;
        assert_eq!(skipped_x, 22.257360527767474);

        let n = ImprovedNoise::with_seed(7, ShuffleVariant::ForwardRemaining);
        assert_eq!(&n.permutation()[..256], &p[..]);
        assert_ne!(n.x_offset, skipped_x);
        assert_eq!(n.x_offset, 132.65691681440234);
    }

    fn assert_same_noise(a: &ImprovedNoise, b: &ImprovedNoise) {
        assert_eq!(a.permutation(), b.permutation());
        assert_eq!(a.x_offset, b.x_offset);
        assert_eq!(a.y_offset, b.y_offset);
        assert_eq!(a.z_offset, b.z_offset);
    }

    fn assert_same_octaves(a: &NoiseOctaves, b: &NoiseOctaves) {
        assert_eq!(a.octaves.len(), b.octaves.len());
        for (x, y) in a.octaves.iter().zip(b.octaves.iter()) {
            assert_same_noise(x, y);
        }
    }

    #[test]
    fn octaves_share_one_stream_deterministically() {
        // Bug #1 fix: octave 0 is ImprovedNoise on the seed stream;
        // octave 1 continues that same stream (NOT a fresh
        // Random(nextLong()) — the deleted form, checked in
        // octaves_single_equals_base_and_sums).
        let seed = 3364116392406593341;
        let mut rand = JavaRandom::new(seed);
        let first = ImprovedNoise::from_random(&mut rand, ShuffleVariant::ForwardRemaining);
        let second = ImprovedNoise::from_random(&mut rand, ShuffleVariant::ForwardRemaining);

        let octaves = NoiseOctaves::with_seed(seed, 4, ShuffleVariant::ForwardRemaining);
        assert_same_noise(&octaves.octaves[0], &first);
        assert_same_noise(&octaves.octaves[1], &second);

        // Determinism: same seed -> identical octave offsets/perms.
        let again = NoiseOctaves::with_seed(seed, 4, ShuffleVariant::ForwardRemaining);
        assert_same_octaves(&octaves, &again);
        // Different seed -> different stream.
        let other = NoiseOctaves::with_seed(seed + 1, 4, ShuffleVariant::ForwardRemaining);
        assert_ne!(
            octaves.octaves[1].permutation(),
            other.octaves[1].permutation()
        );
    }

    #[test]
    fn ten_octave_main_noise_construction_smoke() {
        // Bug #3: the 10-octave main noise exists and constructs
        // (16/16/8/4/10/16 via ChunkProviderNoises).
        let set = ChunkProviderNoises::with_seed(42, ShuffleVariant::ForwardRemaining);
        assert_eq!(set.low.octaves.len(), VANILLA_LOW_OCTAVES);
        assert_eq!(set.high.octaves.len(), VANILLA_HIGH_OCTAVES);
        assert_eq!(set.selector.octaves.len(), VANILLA_SELECTOR_OCTAVES);
        assert_eq!(set.surface.octaves.len(), VANILLA_SURFACE_OCTAVES);
        assert_eq!(set.main.octaves.len(), VANILLA_MAIN_OCTAVES);
        assert_eq!(set.depth.octaves.len(), VANILLA_DEPTH_OCTAVES);

        let main = NoiseOctaves::with_seed(42, 10, ShuffleVariant::ForwardRemaining);
        assert_eq!(main.octaves.len(), 10);
        for (x, z) in [(0.0, 0.0), (10.5, -3.25), (-100.0, 200.0)] {
            let v = main.sample2d(x, z);
            assert!(v.is_finite(), "main sample2d({x},{z}) = {v}");
            assert_eq!(v, main.sample2d(x, z), "main noise must be deterministic");
        }
        assert!(main.sample(1.0, 2.0, 3.0).is_finite());
    }

    #[test]
    fn chunk_provider_noises_vanilla_order_and_depth_position() {
        // ChunkProviderNoises must equal building the six objects
        // manually, in order, from one continuing stream.
        let seed = 42;
        let variant = ShuffleVariant::ForwardRemaining;
        let mut rand = JavaRandom::new(seed);
        let low = NoiseOctaves::new(&mut rand, VANILLA_LOW_OCTAVES, variant);
        let high = NoiseOctaves::new(&mut rand, VANILLA_HIGH_OCTAVES, variant);
        let selector = NoiseOctaves::new(&mut rand, VANILLA_SELECTOR_OCTAVES, variant);
        let surface = NoiseOctaves::new(&mut rand, VANILLA_SURFACE_OCTAVES, variant);
        let main = NoiseOctaves::new(&mut rand, VANILLA_MAIN_OCTAVES, variant);
        let depth = NoiseOctaves::new(&mut rand, VANILLA_DEPTH_OCTAVES, variant);

        let set = ChunkProviderNoises::with_seed(seed, variant);
        assert_same_octaves(&set.low, &low);
        assert_same_octaves(&set.high, &high);
        assert_same_octaves(&set.selector, &selector);
        assert_same_octaves(&set.surface, &surface);
        assert_same_octaves(&set.main, &main);
        assert_same_octaves(&set.depth, &depth);

        // Order sensitivity (the pre-R2 terrain.rs bug): building
        // depth 4th (low/high/selector/depth) lands depth on a
        // different stream position than vanilla order (6th), so its
        // first octave differs. This is why order is a correctness
        // issue, not a style issue, on a shared stream.
        let mut old_rand = JavaRandom::new(seed);
        let _ = NoiseOctaves::new(&mut old_rand, VANILLA_LOW_OCTAVES, variant);
        let _ = NoiseOctaves::new(&mut old_rand, VANILLA_HIGH_OCTAVES, variant);
        let _ = NoiseOctaves::new(&mut old_rand, VANILLA_SELECTOR_OCTAVES, variant);
        let old_depth = NoiseOctaves::new(&mut old_rand, VANILLA_DEPTH_OCTAVES, variant);
        assert_ne!(
            old_depth.octaves[0].permutation(),
            set.depth.octaves[0].permutation()
        );
    }
}
