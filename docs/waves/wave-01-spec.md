# Wave 1 (Foundation & Safety) — Specifier Briefs I1–I8, R1–R4, T1–T2, P1–P2, D1–D2, S1, V1

Plan: `docs/PLAN_100_WAVES.md` (template §30–54, Waves 1–5 exit:58–62).
Wave goal/exit: **one command builds/tests the whole repo clean** (`scripts/gate.sh` exit 0).
This file is the only deliverable of the Specifier. No agent commits. No agent edits
outside its owned files. All cargo: `TMPDIR=/home/ltsber/.cache/mc189-tmp`, jobs ≤2,
`--offline`, **one cargo process machine-wide at a time** (queue; never parallel).

## 1. Tree snapshot at spec time (2026-12-14 ~15:37 IST) — re-verify at launch

> ⚠️ **Load-bearing discrepancy vs the launch premise.** During inspection, concurrent
> pre-plan/batch-1 agents were actively editing (file mtimes minutes apart; cargo lock
> contention observed). Most Wave-1 items were *already landed in the working tree*
> by spec time. Every brief below is therefore **verify-first, idempotent**: confirm,
> fix only the residue. Do not redo landed work; do not claim it as Wave-1 output.

| Item | Launch premise | Verified now |
|---|---|---|
| Root members | 8 of 16 crates | **16/16** (`Cargo.toml` members = all `crates/*/`) |
| TEMP `[workspace]` tables | 8 crates | **0** (all converted to `*.workspace=true`) |
| Crate-local `Cargo.lock` | 5 dirs | **0** |
| Crate-local `target/` dirs | 6 dirs | **8 orphan dirs remain** (~3.1 GB): anvil 84M, audio 114M, game 1.3G, gui 217M, registry 20M, render 1.1G, sim 148M, testutil 57M |
| Crate `[profile.dev]` | render/sim had one | **none** (root profile governs) |
| Clippy `-D warnings` render | FAIL 11 (mesher hex×6, complex, elided; atlas derivable/map_or) | **PASS** (concurrent fixes: `0x00E0_FFAE` regrouping, `#[derive(Default)] #[default] Error` on `TooLargePolicy`, `is_some_and` ×2; remaining atlas `map_or(true,…)` at :359/:655 passes and must stay — see MSRV) |
| Clippy gui | FAIL 3 derivable (`screens.rs`) | **FAIL 1** (`screens.rs` fixed via derive+`#[default]`; residual `splash.rs:108` elided lifetime `pick_seeded<'a>`, exposed once splash was wired) |
| Clippy sim | not listed | **FAIL 11** (measured: `entities.rs` map_or×7 :1104,1190,1240,1282,1303,1322,1357; `inventory.rs:522` div_ceil, :523 single-match; `survival.rs:260,383` negated cmp) |
| Clippy game | (check) | **BLOCKED by sim** (own lints unknown until sim fixed) |
| Clippy other 12 crates | check quickly | **PASS** measured (core, java-math, nbt, world, worldgen incl. examples, assets, launcher, protocol47, anvil, registry, testutil, audio) |
| `cargo fmt --all --check` | sweep | **FAIL, 4 files/10 hunks**: `game/main.rs` (226,418,427,434,438), `game/play.rs` (6), `render/mesher.rs` (2131,2146,2169), `sim/redstone.rs` (882) |
| `scripts/gate.sh` | to create (I8) | **exists**, 500 lines, untracked (concurrent agent, 15:29): fmt/build/test/clippy + fallback/per-crate stages, public-tree, smokes, `--quick/--release`, jobs clamp ≤2, TMPDIR default, stale-binary refusal |
| `tools/check_public_tree.py` | exists? | **yes**, supports `--history`; rejects `.jar/.class/.mca/.mcr`, `local-assets/`, `level.dat*` |
| `scripts/build-launcher.sh` | exists | yes (release launcher tarball; unrelated to gate, must keep working) |
| testutil harness | golden.rs/seeds.rs? | **Complete library, unused on disk**: `golden.rs` (ChunkGolden v1 SHA-256 format, strict parser/writer+tests), `seeds.rs` (registry parser; 11-seed set in tests: 3 user + synthetic/edge), `sha256.rs` (NIST-tested, `sha256_domain`), `temp.rs`. **No `tests/golden/` dir, no `seeds.txt` file, no baseline goldens committed.** |
| Golden example | I6 to create | **Exists**: `crates/mc189-worldgen/examples/golden_hash.rs` (966 lines, FNV-1a candidate-baseline hash spec v1, `EMPTY_CHUNK_HASH=0xc00e_37e7_38ae_6104`, CLI+self-check+tests; explicitly *candidate, not vanilla*). Does **not** emit testutil ChunkGolden format |
| Integrator fixes (PROGRESS.md:11) | queued | **All 4 landed & verified in tree** (details in I7) |
| FPS probe | — | `play.rs`: `CASCADE_FPS_LOG=1` → every 120 frames `cascade-fps: frames= avg_ms= fps= loaded_chunks= prepared_chunks= vertices~`; `LOAD_RADIUS=3` (49 chunks); default seed `3364116392406593341`; debug ≈4 FPS (PROGRESS) |
| In-flight agents | H3/RM1/RH1 at premise | PROGRESS.md:10 listed H3 running, RH1/RM1 reviewing; by spec time their integrator fixes + batch-1 (clippy-render, golden-harness, gate) have landed. **Integrator must confirm quiescence (no owned-file edits ≥10 min, stable `git status`) before Batch B manifest work.** |

