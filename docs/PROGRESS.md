# Cascade — 100-Wave Program Progress

Plan: `docs/PLAN_100_WAVES.md` (approved by user). Pre-plan agents excluded from counts.
Plan agents launched: **152 / 2100** (+50 final test agents after Wave 100). Concurrency cap 6 (user directive); stopped-agent completion queue at top of TODO.md. Wave-3 gate signed PASS-WITH-EXCEPTIONS (bound/bare certifying reruns owed, competitor windows); repo PUBLIC. Post-restart relaunches: swim/eat code had landed (reports lost) — completer verifying live; hand/HUD/W4-spec relaunched. Waves 4–6 = animals (all 1.8.9 species, AI + original models). **Repo PUBLIC** (2026-12-14): history rewritten to purge the external-project name (tip tree unchanged), pushed `b6d67c2` + tag v0.1.0 moved to rewritten equivalent; README badges + building-stage banner live. GLITCHHUNT: Critical depth_mask/clear-order bug (fix landed in tree, A/B verification running); Important ticketed: atlas filter flip-flop/no-gutter, translucent insertion-order, unbounded retention. Mouse sensitivity fixed (X11 2× RawMotion duplication -> half scale, net 1.000×).
Effort instruction to all agents: maximum (xhigh).

## CHECKPOINT 2026-12-15 (user-directed stop — resume on "continue")

Stopped per user request; all agent lanes halted and tree committed +
pushed + released (v0.2.0) as a checkpoint, NOT a signed wave gate.
Contents: Wave 7 (atlas gutter, filter-by-texture, FAR 400, fluid-flow
sim + live flow, chunk eviction live PASS, pose/compare fixes) +
block system B1–B7 (198-block registry data, blockstate/model loader
340/1080, mesher real shapes wired into glow, survival breaking,
crack/particles live-verified, pick-block/give live-verified,
spawn-floor/graze/egg/void) + worldgen research (934-line report),
R2 noise fix (shared-stream, bound-1; worldgen lib 63) and R1 biome
GenLayer stage-1 (vanilla layer graph + magnify; spawn gate
1089/1089 DeepOcean radius-16 at seed 3364116392406593341 vs 0%
baseline; lib 71). Verification at checkpoint: workspace **988
passed / 0 failed / 7 ignored**, clippy `-D warnings` clean, fmt
clean, `check_public_tree.py --history` PASS. Wave-7 formal exit
gate NOT signed (Verifier owed); bound cert BLOCKED-BY-COMPETITOR
(W7 poll 532s labelled, §4.1 package owed), bare PASS carried from
T2 (stale-binary caveat). Resume queue (see TODO top): fix B1/B4
iron-gold Fortune flag (B4 is correct: no fortune multiplier),
wire registry drops into play breaking completion, R3 density fit,
R4 surface, R5 carve, R6 populate, R7 structures, R9 100-seed sweep,
then Wave 8 per plan. Worldgen end-to-end chunk match vs original
still ~0% until R3+ (biome stage fixed first per fitting order).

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
