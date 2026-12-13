# World Generation — Exact 1.8.9 Behavioral Spec (summary)

Source: Agent 10 report (gai batch + public docs, confidence-marked) +
Agent 31 save evidence. **No constant below is trusted until golden-tested**
against fresh original-generated chunks (see TESTING.md). User's existing
saves are *not* pristine goldens (player edits/population state) — smoke
material only.

## Corrections locked in

- Biomes = discrete **GenLayer zoom pipeline** over integer IDs (continent
  seed → zooms → river → hills/snow/shore refinement → 1:1). No 16384
  climate lattice, no temperature-based biome selection (temp/rain now only
  drive surface/decoration).
- Sea level 63. Nether lava ≈31–32 (unresolved, P1). End = central island
  only (no outer islands/cities). Strongholds = pre-1.9 system (3 total).
- Population seed: `(chunkX*a + chunkZ*b) XOR worldSeed`, a/b = first two
  `nextLong()` from `Random(worldSeed)` forced odd. Sequential consumption
  in fixed stage order — any extra/missing draw desyncs the chunk.
- Slime-chunk formula is mob-spawn only, NOT terrain gen. Don't wire it in.

## P0 unknowns (block exact compatibility; golden-fit in this order)

1. ImprovedNoise permutation shuffle loop (direction/bound/swap) + offset
   draw order. Candidate implemented in `mc189-worldgen::noise` (moved from java-math per chief-architect D13: leaf stays Random+wrapping only)
   (`ForwardRemaining` shuffle: `j=i+nextInt(256-i)` form) — **UNVERIFIED**.
2. Octave seeding (`nextLong()` per octave) + wrapper starting-index/amp.
3. Noise-object construction order in chunk generator + population
   multiplier draw point.
4. GenLayer exact sequence, fuzzy-vs-normal zooms, river hash, island cell
   size/probability, negative-coord hashing.
5. Density lattice spacing (candidate 4 XZ / 8 Y), interpolation easing,
   selector blending, depth term, all literal offsets/scales ("683.??" —
   no sourced value exists; recover by fitting golden heightmaps).
6. Biome baseHeight/heightVariation incl. hilly/mutated variants.
7. Populate stage order + per-feature RNG consumption order.
8. Ore Y formulas (lapis triangular; emerald formula unknown) + blob walk.
9. Cave/ravine parameters (start-Y, steps, radii, branching, ravine profile).
10. Structure salts, grid spacing/offset (`nextInt(24)` candidate),
    stronghold distance/angle draws, mineshaft probability (0.001 vs 0.004
    conflicted), fortress spacing.

## P1 (feature-local)

Surface replacement depths, bedrock-roughness formula, decorator counts &
tree-selection odds, lake/disc generators, dungeon attempt/loot stream,
Nether lava level & bedrock, End island falloff/pillar draws, Anvil section
index order self-test (`(y&15)*256+(z&15)*16+(x&15)` candidate).

## Golden capture procedure (when executed)

Fresh disposable worlds, seeds {0,1,42,-1,Long.MIN,Long.MAX,1234567890123456789,…},
clean shutdown, copy saves read-only, SHA-256 regions. Compare stage-wise:
biomes → terrain (decoration masked) → carver-isolated → populate →
tile entities → lighting. First-mismatch coordinates reported; one §P0/P1
constant triaged per mismatch — never tune by aggregate counts.