Re-verify commands (Phase 0, integrator, sequential, ≤2 min):
`cargo metadata --offline --no-deps --format-version 1` (expect 16 pkgs);
`grep -rn '^\[workspace\]$' crates/*/Cargo.toml` (expect none);
`ls crates/*/Cargo.lock crates/*/target -d` (expect only orphan targets);
`cargo clippy --offline --workspace --all-targets --keep-going -- -D warnings` (expect sim 11 + gui 1 + game-blocked);
`cargo fmt --all --check` (expect the 4 files above).

## 2. Frozen invariants (all agents)

1. **No behaviour change** in Wave 1 except I7's already-landed texture-unit fix (documented
   intentional rendering change). f64 operation order in noise/worldgen/sim **never** changes;
   no fast-math; worldgen candidate hashes (golden_hash FNV spec v1) must be **bit-identical**
   pre/post Wave 1 — T2/R3 verify (seed 42 + 3 user seeds, radius 0–1).
2. **MSRV `rust-version = 1.74`** (root `[workspace.package]`): local toolchain passes ≠ MSRV-safe.
   Allowed: `is_some_and` (1.70), `div_ceil` unsigned (1.73), `#[derive(Default)]`+`#[default]` (1.62).
   **Forbidden: `is_none_or` (1.82)** — keep/rewrite `map_or(true,…)` manually. Reviewers check.
3. Public APIs/signatures frozen. Clippy fixes must be semantics-identical (prove NaN/overflow
   edges where noted). ChunkGolden format v1 and FNV spec v1 frozen — never silently re-baseline.
4. Hashes/seeds are committed; **raw chunk/world data never committed** (TESTING.md oracle safety).
   Candidate baselines must be labelled candidate (generator field, see I6), never “vanilla golden”.
5. No commits, no network (`--offline` everywhere; gate exports `CARGO_NET_OFFLINE=true`), no sudo,
   no edits outside owned files, no parallel cargo. Cargo env on every invocation:
   `TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2 … -j 2 --offline`.
6. `.cargo/config.toml` already caps `jobs = 2` — do not raise it.

## 3. Sequencing (max ~6 concurrent; cargo strictly serialized by integrator queue)

- **Phase 0 — Integrator:** quiescence check + §1 re-verify snapshot. If state differs from §1,
  briefs still apply unchanged (verify-first). Announce “cargo free” windows.
