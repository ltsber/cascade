# Wave 7 — PERF certification attempts + Safety audit (tail)

- **Role:** PERF1/PERF2 attempt-or-labelled + Safety, Wave-7 tail.
  **Only this file written in-tree.** No code edits, no commit, no
  cargo invoked by this auditor. Scratch in `/tmp/opencode/w7perf/`
  (`poll.sh`/`poll.log` discarded-buggy, `poll2.sh`/`poll2.log`,
  `xdpyinfo-start2.txt`/`xdpyinfo-end2.txt`, `safety-final.txt`).
- **Read:** `wave-07-spec.md` §12 PERF1/PERF2/Safety + §14 gate,
  `wave-06-verifier.md` §4.1 cert package, `wave-07-t2.md` §5,
  `wave-06-perf1.md` (procedure precedent), runbook §8.2 G4
  (`wave-02-fps-runbook.md:542-595`), `tools/bare_wake_check.py`,
  `tools/stream_classify.py`, `tools/check_public_tree.py`.
- **Host:** repo HEAD `40120c881ae1b14a6b08bc988277bb66aac42282`
  (`docs: wave 5/6 rows + agent count 131`) + uncommitted Wave-7
  tree (drifting during this session — other agents editing/building;
  §4 caveat). Display real `:0` (`xdpyinfo -display :0` rc=0 at
  15:29:35 and 15:38:44). Foreign Cascade processes/windows were
  **never touched, activated, raised, clicked or signalled** —
  read-only `pgrep -x cascade`, `ps`, `wmctrl -l -p` listings only,
  own poll script only ever listed them.

## Verdict summary

| Item | Verdict |
|---|---|
| PERF1 bound cert (RD=3, 90 s walk, classifier) | **BLOCKED-BY-COMPETITOR** (labelled; gate label INCONCLUSIVE-contended) — no competitor-free + load1<2 window in 32 polls / 532 s (§1) |
| PERF1 binary | **STALE-BINARY-LIMIT** — binary rebuilt by another agent 15:31:35, stale vs 3 crates files by 15:39:31; no rebuild by this auditor (§2) |
| PERF2 bare strict | **PASS-CARRIED (T2 14:29) + STALE-BINARY-LIMIT** — T2 artifacts internally valid; not re-attempted (competitor present); current binary ≠ T2 binary (§3) |
| Safety: public-tree history | **PASS** — `tools/check_public_tree.py --history` exit 0 (§4) |
| Safety: no Mojang assets in diff/staged | **PASS** — 0 forbidden asset paths; nothing staged; `local-assets/` gitignored (§4) |
| Safety: purged-token leakage | **LIMIT** — strict word-boundary scan non-zero: 7 benign generic-sense hits, 0 external-project references; rename advised before commit (§4) |
| Safety: trait / Cargo / MSRV | **PASS** — Renderer trait signatures unchanged; no Cargo changes; no direct jni/jvm deps; edition 2021 / rust 1.74 (§4) |

## 1. PERF1 — poll: window never opened ⇒ BLOCKED-BY-COMPETITOR

First poll script (`poll.sh`, 15:29:00–15:29:05) had a bug
(trailing-comma `ps -p` argument list returned empty, falsely
declaring a window at 15:29:05 while its own wmctrl line showed two
live Cascade windows and load1 was 14.93). **Discarded in full**;
recorded here so the false candidate is not mistaken for evidence.
The corrected poll (`poll2.sh`) is the poll of record:

- **32 polls, 2026-12-15T15:29:36+05:30 – 15:38:28+05:30 (532 s)**,
  every ~15 s: `load1` from `/proc/loadavg`, `pgrep -x cascade`,
  `ps -o pid,stat,etime,comm` (live = stat not containing `Z`),
  `wmctrl -l -p` Cascade lines. Full log: `/tmp/opencode/w7perf/poll2.log`.
