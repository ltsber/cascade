# Cascade — 100-Wave Program Progress

Plan: `docs/PLAN_100_WAVES.md` (approved by user). Pre-plan agents excluded from counts.
Plan agents launched: **25 / 2100** (+50 final test agents after Wave 100).
Effort instruction to all agents: maximum (xhigh).

## Pre-plan summary (not counted)
- Playable slice built & launched by user: runs, break works, ~4 FPS debug, cursor visible while locked, some textures missing.
- Wave 1 (pre-plan): P1 cursor/FPS-probe PASS(RP1), P2 GPU buffers PASS(RP2), P3 texture names PASS(RP3), P4 HOME_SCREEN_SPEC PASS(RP4), P5 panorama PASS(RP5).
- Wave 2 (pre-plan): H1 menu layout (RH1 reviewing), H2 splash PASS(RH2), H3 panorama_gl (running), M1 gamemode (RM1 reviewing).
- Known integrator fixes queued: WAYLAND_SOCKET check in play.rs; apply_layer_state texture-unit bug in glow_renderer; declare mod panorama in game main.rs; declare mod splash + mc189-java-math dep in mc189-gui.

## Wave log
| Wave | Agents launched (cum.) | Gate | Headlines |
|---|---:|---|---|
| 1 (Foundation) | 25 launched, PERF2 pending | **PASS** (gate.sh exit 0: 8 PASS / 0 FAIL / 3 SKIP, 470 tests) | 16-crate workspace unified; clippy/fmt clean tree-wide (game mod-level allows documented); gate.sh; golden candidate baselines pinned in-tree; release FPS median 59.7 idle (4 FPS was pre-GPU-buffer); .gitignore fixed (crate target/ dirs ignored) |
