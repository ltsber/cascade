//! Improved Perlin noise — candidate implementation for 1.8.9 compatibility.
//!
//! The mathematical family (permutation-doubled lattice, fade curve
//! t³(t(6t−15)+10), 16-case gradient selection, trilinear interpolation)
//! is the canonical public Perlin improved-noise definition. What is
//! **UNVERIFIED** (Agent 10 P0 #1/#2) is Mojang's exact permutation-shuffle
//! loop and octave seeding form. The shuffle is therefore parameterized by
//! [`ShuffleVariant`]; the default candidate must be confirmed or replaced
//! by golden heightmap fitting before any worldgen claim. See WORLDGEN.md.

use mc189_java_math::JavaRandom;

/// How the 256-entry permutation is shuffled from a seeded Random.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShuffleVariant {
    /// Forward remaining-range swap: for i in 0..256, swap p[i] with
    /// p[i + rand.nextInt(256 - i)] — wait, at i=255 bound is 1.
    /// (Candidate A; standard Fisher-Yates forward form used by public
    /// improved-noise ports. UNVERIFIED against 1.8.9 goldens.)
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

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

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
                ShuffleVariant::ForwardRemaining => {
                    if 256 - i <= 1 {
                        i
                    } else {
                        i + rand.next_int_bound((256 - i) as i32) as usize
                    }
                }
                ShuffleVariant::AnySwap => rand.next_int_bound(256) as usize,
            };
            p.swap(i, j);
        }
        let mut permutation = [0u8; 512];
        permutation[..256].copy_from_slice(&p);
        permutation[256..].copy_from_slice(&p);
        // Offsets drawn after the shuffle (order UNVERIFIED, P0).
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

        let p = &self.permutation;
        let a = p[x] as usize + y;
        let aa = p[a] as usize + z;
        let ab = p[a + 1] as usize + z;
        let b = p[x + 1] as usize + y;
        let ba = p[b] as usize + z;
        let bb = p[b + 1] as usize + z;

        let u = fade(xf);
        let v = fade(yf);
        let w = fade(zf);

        // Trilinear interpolation tree (candidate form, Agent 10 P0):
        //   lerp(w, lerp(v, lerp(u, gAA, gBA), lerp(u, gAB, gBB)),
        //           lerp(v, lerp(u, gAA1, gBA1), lerp(u, gAB1, gBB1)))
        let a1 = lerp(u, grad(p[aa], xf, yf, zf), grad(p[ba], xf - 1.0, yf, zf));
        let a2 = lerp(
            u,
            grad(p[ab], xf, yf - 1.0, zf),
            grad(p[bb], xf - 1.0, yf - 1.0, zf),
        );
        let a3 = lerp(
            u,
            grad(p[aa + 1], xf, yf, zf - 1.0),
            grad(p[ba + 1], xf - 1.0, yf, zf - 1.0),
        );
        let a4 = lerp(
            u,
            grad(p[ab + 1], xf, yf - 1.0, zf - 1.0),
            grad(p[bb + 1], xf - 1.0, yf - 1.0, zf - 1.0),
        );
        lerp(w, lerp(v, a1, a2), lerp(v, a3, a4))
    }
}

/// Octave wrapper: sum of ImprovedNoise octaves, frequency ×2 and
/// amplitude ×½ per octave (candidate seeding: `nextLong()` per octave
/// from the supplied Random — UNVERIFIED, Agent 10 P0 #2).
pub struct NoiseOctaves {
    pub octaves: Vec<ImprovedNoise>,
}

impl NoiseOctaves {
    pub fn new(rand: &mut JavaRandom, count: usize, variant: ShuffleVariant) -> Self {
        let mut octaves = Vec::with_capacity(count);
        for _ in 0..count {
            let seed = rand.next_long();
            octaves.push(ImprovedNoise::with_seed(seed, variant));
        }
        Self { octaves }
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
        let mut result = 0.0;
        let mut freq = scale;
        let mut a = amp;
        for oct in &self.octaves {
            result += oct.sample(x * freq, y * freq, z * freq) * a;
            freq *= 2.0;
            a *= 0.5;
        }
        result
    }

    /// 2D sampling candidate: y fixed at 0 (UNVERIFIED overload semantics).
    pub fn sample2d(&self, x: f64, z: f64) -> f64 {
        self.sample(x, 0.0, z)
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
        // Expected values computed 2026-12-13 by an independent Python
        // implementation of the SAME candidate algorithm (JavaRandom +
        // ForwardRemaining shuffle + trilinear tree). This pins the Rust
        // port to the candidate; it does NOT prove the candidate is
        // Mojang's variant (Agent 10 P0 — golden heightmap fitting decides).
        let n = ImprovedNoise::with_seed(7, ShuffleVariant::ForwardRemaining);
        let cases = [
            ((0.0, 0.0, 0.0), 0.4683434024889664),
            ((1.5, -2.25, 3.75), 0.04899957538799957),
            ((100.3, 64.0, -50.7), -0.05450185358695751),
            ((-999.9, 0.1, 888.8), 0.07889564884745641),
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
        let one = NoiseOctaves::with_seed(99, 1, ShuffleVariant::ForwardRemaining);
        let base = ImprovedNoise::with_seed(
            {
                let mut r = JavaRandom::new(99);
                r.next_long()
            },
            ShuffleVariant::ForwardRemaining,
        );
        assert!((one.sample(3.3, 1.1, -2.2) - base.sample(3.3, 1.1, -2.2)).abs() < 1e-12);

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
}
