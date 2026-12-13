# Roadmap

Canonical order + statuses live in TODO.md (Phases 0–15). Summary:

1. **Phase 0–1**: todo, workspace, installation inventory — *in progress*
   (todo done; inventory done; git/workspace skeleton landing now).
2. **Phase 2–3**: architecture freeze; exact Java primitives — Random done.
3. **Phase 4–5**: exact worldgen + Anvil — the critical path; differential
   harness built *before* terrain code is trusted.
4. **Phase 6–10**: registries, gameplay, rendering, GUI, audio.
5. **Phase 11**: Protocol 47 multiplayer.
6. **Phase 12**: native Rust mods (+ Forge feasibility track).
7. **Phase 13–14**: staged agent batches (30–50 total across project),
   continuous differential verification.
8. **Phase 15**: acceptance audit — no status without evidence.

## Vertical slices (Agent 36)

M0 (in M1 entry): chunk model + string-ID registry + exact noise + diff
harness skeleton -> M1 headless exact chunk gen (corpus: user seeds +
fresh oracle chunks + edge seeds; structures = M1b) -> M2a Anvil read
(write = M5) -> M3 glow static chunk vs screenshot -> M4a headless physics
traces -> M4b first-person break/place -> M5a world create/save backend
(original loads Rust worlds) -> M5b menus -> M6 survival basics -> M7
protocol47 (codec/golden spike pulled forward to ~M3) -> M8 data-driven
mods subset (NOT full ABI; vanilla corpus must pass mods-off).

No deadline. Correctness over speed at every phase gate.