- **Batch A (parallel, disjoint files):** I3, I4, I5, I6, I7 (verify-only until I5 lands for
  game clippy), I8 (read/audit; edits to `gate.sh` only). I6's dev-dep needs testutil as member —
  true at spec time; if refound non-member, I6 waits for I2.
- **Batch B (manifest-serialized):** I1 root-members playable lines **then** I2 root-members
  rest lines + orphan-target deletion. I1 and I2 **never edit root `Cargo.toml` concurrently**
  (same file, disjoint lines): I2 starts root edits only after I1 reports done. (At spec time
  both are verify-only; any missing line is added by its owner in that order.)
- **Then:** R1–R4 (parallel, read-only + scoped cargo in queue) → T1–T2 → P1–P2 → D1–D2 + S1 →
  V1 full gate → integrator rebuild + wave-log sign-off (plan §46–54).

## 4. Implementers I1–I8

### I1 — Workspace unification, playable path (verify + residue)
- **Owns:** `Cargo.toml` (members lines for `mc189-render`, `mc189-sim`, `mc189-game` only),
  `crates/mc189-render/Cargo.toml`, `crates/mc189-sim/Cargo.toml`, `crates/mc189-game/Cargo.toml`.
  Deletion rights: `crates/mc189-render/target`, `crates/mc189-sim/target`, `crates/mc189-game/target` (orphans only).
- **Do:** confirm each manifest has `edition/license/rust-version.workspace = true`, **no**
  `[workspace]` table, **no** `[profile.*]`, version `0.1.0`; confirm root members contain all three
  (add iff missing — Batch B order, §3); confirm no `crates/mc189-{render,sim,game}/Cargo.lock`;
  delete the three orphan `target/` dirs **only after** `cargo metadata` succeeds without them.
  Do not touch any `src/`.
- **Commands:** `cargo metadata --offline --no-deps --format-version 1`;
  `cargo build --offline -j 2 -p mc189-render -p mc189-sim -p mc189-game` (build only; sim *clippy*
  is I5's — a clippy failure here is expected pre-I5, not I1's defect);
  `cargo build --locked --offline -j 2 --workspace` (root `Cargo.lock` must be current; refresh via
  plain `cargo build --offline --workspace` iff lock stale, and report it).
- **Accept:** 3 manifests inheritance-clean; `cargo tree -p mc189-game --offline` resolves in-workspace;
  orphan targets gone; diff limited to owned files (+ root lock if regenerated, reported).

