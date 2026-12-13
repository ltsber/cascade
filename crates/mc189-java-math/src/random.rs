//! Exact behavioral reproduction of `java.util.Random` (the legacy 48-bit
//! LCG specified by the Java documentation). This is an independent
//! implementation of the *documented algorithm*, written so that every
//! 1.8.9 world-generation / loot / gameplay consumer of `Random` sees the
//! identical stream the original game sees.

pub struct JavaRandom {
    seed: u64,
    next_next_gaussian: f64,
    have_next_next_gaussian: bool,
}

const MULTIPLIER: u64 = 0x5DEECE66D;
const ADDEND: u64 = 0xB;
const MASK: u64 = (1u64 << 48) - 1;

impl JavaRandom {
    pub fn new(seed: i64) -> Self {
        let mut r = Self {
            seed: 0,
            next_next_gaussian: 0.0,
            have_next_next_gaussian: false,
        };
        r.set_seed(seed);
        r
    }

    pub fn set_seed(&mut self, seed: i64) {
        self.seed = ((seed as u64) ^ MULTIPLIER) & MASK;
        self.have_next_next_gaussian = false;
    }

    /// Raw 48-bit state (for tests / debugging only).
    pub fn raw_seed(&self) -> u64 {
        self.seed
    }

    fn next(&mut self, bits: u32) -> i32 {
        // Java: seed = (seed * 0x5DEECE66D + 0xB) & ((1<<48)-1); return (int)(seed >>> (48-bits))
        self.seed = self.seed.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & MASK;
        (self.seed >> (48 - bits)) as i32
    }

    pub fn next_int(&mut self) -> i32 {
        self.next(32)
    }

    /// Java `nextInt(bound)`. Panics on bound <= 0 like Java's
    /// IllegalArgumentException (callers in generation check bounds).
    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound must be positive");
        let mut r = self.next(31);
        let m = bound - 1;
        if bound & m == 0 {
            // bound is a power of two
            r = ((bound as i64 * r as i64) >> 31) as i32;
        } else {
            let mut u = r;
            loop {
                r = u % bound;
                // Java: for (int u = r; u - (r = u % bound) + m < 0; u = next(31))
                // int arithmetic wraps in Java; reproduce with wrapping ops.
                if u.wrapping_sub(r).wrapping_add(m) >= 0 {
                    break;
                }
                u = self.next(31);
            }
        }
        r
    }

    pub fn next_long(&mut self) -> i64 {
        // Java: ((long)(next(32)) << 32) + next(32)  (int second operand sign-extends)
        ((self.next(32) as i64) << 32).wrapping_add(self.next(32) as i64)
    }

    pub fn next_boolean(&mut self) -> bool {
        self.next(1) != 0
    }

    pub fn next_float(&mut self) -> f32 {
        // Java: next(24) / (float)(1 << 24)
        self.next(24) as f32 / (1u32 << 24) as f32
    }

    pub fn next_double(&mut self) -> f64 {
        // Java: (((long)(next(26)) << 27) + next(27)) / (double)(1L << 53)
        (((self.next(26) as i64) << 27).wrapping_add(self.next(27) as i64)) as f64
            / (1u64 << 53) as f64
    }

    pub fn next_bytes(&mut self, bytes: &mut [u8]) {
        let mut i = 0usize;
        while i < bytes.len() {
            let mut rnd = self.next_int();
            let n = core::cmp::min(bytes.len() - i, 4);
            for _ in 0..n {
                bytes[i] = rnd as u8;
                i += 1;
                rnd >>= 8;
            }
        }
    }

    pub fn next_gaussian(&mut self) -> f64 {
        if self.have_next_next_gaussian {
            self.have_next_next_gaussian = false;
            return self.next_next_gaussian;
        }
        let mut v1;
        let mut v2;
        let mut s;
        loop {
            v1 = 2.0 * self.next_double() - 1.0;
            v2 = 2.0 * self.next_double() - 1.0;
            s = v1 * v1 + v2 * v2;
            if s < 1.0 && s != 0.0 {
                break;
            }
        }
        let multiplier = (-2.0 * s.ln() / s).sqrt();
        self.next_next_gaussian = v2 * multiplier;
        self.have_next_next_gaussian = true;
        v1 * multiplier
    }
}

impl Default for JavaRandom {
    fn default() -> Self {
        Self::new(0)
    }
}