- **load1 range 12.85–19.30 — never <2** (minimum at poll 12,
  15:32:33, load1=12.85). The joint competitor-free + load1<2
  condition therefore never occurred on load alone either.
- **A live (non-zombie) cascade process was present at every poll**
  (`live=NONE` count = 0/32). Pids churned as other agents launched/
  exited their own runs: 927381+929120 → 931000 → 932663+932920 →
  934251 → 935412 → 936958 → 939555+939590 → 942143+942401 → 944211.
  One defunct zombie (935309 `Zs <defunct>`, polls 13–14) was
  correctly excluded from the live set by stat, but live rivals were
  present alongside it, so it never produced a window. wmctrl
  confirmed live `Cascade (1.8.9 playable slice)` windows on many
  polls (e.g. poll 2: `0x05a00003`/927381 + `0x05600003`/929120;
  poll 30: `0x05600003`/942401 + `0x05800003`/942143); on polls where
  wmctrl listed none, a live `D`/`R`-state cascade pid was still
  present (startup, pre-window), which is itself a competitor under
  the §5 rule (no competitor cascade process).
- At close (15:39:31): loadavg `21.57 17.63 13.71`; live pids
  944211 + 944705, wmctrl `0x05a00003 0 944705 … Cascade` — still
  contended, untouched.

**Outcome per brief miss branch: BLOCKED-BY-COMPETITOR labelled**
(same gate label as W6: INCONCLUSIVE-contended / NOT-CERTIFIED).
No certifying RD=3 walk was run, and **no classifier verdict exists
for Wave 7** — none is quoted or implied. No diagnostic walk was run
either: the brief's miss branch prescribes the BLOCKED label, the
binary was stale/drifting (§2), and load1 never fell below 12.85, so
a diagnostic could only have produced another INCONCLUSIVE with
oracle accounting disturbed by the concurrent block-code tree drift.
The §4.1 package (RD=3 pin — template `/tmp/opencode/perf1w6/settings-rd3.json`
still present, sha256 `083fe5a9…`, identical to W6; live
`~/.config/cascade/settings.json` untouched this session, rd=12/
gamemode=1, sha256 `5ceb3d1e…`; hypothesised sequence: pin →
`fps_harness` walk 90 s jobs=1 → `stream_classify` PASS under
certifying conditions = CERTIFIED, + RD3 idle + RD6 spot-check)
remains **owed unchanged** to the next competitor-free window.
Absent-attempt would fail spec §14.4; this labelled attempt
satisfies it, exactly as in W6.

## 2. Binary freshness — STALE-BINARY-LIMIT (no rebuild by me)

| Time (+05:30) | `target/release/cascade` |
|---|---|
| 14:05:23 (T2) | sha256 `7a0b86cffe81e3117444996e7fb5bad40f61549f3f79ee80dd5261e07796d9f2`, 0 crates files newer (T2 §header) |
| 15:28:25 (this auditor, start) | identical sha `7a0b86cf…`, 11 crates `.rs` newer (block-code tree: `blocks.rs`, `block_models.rs`, `mesher.rs`, `play.rs`, `particles.rs`, sim `fluids.rs`/`breaking.rs`, …) |
| 15:31:35 | **rebuilt by another agent** (observed concurrent `cargo build --release -p mc189-game -j 2` since 15:28): new sha256 `6e6c21a789565e72deb49fb0c95df3e2992cebc7635e526afcb6c2d6fb61ad73`, mtime 15:31:35 |
| 15:39:31 | stale again vs 3 files edited after that build: `crates/mc189-game/src/play.rs`, `crates/mc189-render/src/glow_renderer.rs`, `crates/mc189-worldgen/src/noise.rs` |

This auditor ran **no cargo build** (window never opened, so a
rebuild could not unlock certification; four foreign cargo jobs were
queued/running at 15:35 under load ~17). Per brief, the stale state
is labelled **STALE-BINARY-LIMIT** rather than rebuilt blindly.

## 3. PERF2 — bare strict: T2 PASS carried, stale for current binary

