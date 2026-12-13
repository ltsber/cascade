# Known Differences vs. Minecraft Java 1.8.9

Every discovered mismatch is tracked here with severity and the test that
pins it. Empty of *gameplay* differences so far — implementation is at
foundation stage; entries appear as differential testing begins.

| # | Area | Difference / risk | Severity | Test / resolution |
|---|---|---|---|---|
| 1 | `Random.nextGaussian` | Java `Math.log`/`sqrt` intrinsics may differ from Rust libm by ~1 ulp; RNG *consumption pattern* is exact (spare caching). May affect any 1.8.9 consumer of gaussian (verify per-use; most generation paths use nextInt/nextDouble). | Low (unverified impact) | Tolerance test in `mc189-java-math`; per-seed differential test when a consumer lands |
| 2b | ImprovedNoise shuffle/octave seeding | Candidate ForwardRemaining shuffle + nextLong-per-octave adopted in mc189-worldgen::noise; exact Mojang variant UNVERIFIED (Agent 10 P0). Styled as implementation, not yet a proven diff. | S0 if wrong (poisons all worldgen) — currently `Tracked` via golden-fit task | Python-reference pin test in noise.rs (candidate self-consistency only); heightmap golden fit in Phase 4 decides variant |
| 2 | NBT modified UTF-8 | Supplementary-plane characters arrive as surrogate pairs in Java modified UTF-8; decoder handles NUL special-case and BMP standard UTF-8, surrogate pairs best-effort. 1.8.9 save strings are overwhelmingly ASCII. | Low | Real-save parse test (Agent 31 findings; user's level.dat/playerdata) |
