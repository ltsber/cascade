# Cascade — 100-Wave Program Progress

Plan: `docs/PLAN_100_WAVES.md` (approved by user). Pre-plan agents excluded from counts.
Plan agents launched: **131 / 2100** (+50 final test agents after Wave 100). Concurrency cap 6 (user directive); stopped-agent completion queue at top of TODO.md. Wave-3 gate signed PASS-WITH-EXCEPTIONS (bound/bare certifying reruns owed, competitor windows); repo PUBLIC. Post-restart relaunches: swim/eat code had landed (reports lost) — completer verifying live; hand/HUD/W4-spec relaunched. Waves 4–6 = animals (all 1.8.9 species, AI + original models). **Repo PUBLIC** (2026-12-14): history rewritten to purge the external-project name (tip tree unchanged), pushed `b6d67c2` + tag v0.1.0 moved to rewritten equivalent; README badges + building-stage banner live. GLITCHHUNT: Critical depth_mask/clear-order bug (fix landed in tree, A/B verification running); Important ticketed: atlas filter flip-flop/no-gutter, translucent insertion-order, unbounded retention. Mouse sensitivity fixed (X11 2× RawMotion duplication -> half scale, net 1.000×).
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
| 2 (Foundation cont.) | 23 launched (48 cum.) | **PASS-WITH-WAIVER(host jitter)** (gate.sh exit 0, 491 tests; item (c) hitch bound NOT MET AS WRITTEN — KD#12 waiver signed) | Budgeted streaming (settled oracle exact, hitches 0.3–10.7s legacy → ≤53ms clean budgeted); voxel dedupe (parity exact); count-255 fixed; orphans deleted (−3.0GB); focus/wake L1+L2; golden_capture complement; -h/-V; idle 59.9 FPS, startup residual 0.02s |
| 3 (Foundation cont.) | 30 launched (78 cum. approx) | **PASS-WITH-EXCEPTIONS** (gate+release exit 0, 494 tests; bound/bare cert BLOCKED by competitor windows) | Restated bound + classifier; border PASS live; mouse 2.000× fix; swim/sneak/eat/hand/HUD/settings/gamemode wired (fix round); water FirstFrame + raycast-through-fluids + underwater light; depth-mask critical fix A/B proven; seed verified identical, terrain diverges (P0/P1 fitting queued) |
| 4 (Animals I) | 27 launched (105 cum. approx) | **PASS-WITH-EXCEPTIONS** (gate+release exit 0, 693 |
| 5 (Animals II) | 27 launched (132 cum. approx) | **PASS-WITH-EXCEPTIONS** (gate+release exit 0, 803 tests; bound/bare cert BLOCKED-BY-COMPETITOR) | Rabbit/horse/wolf/ocelot/squid/bat + breeding/interactions; killer-bunny fixed; Batch-C 18/18 |
| 6 (Animals III) | 26 launched (158 cum. approx) | **PASS-WITH-EXCEPTIONS** (gate+release exit 0, 849 tests; bound cert BLOCKED-BY-COMPETITOR) | Mooshroom (painted-only caps), natural spawning director, edge guard + PreyAttack stall fix, pose arbiter (horse extent WRONG owed), RD3/RD6 oracles exact | |
| 5 (Animals II) | 27 launched (132 cum. approx) | **PASS-WITH-EXCEPTIONS** (gate+release exit 0, 803 tests; bound/bare cert BLOCKED-BY-COMPETITOR, RD3/RD6 oracles exact) | Rabbit/horse/wolf/ocelot/squid/bat + breeding/interactions; killer-bunny fixed (KD#25); Batch-C 18/18 scenarios; live rabbit hop + bat flight PASS | tests; bound cert BLOCKED-BY-COMPETITOR) | Entity atlas + model boxes (pixel-derived), AnimalWorld+goals, pig/sheep/cow/chicken visible wandering live, sounds map stub; RD=3 oracle exact, radius-6 re-baseline owed |