- **Not re-attempted:** competitor present at all 32 polls (§1), and
  the brief permits a strict re-attempt only in a competitor-free
  window. (A strict run now would abort pre-launch BLOCKED; it
  would add no evidence beyond the poll log.)
- **T2 artifacts verified still valid** (`/tmp/opencode/w7t2/bare-cert/`,
  re-read this session): summary JSON + transcript + stamped stderr
  present; `verdict=PASS`, `exit_code=0`, `window_state=CLEAN`,
  `competitor_present=False`, `certifying_clean_desktop=True`,
  label `w7t2`, started `2026-12-15T14:29:20.689+05:30`, finished
  14:30:01.950; 5 `cascade-fps` windows (fps 13.0/23.6/23.5/10.7/46.0,
  loaded 60→120→169), threshold 5/40 s, binary mtime
  2026-12-15T14:05:23+05:30, `binary_older_than_play_rs=False`,
  atlas line real (`local-assets/vanilla-1.8.9`), before/after
  cascade pids/windows empty. Load during was 4.26–6.87 (bare spec
  gates on window/competitor state, not load — T2 §5, concurred).
- **Caveat (binary identity):** current binary sha `6e6c21a7…`
  (15:31:35, rebuilt by another agent during this audit) ≠ T2's
  `7a0b86cf…`. The tree has also gained block code since 14:29
  (§2, §4 drift note). T2's PASS therefore certifies the **14:05
  binary / 14:29 tree**, and is **stale-binary evidence for the
  current tree** — say-so recorded per brief. It was not rebuilt by
  this auditor. A fresh bare-strict PASS on the settled final tree
  remains owed with the §4.1 package.

## 4. Safety audit (read-only; snapshot 2026-12-15T15:37:53+05:30)

Full timed output: `/tmp/opencode/w7perf/safety-final.txt`.
Tree at snapshot: HEAD `40120c8…`, 22 tracked files modified
(8,873 insertions / 469 deletions), 15 untracked (incl. 2
`tools/__pycache__/*.pyc`), 37 would-stage paths, **staged = empty**.

- **Public-tree history — PASS.** The brief's
  `scripts/check_public_tree.py` does not exist; the in-tree tool is
  `tools/check_public_tree.py` (the path `gate.sh` uses).
  `python3 tools/check_public_tree.py --history` → exit 0,
  `OK: no game artifacts in tree or history` (run twice this
  session, incl. inside the 15:37 snapshot).
- **No Mojang assets in diff — PASS.** `git diff --stat` /
  `--name-status`, `git status --porcelain -uall`, staged diff, and
  the would-stage set contain **0** paths ending
  `.png`/`.jar`/`.ogg`/`.json`/`.mca`/`.mcr`/`.class`, 0 under
  `local-assets/` / `assets/minecraft/` / `.local/`, 0 `level.dat*`.
  `git check-ignore -v local-assets` → `.gitignore:13:/local-assets/`
  (gitignored, present on disk, **none staged**). Note for the
  integrator: the 2 untracked `__pycache__/*.pyc` files ride the
  would-stage set — not game assets, but exclude them at commit.
- **Purged-token leakage — LIMIT (benign homonym; rename advised).**
  Word-boundary case-insensitive scan for the purged external-project
  token (the h-token of W3/W5/W6 verifier precedent; literal not
  reproduced here): **added-lines hits = 6**, **would-stage-full
  hits = 7** (`tools/compare_animals.py` 6, `docs/waves/wave-07-r3.md` 1).
  Every hit was inspected: all seven are the ordinary English
  sky/ground-divider sense in the new two-tone self-test
  (`_two_tone_rgb(w, h, sky, ground, <token>, rect, colour)` and its
  docstrings/comments) and one prose mention in R3 — **zero
  external-project references**. Strictly, however, the token is
  non-zero in new content, which W3–W6 scans always held at 0; if
  committed as-is the token re-enters public history (the very thing
  the purge removed). Labelled **LIMIT**, not PASS: recommend the
  integrator rename that parameter/prose (e.g. `skyline`) before
  committing, after which the scan returns to a clean 0. Adjacent
  battery: `\bTEMP\b` added-lines = **0** (`\bTEMPORARY\b` = 0);
  full-content TEMP hits = 3, all pre-existing at HEAD, unchanged
  (`KNOWN_DIFFERENCES.md` 1 + `TODO.md` 2, historical prose).