### I2 — Workspace unification, rest + gui splash wiring (verify + residue)
- **Owns:** `Cargo.toml` (members lines for `mc189-gui`, `mc189-anvil`, `mc189-registry`,
  `mc189-testutil`, `mc189-audio` only — after I1 in Batch B), the five matching
  `crates/mc189-{gui,anvil,registry,testutil,audio}/Cargo.toml`,
  `crates/mc189-gui/src/lib.rs` (**splash wiring verify only**), deletion of the five orphan
  `crates/mc189-{gui,anvil,registry,testutil,audio}/target` dirs. (`splash.rs`/`screens.rs`/`font.rs` are I4's.)
- **Do:** same manifest checks as I1 for all five; confirm root members contain all five (add iff
  missing, after I1); **splash wiring:** `pub mod splash;` present in `mc189-gui/src/lib.rs` and
  `mc189-java-math = { path = "../mc189-java-math" }` in gui deps (both verified at spec time —
  fix only if regressed; if `lib.rs` needs an edit, coordinate: it is exclusively I2's for this wave);
  confirm zero crate-local `Cargo.lock` repo-wide; delete five orphan targets after metadata succeeds.
- **Commands:** as I1, plus `cargo test --offline -j 2 -p mc189-gui -p mc189-anvil -p mc189-registry -p mc189-testutil -p mc189-audio`
  (gui tests incl. splash seeded-pick must pass; a gui *clippy* elided-lifetime error is I4's, not I2's).
- **Accept:** 16/16 members = 16/16 dirs (`cargo metadata`); `grep '^\[workspace\]$' crates/*/Cargo.toml` empty;
  splash reachable as `mc189_gui::splash::SplashPicker`; no orphan targets/locks remain.

### I3 — Clippy-zero mc189-render (`mesher.rs`, `atlas.rs` only)
- **Owns:** `crates/mc189-render/src/mesher.rs`, `crates/mc189-render/src/atlas.rs` (incl. their fmt hunks).
- **State at spec time:** already clippy-clean (`-D warnings`, `--all-targets`, standalone *and* workspace).
  Brief = re-run and fix **only residuals**; expected residual = fmt hunks `mesher.rs:2131,2146,2169`.
  Known-fixed (do not regress): hex literals regrouped to 4-hex groups with leading zeros
  (`0x00E0_FFAE`, `0x003F_76E4`, `0x005C_694E`, `0x0049_6137`, `0x0061_9961`, `0x0080_A755` — values
  numerically identical, comments keep `#RRGGBB`); `TooLargePolicy` derive-Default;
  atlas `map_or(false,…)`→`is_some_and` at :615/:662. **Do not convert atlas :359/:655
  `map_or(true,…)` to `is_none_or` (MSRV, §2.2)** — if a future clippy fires there, rewrite as
  `x.is_none() || pred(x)`-equivalent or `!matches!(x, Some(v) if pred)` with proof, never `is_none_or`.
  Mesher complex-type/elided-lifetime lints from the premise are already resolved — if they re-fire,
  fix with a local type alias / explicit lifetime, no public signature change.
- **Commands:** `cargo clippy --offline -j 2 -p mc189-render --all-targets -- -D warnings`;
  `cargo fmt -p mc189-render` (then `cargo fmt --all --check` scoped-diff review);
  `cargo test --offline -j 2 -p mc189-render`.
- **Accept:** render clippy exit 0; fmt clean for both files; render tests green; hex values unchanged (R2 diffs them).

### I4 — Clippy-zero mc189-gui (`screens.rs`, `font.rs`, `splash.rs`)
- **Owns:** `crates/mc189-gui/src/screens.rs`, `font.rs`, `splash.rs`. (Not `lib.rs` — I2. Not `Cargo.toml` — I2.)
- **Do:** (a) `splash.rs:108` `pick_seeded<'a>` elided-lifetime fix: drop explicit `'a`
  (`pub fn pick_seeded(splashes: &[String], seed: i64) -> Option<&str>`), semantics unchanged;
  check `pick` (:95) for the same lint once wired. (b) `screens.rs`: the 3 premise derivable-impls
  (`GameMode`→Survival, `WorldType`→Default, `GuiScaleSetting`→Auto) are already `#[derive(Default)]`
  + `#[default]` — verify defaults unchanged; **keep manual `Default` for `VideoOptions` (:1210) and
  `Options` (:1293)** (non-trivial presets — not derivable, do not touch). (c) `font.rs` fmt only
  (premise fmt debt; any clippy hit = fix in place, no API change).
- **Commands:** `cargo clippy --offline -j 2 -p mc189-gui --all-targets -- -D warnings`;
  `cargo fmt -p mc189-gui`; `cargo test --offline -j 2 -p mc189-gui` (font layout + splash tests incl.
  `seeded_pick_is_java_random_deterministic` [305,122,147] and soft-skip real `splashes.txt` test).
- **Accept:** gui clippy exit 0; fmt clean; all gui tests pass (real-assets test may soft-skip — report which).

### I5 — Clippy/fmt sweep: root-member crates + mc189-sim src (warning-only)
- **Owns src only:** `crates/mc189-sim/src/entities.rs`, `inventory.rs`, `survival.rs`, `redstone.rs`
  (fmt), plus warning-fix rights in `crates/mc189-{core,world,worldgen,protocol47,assets,nbt,java-math}/src/**`
  and `crates/cascade-launcher/src/**` **only if** a lint fires (all measured clean at spec time —
  expected I5 work is sim; the rest is confirm-zero). **Not** manifests (I1/I2/I6), not game/render/gui src.
- **Sim fixes (exact, semantics-identical):**
  - `entities.rs` ×7 `map_or(false, …)` → `is_some_and(…)` (all 7 are false-variant; MSRV-ok).
  - `inventory.rs:522` `(existing.count + 1) / 2` → `existing.count.div_ceil(2)` **iff** count is
    unsigned (else prove equivalence incl. overflow/negatives and comment it); `:523`
    `match split { Some(taken) => …, None => {} }` → `if let Some(taken) = …`.
  - `survival.rs:260,383` `if !(amount > 0.0)` → `if amount.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)`
    (NaN: `!(x>0)`=true and `partial_cmp`=None≠Some(Greater) → early-return preserved — comment this).
  - `redstone.rs:882` fmt only.
- **Commands:** `cargo clippy --offline -j 2 -p mc189-sim --all-targets -- -D warnings` (must reach 0 —
  this unblocks game clippy for I7/T1); then confirm-zero sweep
  `cargo clippy --offline -j 2 -p mc189-core -p mc189-world -p mc189-worldgen -p mc189-protocol47 -p mc189-assets -p mc189-nbt -p mc189-java-math -p cascade-launcher --all-targets -- -D warnings`;
  `cargo fmt -p mc189-sim` (+ `--all --check` diff confined to owned files);
  `cargo test --offline -j 2 -p mc189-sim` (+ `-p mc189-worldgen` if touched).
- **Accept:** sim clippy 0; sweep clippy 0; tests green; no f64-order/API change (R3 checks survival NaN path + inventory ceil-half: count=1→1, 2→1, 3→2).

### I6 — Golden harness completion (testutil-format capture + seeds registry)
- **Owns:** **new** `crates/mc189-worldgen/examples/golden_capture.rs`,
  `crates/mc189-worldgen/Cargo.toml` (`[dev-dependencies] mc189-testutil = { path = "../mc189-testutil" }` **only**),
  **new** `tests/golden/seeds.txt`, **new** `tests/golden/<slug>_dim0.golden.txt` baselines.
  **Must not edit** `examples/golden_hash.rs` (concurrent owner's FNV candidate harness — read-only reference),
  `mc189-testutil/src/**`, or any worldgen `src/**`.
- **Frozen hash definition** (SHA-256 via `mc189-testutil`, domain-fenced; all integers LE):
  per chunk from `TerrainGenerator::generate_chunk` — `terrain_hash`/`chunk_hash`:
  domain `"mc189/chunk/terrain"`|`"mc189/chunk/chunk"` over scan `y=0..256,z=0..16,x=0..16`
  of `(id:u8, meta:u8)` pairs (absent section = air `(0,0)`); `biome_hash`: domain `"mc189/chunk/biome"`
  over 256 raw biome bytes storage order `z*16+x`; `heightmap_hash`: domain `"mc189/chunk/heightmap"`
  over 256×`u16` LE storage order; per-section `section_hash`: domain `"mc189/chunk/section"` over that
  section's 4096 `(id,meta)` pairs in `y,z,x` order (absent section → **no section line**, bit clear);
  `presence_mask` from allocated sections; `features_hash`/`structures_hash`:
  domain-fenced SHA-256 of empty input (documented: terrain gen emits neither today — never copy terrain hash);
  `storage_hash`: domain `"mc189/chunk/storage"` over the same terrain byte stream
  (fenced from semantic hashes by domain; Anvil storage hashing is a later wave).
- **Do:** CLI `--seeds-file tests/golden/seeds.txt --out-dir tests/golden --radius 0` (+`--seed` override),
  deterministic chunk order (seed file order, then z,x asc), writes canonical `ChunkGolden` v1 via
  testutil writer with `generator default-candidate-wave01` (**candidate, not vanilla** — KD-2b).
  Create `seeds.txt` with exactly the 11 entries from `seeds.rs` test registry (3 user: new-world
  −4731273322343239275, fps-test-cr 3364116392406593341, fps-test-world −3369461037977538742;
  synthetic/edge: zero, neg-one, one, i64-min, i64-max, pow53-plus-1, pow48-minus-1, neg-pow48;
  exact `kind=` tokens as in `seeds.rs`). Capture baselines for the **3 user seeds only**, chunks
  `(0,0),(1,0),(-1,0),(0,1),(0,-1)` (radius-1 cross at origin, dim 0, `large_biomes=false`).
  Self-verify: re-parse with `ChunkGolden::from_file`, regenerate → byte-identical files (run twice, `diff -r` empty).
- **Commands:** `cargo run --offline -j 2 -p mc189-worldgen --example golden_capture -- --seeds-file tests/golden/seeds.txt --out-dir tests/golden --radius 1` (restrict capture to user seeds via `--user-only` flag you add);
  `cargo test --offline -j 2 -p mc189-worldgen --example golden_capture`; `cargo clippy --offline -j 2 -p mc189-worldgen --all-targets -- -D warnings`.
- **Accept:** seeds.txt parses via `SeedRegistry::from_file` (11 entries); 3 baseline files parse via testutil;
  capture is deterministic (twice → identical); files labelled candidate; golden_hash FNV output unchanged.

### I7 — Integrator fixes: verify + fmt residue (play.rs, glow_renderer.rs, game main.rs)
- **Owns:** `crates/mc189-game/src/play.rs`, `crates/mc189-game/src/main.rs`,
  `crates/mc189-render/src/glow_renderer.rs`. (Verifications below already landed at spec time —
  I7 confirms intact, fixes only regressions + fmt. Game clippy verification **after I5**.)
- **Verify precisely:**
  1. `play.rs` `wayland_backend()`: true iff non-empty `WAYLAND_DISPLAY` **or** non-empty
     `WAYLAND_SOCKET` (empty string = false for both; cached in `PlayApp::new`, used by `grab_cursor`).
  2. `glow_renderer.rs` `apply_layer_state` (:637): atlas MIN_FILTER applied on **TEXTURE0**
     (`active_texture(TEXTURE0)` before `tex_parameter_i32`, restore `TEXTURE0+1` after) in **both**
     callers' context (`draw_gpu_layer` :542, `draw_mesh` :864 both bind atlas@0/lightmap@1 first);
     lightmap keeps upload-time LINEAR; `CutoutMipped`→LINEAR_MIPMAP_LINEAR, others→NEAREST.
  3. `main.rs:8-11`: `mod panorama; mod panorama_gl; mod play; mod voxel;` all declared.
  4. Fmt hunks: `play.rs:6`, `main.rs:226,418,427,434,438` (apply `cargo fmt -p mc189-game` scoped).
- **Commands:** `cargo fmt -p mc189-game -p mc189-render` (diff confined to owned files);
  `cargo test --offline -j 2 -p mc189-game` (incl. panorama/panorama_gl tests);
  `cargo clippy --offline -j 2 -p mc189-game --all-targets -- -D warnings` (**only valid after I5**;
  if game-owned lints fire, fix in owned files only and report any needing other files).
- **Accept:** 4 verifications confirmed in tree; game tests green; game clippy 0 post-I5; fmt clean.

### I8 — Gate script audit/harden + release-FPS runbook
- **Owns:** `scripts/gate.sh`, **new** `docs/waves/wave-01-fps-runbook.md`. (Not `build-launcher.sh`.)
- **Audit the existing 500-line gate against this checklist; fix defects only:**
  jobs clamp ≤2 + TMPDIR default/create; every cargo call `--offline` (+`CARGO_NET_OFFLINE=true`);
  sequential stages, no `set -e` swallowing (collected summary, exit 0/1/2 contract);
  membership re-parse per stage group; post-unification (16/16) fallback stages must report
  `SKIP (no non-member crates)` — never FAIL, never silently skip a member;
  `public-tree --history` SKIP-not-FAIL only when script/python/git absent;
  smokes refuse stale binaries after failed workspace build; `smoke-game` uses `--help/--version`
  only (no display needed); `--release` builds `mc189-game` release + `--help`;
  `bash -n scripts/gate.sh` clean; unknown flag exits 2.
- **Runbook** (`wave-01-fps-runbook.md`, instructions only — **no measurement by I8**; P1/P2 execute):
  build commands (debug + release `cascade`), `CASCADE_FPS_LOG=1` probe semantics (120-frame
  `cascade-fps:` lines: avg_ms/fps/loaded/prepared/vertices; warm-up discard first line;
  fixed default seed 3364116392406593341, spawn at (0,0) radius 3, 60 s stationary + 60 s moving
  script; record date/hostname/`uname`/GPU driver, window size, binary path+sha256 via `sha256sum`,
  ≥5 report lines per condition, median; debug-vs-release table template; abort if another cargo
  or desktop load is running; never commit logs containing world data — numbers only).
- **Commands:** `bash -n scripts/gate.sh && scripts/gate.sh --help`;
  one `scripts/gate.sh --quick` run **only when integrator declares cargo-free + Batch A/B landed**
  (else audit-read only — V1 owns the authoritative full run).
- **Accept:** audit findings list (fixed vs accepted-as-is); `bash -n` clean; runbook merged-ready;
  `--quick` result reported if run (expected FAILs pre-I5/I4 are inputs, not I8 defects — itemize).

## 5. Reviewers R1–R4 (each reviews 2 implementers; read-only + scoped cargo in queue)

- **R1 → I1+I2 (unification):** 16 members == 16 dirs; zero `[workspace]`/local locks/profiles;
  inheritance everywhere; root lock current (`cargo metadata`, `--locked` build spot-check);
  diffs confined to owned files (any `src/` edit by I1/I2 = FAIL unless I2 `lib.rs` splash line);
  Batch-B serialization respected; orphan-target deletions were orphans only (root build still works).
- **R2 → I3+I4 (render/gui):** scoped clippy exit 0 re-run independently; hex values numerically
  identical (list in I3); derivable defaults equal previous manual defaults (GameMode/WorldType/GuiScale
  + `TooLargePolicy::Error`); `is_some_and` conversions equivalence; splash lifetime removal changes
  no signature semantics; `VideoOptions`/`Options` manual Defaults untouched; render+gui tests green.
- **R3 → I5+I6 (sim sweep + golden):** sim proofs — `is_some_and`×7, div_ceil edges (count 0..65),
  neg-cmp NaN equivalence (survival early-return on NaN/0/negative amount preserved), single-match→if-let;
  **MSRV audit: no `is_none_or`, no post-1.74 APIs anywhere in Wave-1 diffs**; golden_capture hash
  definition matches §I6 byte-for-byte (recompute one chunk by hand/script); determinism (run twice);
  seeds.txt == seeds.rs registry; baselines parse + labelled candidate; `golden_hash.rs` untouched
  (FNV hashes pre/post identical for seed 42 radius 1 + 3 user seeds radius 0).
- **R4 → I7+I8 (integrator fixes + gate):** the 4 I7 verifications line-by-line (incl. TEXTURE1
  restore in both caller paths — a missing restore is FAIL); gate.sh audit re-run: clamp/offline/
  exit-codes/stale-binary refusal/SKIP semantics; `--quick` in a cargo-free window; runbook
  executable as written (P1/P2 confirm); no network/sudo/asset paths in either file.

## 6. Testers T1–T2 (independent; try to break it; sequential cargo)

- **T1 — Full-build matrix:** `cargo build --offline -j 2 --workspace`;
  `cargo test --offline -j 2 --workspace` (per-crate counts, all 16);
  `cargo clippy --offline -j 2 --workspace --all-targets -- -D warnings`;
  `cargo fmt --all --check`; `scripts/gate.sh --quick`. Report exact pass/fail per crate;
  any failure = defect ticket to owning implementer via R-pair (T1 fixes nothing).
- **T2 — Smoke + goldens + adversarial:** `CASCADE_LAUNCHER_SMOKE=1` launcher smoke (per gate);
  `cascade --help` / `--version` exit 0 + text; `cargo test -p mc189-game panorama` +
  `-p mc189-gui splash` seeded vectors; golden_hash `--self-check` PASS +
  `--empty-hash` == `0xc00e37e738ae6104`; golden_capture twice → `diff -r` empty, baselines re-parse;
  classify gate unknown-flag (exit 2), `check_public_tree.py --history` OK;
  adversarial: empty-string `WAYLAND_DISPLAY/WAYLAND_SOCKET` still = X11 path (code-read + existing
  tests; no display manipulation), corrupted golden file rejected by parser (temp copy only).

## 7. Perf auditors P1–P2 (measure only; change nothing; >5% regression must be explained)

- **P1 — Release FPS baseline (executes I8 runbook):** debug vs release `cascade`,
  `CASCADE_FPS_LOG=1`, default seed, radius 3; ≥5 probe lines/condition after warm-up;
  report median avg_ms + fps + loaded/prepared/vertices for stationary & moving;
  note expected Wave-1 deltas ≈0 except glow texture-unit fix (CutoutMipped filter correction).
- **P2 — Independent repeat + worldgen timing:** second full P1 repeat (cold/warm variance);
  `golden_hash` stderr timings (seed 42, radius 1; then 3 user seeds radius 0) debug vs release,
  per-chunk generate+hash ms; confirm candidate hashes identical across profiles (bit-identical rule).

## 8. Docs D1–D2, Safety S1, Verifier V1

- **D1 → `docs/waves/wave-01-log.md` (new):** per-agent table (brief, owned files, commands run,
  result, deviations) incl. §1 concurrent-landing honesty (“landed pre-Wave-1 by batch-1/H3 agents —
  verified, not re-done”); gate/perf/headline numbers; link spec + runbook. No other doc edits.
- **D2 → `TODO.md`, `KNOWN_DIFFERENCES.md`:** workspace 16/16 unified; sim/gui clippy debt burned;
  candidate goldens exist but are **not** vanilla (tie KD-2b, never upgrade claims); `apply_layer_state`
  intentional change entry (Fixed, with test/resolution pointers); MSRV-1.74 `is_none_or` constraint
  note if recorded; strike/annotate only Wave-1-completed TODO items with evidence pointers.
  (PROGRESS.md wave-log row is integrator-owned per plan §218 — D2 drafts text in the log for integrator to apply.)
- **S1 — Safety/compat auditor:** `python3 tools/check_public_tree.py --history` must pass;
  scan Wave-1 diff/new files for tracked `.jar/.mca/.mcr/.class/level.dat/local-assets/` paths,
  raw chunk/world dumps in goldens (hashes+numbers only), secrets, network calls in `gate.sh`;
  confirm ChunkGolden/FNV formats unchanged, no signature breaks, repo still uncommitted-by-agents.
- **V1 — Final verifier:** on the settled tree run full `scripts/gate.sh` (default mode,
  jobs 2, TMPDIR as §2) end-to-end; attach stage table verbatim; PASS requires exit 0 with
  fallbacks SKIP-no-non-members; file any defect to its owner (fixes nothing directly);
  report go/no-go for Wave 2 to integrator. Integrator then independently rebuilds (plan gate #5).

## 9. Wave-1 exit gate (all required)

1. `scripts/gate.sh` exit 0 (all stages PASS/SKIP; fallback SKIP explained).
2. `cargo test --workspace` green (16 crates); clippy `-D warnings` clean workspace-wide;
   `cargo fmt --all --check` clean.
3. 16/16 members, 0 TEMP tables, 0 crate-local locks, 0 orphan crate-local targets.
4. `tests/golden/seeds.txt` + 3 candidate baselines parse and reproduce byte-identically;
   golden_hash candidate hashes unchanged vs Wave-1 start.
5. P1/P2 release-FPS + worldgen baselines recorded (numbers only, in wave log).
6. Public-tree `--history` OK; D1 log + D2 TODO/KD updates merged-ready; R1–R4 + T1–T2 PASS
   (or fixed + re-reviewed/re-tested). No agent self-certifies integration.