- **Trait audit — PASS.** `Renderer` trait (`crates/mc189-render/src/lib.rs:591`)
  signatures unchanged in the tree diff (no `trait`/`fn` signature
  lines added/removed; W7 renderer changes are inherent-method/docs/
  `FAR` const only, per spec §3 additive rule).
- **Cargo audit — PASS.** `git diff` over all `Cargo.toml`
  (17 files incl. workspace root) and `Cargo.lock` = **empty** — no
  Manifest changes in the Wave-7 tree. Grep of every Cargo.toml for
  jni/jvm: **no direct dependencies** (only `mc189-java-math` path
  crates and Java-semantics doc comments — pure-Rust primitives).
  `Cargo.lock` does contain `jni` packages, but they are
  **pre-existing transitive** entries via eframe's
  `android-activity`/`webbrowser` (present identically at HEAD;
  lock diff vs HEAD = 0 lines) — nothing added this wave.
- **MSRV/edition — PASS.** Workspace `Cargo.toml:23` edition `2021`,
  `:25` `rust-version = "1.74"`; member crates inherit via
  `edition.workspace = true` / `rust-version.workspace = true`
  (verified in `mc189-game/Cargo.toml:4-6` and grep across crates).
  No new dependencies, no threads added by this audit.

**Drift caveat:** the tree moved during this audit (e.g.
`mc189-worldgen/src/noise.rs` appeared as a 22nd modified tracked
file between the 15:32 and 15:37 scans; `glow_renderer.rs` diff
grew 201→210 lines). All §4 numbers are the 15:37:53 snapshot;
the integrator must re-run the public-tree + would-stage scans at
commit time on the settled tree.

## 5. Bottom line

1. **PERF1: BLOCKED-BY-COMPETITOR — NOT-CERTIFIED** (INCONCLUSIVE-
   contended). 32 polls 15:29:36–15:38:28 IST, live cascade at
   every poll (churning foreign pids, never touched), load1
   12.85–19.30 (never <2), zombie 935309 correctly excluded but
   never alone. No certifying walk, no classifier verdict, no PASS
   claimed. Binary **STALE-BINARY-LIMIT** (other-agent rebuild
   15:31:35 `6e6c21a7…`, stale vs 3 files by 15:39:31; no rebuild
   by this auditor). Owed §4.1 package unchanged.
2. **PERF2: PASS-CARRIED from T2 (14:29, exit 0, CLEAN, certifying)
   with STALE-BINARY-LIMIT for the current tree** — artifacts
   re-verified valid; current binary ≠ T2 binary `7a0b86cf…`
   (rebuilt by another agent, not this auditor); not re-attempted
   (competitor present throughout).
3. **Safety: PASS** on public-tree history, no-assets diff,
   trait/Cargo/MSRV; **LIMIT** on the purged-token strict scan
   (7 benign generic-sense hits, 0 leakage — rename before commit
   advised); exclude `__pycache__/*.pyc` at commit; re-scan on the
   settled tree (drift observed).

Evidence: `/tmp/opencode/w7perf/poll2.log` (32 polls),
`poll.log` (discarded buggy first poll, §1),
`xdpyinfo-start2.txt`/`xdpyinfo-end2.txt`, `safety-final.txt`;
T2 artifacts `/tmp/opencode/w7t2/bare-cert/*`; RD3 pin template
`/tmp/opencode/perf1w6/settings-rd3.json` (`083fe5a9…`).
No code edited, nothing committed by this auditor; the only
in-tree write is this report.
