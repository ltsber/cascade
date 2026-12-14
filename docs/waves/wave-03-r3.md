# Wave 3 R3 — Independent review of I4 (goldens) + I6 (bare wake)

Reviewer: **R3** (spec `docs/waves/wave-03-spec.md` §R3: “R3→I4+I6”).
HEAD at audit: `a045cfc feat(wave2): …` (unchanged).
Mode: read-only on code; this report is R3’s only in-tree write; no commit.
Methods: filesystem/`git status`, Python re-parse of every golden file, one
short offline capture-tool run (`TMPDIR=/home/ltsber/.cache/mc189-tmp
CARGO_BUILD_JOBS=2 cargo run --offline -j 2 -p mc189-worldgen --example
golden_capture`, exit 0; recapture to `/tmp/opencode/r3golden-all`, second
capture via the just-built binary to `/tmp/opencode/r3golden-all2` — no second
cargo build), full read of `tools/bare_wake_check.py`, audit of
`/tmp/opencode/w3bare/*live1*` + abort transcript, `--help`/`py_compile`/winid
unit probes. R3 launched **no** live Cascade process.

## Overall verdicts

| Item | Overall | One-line basis |
|---|---|---|
| **I4 — 8 new golden baselines** | **PASS** | Exactly the 8 spec slugs/seeds; all 11 files re-parse as ChunkGolden v1; independent recapture is byte-identical for all 11 (incl. the 3 pre-committed) |
| **I6 — `tools/bare_wake_check.py`** | **PASS (labelled, non-certifying)** | Code implements bare launch, competitor abort/labelling, winid normalisation and own-pgid cleanup as spec’d; `live1` is a correctly-labelled competitor-present PASS with `certifying_clean_desktop=false`, and the default abort path is evidenced at exit 2. **This is not a certifying clean-desktop PASS for spec §9 gate #7 — see §B2 caveat.** |

---

## A) I4 — Remaining 8 golden baselines

Spec contract (§I4): prove the 3 committed user files reproduce byte-identical
from an all-11 capture, then add exactly 8 new files
(`zero,neg-one,one,i64-min,i64-max,pow53-plus-1,pow48-minus-1,neg-pow48`),
`GENERATOR_LABEL` frozen at `default-candidate-wave02`, FNV files untouched.

### A1. Exactly 8 new files; slugs/seeds match `seeds.txt` — **PASS**

`crates/mc189-worldgen/tests/golden/` contains **11 `*_dim0.golden.txt`
files + `seeds.txt` = 12 directory entries** (the “11 total” in the review
prompt is the golden-file count; `seeds.txt` is the registry, not a golden).
`git status` scoped to the directory shows exactly the 8 spec files as new
untracked (`??`), and nothing else:

```
?? i64-max_dim0.golden.txt    ?? i64-min_dim0.golden.txt
?? neg-one_dim0.golden.txt    ?? neg-pow48_dim0.golden.txt
?? one_dim0.golden.txt        ?? pow48-minus-1_dim0.golden.txt
?? pow53-plus-1_dim0.golden.txt  ?? zero_dim0.golden.txt
```

Registry (`seeds.txt`, 11 entries) vs file headers — all match:

| slug | seed in file header | kind | sha256 (R3 recompute) |
|---|---|---|---|
| new-world *(pre-committed)* | -4731273322343239275 | user | `12808d27bedfe6f15d6a8559a985ef11ffd81052e9d3abd2d75446fba5a855c2` |
| fps-test-cr *(pre-committed)* | 3364116392406593341 | user | `c4477766b82161115d8769d7f47a799272ee9e245f733d6722f2bd016cd662e6` |
| fps-test-world *(pre-committed)* | -3369461037977538742 | user | `71fe9c3360e2a9132e1ecc3d957546bc21ab1896614ddf174a30a704793edda2` |
| zero | 0 | synthetic | `1fe9203a664cd12fff95acd28a80cec3777d6fa6993d066ec869540653c932da` |
| neg-one | -1 | synthetic | `4ac208493d66dfcc27b3fff2723897d6625b545c5cf97098418f545ea3c79f0d` |
| one | 1 | synthetic | `46807d8585396c3ddd06df660e3cf5349350456af3c9cbb9c5075b47d971bc83` |
| i64-min | -9223372036854775808 | synthetic | `da3ce0c274312e54989c9d7b698468c4c14c0dcf2c0d9b9db60fae020a8434ee` |
| i64-max | 9223372036854775807 | synthetic | `a6c480364c00c6027ed61e76c9d0fff326dfb458d9f57a76dae6521089b8cbc7` |
| pow53-plus-1 | 9007199254740993 | synthetic | `d05f195449fc3e3922c83d605b00fbb4ea63b8dd24edf149b7567ea139ecb72b` |
| pow48-minus-1 | 281474976710655 | edge | `9bde4763ea29c96327ca02dfee765710abed9402f21f18a3f033ffac87ceeecd` |
| neg-pow48 | -281474976710656 | edge | `a7e468c038403bcecba68d070384e78d593aefd0b7bc522515016e2b8c18f118` |

Slugs are exactly the §I4 list, in seed-value terms including the edge cases
(`2^53`, `2^48`, `i64` extremes). No extra/missing slug.

### A2. 3 committed user files byte-identical — **PASS**

Recomputed `sha256sum` of the committed files matches the hashes supplied
to R3 in full, not just prefix:

- `new-world_dim0.golden.txt` = `12808d27…` ✓ (full hash in A1 table)
- `fps-test-cr_dim0.golden.txt` = `c4477766…` ✓
- `fps-test-world_dim0.golden.txt` = `71fe9c33…` ✓

Stronger than the prefix check: R3’s independent all-11 recapture (§A3)
diffs **empty** against all three committed files, and
`git diff HEAD -- crates/mc189-worldgen/tests/golden/` is empty
(tracked set = the 3 user goldens + `seeds.txt` only).

### A3. New files parse as ChunkGolden v1 + spot-recompute — **PASS**

Independent Python parse of **all 11** files (not only the 8 new ones):

- Header lines exactly: `# mc189 chunk golden v1`, `seed <value>`
  (matches `seeds.txt` per slug), `dim 0`,
  `generator default-candidate-wave02` (frozen label, `golden_capture.rs:155`).
- Exactly **5 `chunk` lines per file**, in deterministic z,x order
  `(x,z) = (0,-1), (-1,0), (0,0), (1,0), (0,1)`
  (z ascending, then x ascending).
- Every hash field is 64-char lowercase hex: `terrain_hash`, `chunk_hash`,
  `storage_hash`, `biome_hash`, `heightmap_hash`, `features_hash`,
  `structures_hash`, and every `section_hash`.
- Cross-checks beyond the prompt minimum: per chunk, the listed `section`
  lines are exactly the bits set in `presence_mask`; every
  `features_hash`/`structures_hash` equals the frozen empty-stream pins
  (`bfc4d6a8…` / `ff402bac…`, `golden_capture.rs:82-83`).
- Zero parse errors in all 11 files (line counts 29–37, sections per mask).

Spot-recompute (exceeded the one-file minimum): one offline cargo run of the
canonical tool captured all 11 seeds to `/tmp/opencode/r3golden-all`
(exit 0, 11× “wrote … chunks=5”; the tool itself re-parses each file with
`ChunkGolden::from_file` after writing, `golden_capture.rs:96-97,578`).
`diff` of every committed file against its recapture: **11/11 identical**.
Designated spot-check file `pow53-plus-1_dim0.golden.txt`:
`d05f1954…` in both trees. A second capture via the just-built binary to
`/tmp/opencode/r3golden-all2` is also `diff -r`-identical
(capture-twice holds).

### A4. No other files changed by I4 — **PASS**

`git status --porcelain -- crates/mc189-worldgen/tests/golden/` shows only
the 8 `??` additions; `git diff HEAD` in that path is empty — the 3 tracked
baselines, `seeds.txt`, and the frozen FNV pin files are untouched. Other
dirty paths in the tree (`play.rs`, `docs/PROGRESS.md`, runbook, other Wave-3
tools) belong to sibling agents and are outside I4’s owned scope; within
its scope I4 is confined to the 8 new files. No code edits by I4.

**A) I4 overall: PASS.**

---

## B) I6 — `tools/bare_wake_check.py`

Spec contract (§I6): snapshot `wmctrl -l` + `pgrep -x cascade` before/after;
abort-labelled `BLOCKED-WINDOW-STATE` if a Cascade window/process pre-exists;
else bare launch (`DISPLAY=:0 CASCADE_FPS_LOG=1`, release binary, 40 s,
zero xdotool input), count `cascade-fps` windows, load before/during/after;
PASS ⇔ ≥5 windows. Accept: `--help` exits 0; one labelled transcript in
`/tmp/opencode/w3bare/`.

### B1. Code audit — **PASS** (two non-blocking nits noted)

Read in full (804 lines). Item by item:

- **Bare launch / no xdotool — PASS.** `grep xdotool` over the entire file:
  zero matches. The only subprocess invocations in the file are the read-only
  snapshot commands (`wmctrl -l`, `wmctrl -l -p`, `xwininfo -root -tree`,
  `pgrep -x/-a cascade`, lines 189-193) and the single game `Popen`
  (lines 663-671: binary only, `stdin=DEVNULL`, `start_new_session=True`,
  cwd = repo root). No `wmctrl -a/-r/-c`, activation, click/move/key sending
  anywhere (the words “click/activat…” occur only negated: lines 36, 402).
  Child env is `DISPLAY` (arg/env/`:0`) + `CASCADE_FPS_LOG=1` with
  `CASCADE_STREAM_*` stripped (lines 73-78, 650-654). This is a genuinely
  bare launch.
- **Competitor detection — PASS.** `snapshot_all` (184-234) runs
  `wmctrl -l` (parse 148-156), `wmctrl -l -p` (159-171, gives pid),
  `xwininfo -root -tree` (174-181), `pgrep -x/-a cascade` (192-193, pid list
  208-215), de-duplicates windows by normalised winid merging pid/sources
  (216-228), filters Cascade titles (144-145, 228). Competitor =
  pre-existing pids **or** windows (line 617). `snapshot_before/after` +
  during-snapshots and load are embedded in transcript and JSON.
- **`BLOCKED-WINDOW-STATE` default abort, exit 2, no launch — PASS.**
  Lines 627-633: competitor present and `--allow-competitor` absent →
  `finish(BLOCKED-WINDOW-STATE, …, exit 2)` *before* the binary-exists check
  and long before `Popen` (line 663). Listing-unavailable also aborts at
  exit 2 (620-626). Evidenced live in §B2 (abort-test: `child_pid=None`).
- **`--allow-competitor` labelling + non-certification — PASS.**
  Argparse (354-357); with a competitor, PASS still returns exit 0 only if
  our window is distinguished (new winid vs before-snapshot and/or
  `pid == child pid`, 702-737, 758-777), labelled
  `window_state=COMPETITOR-PRESENT`, `certifying_clean_desktop=False`
  (782-784); undistinguished competitor → BLOCKED exit 2 (772-777);
  below-threshold competitor run → `FAIL-CONTENDED` exit 1, also
  non-certifying (785-791). Clean PASS/FAIL-CLEAN are the only certifying
  verdicts (793-800).
- **Winid normalisation bugfix — PASS.** `norm_winid` (64-70)
  canonicalises via `int(raw,16)` → `0x{:x}`, so `0x05e00003 == 0x5e00003`;
  applied in all three parsers (154, 169, 179) before de-duplication.
  R3 probe: `norm_winid("0x05e00003") == norm_winid("0x5e00003") == "0x5e00003"`,
  and all three parsers yield the same normalised entry. Exercised live:
  the before-snapshot competitor appears **once** with winid `0x5e00003`
  and all three sources merged (§B2).
- **Own-pgid cleanup only — PASS.** Child started with
  `start_new_session=True` (670); `terminate_our_group` (276-319) verifies
  `getpgid(pid) == pid` before any `killpg`, and on mismatch refuses
  `killpg` and signals only the child pid; TERM → grace → KILL; always run
  from a `finally` path (739-749). Competitors are only listed and
  post-checked for liveness (754-755) — never signalled. Live proof in §B2.
- **Threshold 5 (spec) vs ≥3 (prompt) discrepancy — PASS, resolved in
  favour of spec and documented in code.** Default is 5 (line 347, help
  “default: 5, spec I6”, epilog 339-340, transcript header). The module
  docstring (11-14) explicitly documents that a lower value such as 3 may be
  passed *explicitly* but 5 is the spec threshold; the chosen threshold is
  recorded in every summary/transcript (`min_windows_threshold`). Both live
  runs used 5. The discrepancy is immaterial to `live1` anyway: 7 windows
  passes ≥5 (and ≥3).

Non-blocking nits (do not change any verdict): (i) the branch at line 634
(competitor pid but no winids and no listing) is unreachable given the
earlier listing guard (620) — harmless redundancy, since the default path
aborts on pids alone (617+627) and the `--allow-competitor` path re-checks
distinguishability post-run (772); (ii) `--min-windows` has no lower-bound
validation, so an operator could explicitly pass 0/negative — but that must
be an explicit flag, is recorded in the output, and neither live run did it.

### B2. Evidence audit — `/tmp/opencode/w3bare/` — **PASS (labelled, non-certifying)**

**`live1`** (`20261214T193132_w3i6-live1_*`, console copy byte-identical):

- Verdict: `PASS`, reason “7 cascade-fps windows >= threshold 5”,
  `window_state=COMPETITOR-PRESENT`, `competitor_present=true`,
  `our_window_distinguished=true`,
  **`certifying_clean_desktop=false`**, exit 0. Correctly *labelled*, not a
  clean-desktop certification.
- Numbers internally consistent: timeout 40.0 s, threshold 5, elapsed
  41.302 s (40 s run + snapshots/cleanup); `records_count=10` =
  2× xkbcommon notices (t+0.521) + atlas line (t+19.325, “19.3s”) +
  7 `cascade-fps` windows at t = 25.130, 27.608, 29.683, 32.368, 34.619,
  36.907, 39.154 — every window `frames=120` with `fps = 1000/avg_ms`
  (20.8/48.4/57.9/44.7/53.3/52.5/53.4 ✓) and inter-window gaps
  2.478/2.075/2.685/2.251/2.288/2.247 s matching 120/fps ✓;
  `cascade_stream_lines=0` (bare ✓); stamped `.err` agrees with parsed JSON.
- Competitor distinguished: before-snapshot `cascade_pids=[566205]`, one
  window `0x5e00003` pid 566205 (sources merged from all three listings —
  the normalisation fix working in the live run). Our child pid 595961
  (pgid 595961) appears in every during-snapshot; our new winid `0x6200003`
  appears from t+7.291 vs the before-set and is pid-matched to the child
  from t+21.621. After-snapshot: only competitor 566205 remains, and
  `preexisting_pids_still_alive_after = {566205: True}` — cleanup
  (`sigterm_to_own_pgid`, pgid 595961, exit −15) touched only our group.
- Contention labelled: load before `[10.66, 9.15, 6.10]`, during
  10.45→9.47, after 9.67 — recorded numerically in transcript/JSON (the
  transcript’s own word is `COMPETITOR-PRESENT`; “contended” is this
  reviewer’s characterisation from load 10.66 + a live competitor, and the
  run is non-certifying on both grounds). Binary freshness also labelled:
  binary mtime 19:31:10, not older than `play.rs`.

**Abort path** (`20261214T193244_abort-test_*`, console copy identical):
`BLOCKED-WINDOW-STATE`, exit **2**, reason “pre-existing Cascade
window/process present and --allow-competitor not given (spec-strict abort,
not launched)”, `allow_competitor=false`, elapsed 0.147 s,
`child_pid=None`, `records_count=0`, 0 windows — i.e. **no launch occurred**,
with the same competitor (pid 566205, winid `0x5e00003`) in the
before-snapshot. `snapshot_after` is absent by construction (abort precedes
the after phase), which is consistent, not missing evidence.

Corroboration: the extra `smoke5` run (5 s timeout, atlas at 4.13 s) correctly
yields `FAIL-CONTENDED` exit 1 with `certifying_clean_desktop=false` rather
than a clean FAIL — the labelling pathways behave as coded.

**Gate caveat (for the integrator, not an I6 code failure):** `live1` does
*not* satisfy spec §9 gate #7’s “clean PASS” — no certifying clean-desktop
run exists in the evidence (live1 is competitor-present/non-certifying;
abort-test is a correct BLOCKED). Gate #7 therefore still needs either a
rerun with no Cascade competitor present, or the spec’d signed-exception /
Wave-4 rollover recorded by the integrator. R3 does not overclaim it.

### B3. Executable checks — **PASS**

- `python3 tools/bare_wake_check.py --help` → exit **0**; help states the
  ≥5/40 s spec threshold, default 5, exit-code table, and the
  `--allow-competitor` default-abort semantics.
- `python3 -m py_compile tools/bare_wake_check.py` → exit **0**
  (R3’s `.pyc` by-product removed afterwards; a `fps_harness` pyc from a
  sibling agent was left untouched).
- Winid-normalisation probe (§B1) passes at runtime.

**B) I6 overall: PASS** — tool implements the spec contract and the supplied
evidence is internally consistent, correctly labelled and non-certifying
where it must be; clean-desktop certification for gate #7 remains
**not obtained** (see caveat above).

---

## Summary

- **I4: PASS** — 8 new files exactly as spec’d; 11/11 goldens parse as
  ChunkGolden v1 and reproduce byte-identical under independent recapture;
  3 committed baselines untouched (full sha256 verified).
- **I6: PASS (labelled, non-certifying)** — bare (xdotool-free) launch,
  competitor detection/abort/labelling, winid normalisation, own-pgid-only
  cleanup, spec threshold 5 documented against the ≥3 prompt variant;
  `live1` PASS is competitor-present with
  `certifying_clean_desktop=false` (7 windows, competitor pid 566205 vs
  ours 595961/`0x6200003`, atlas 19.325 s, load 10.66 labelled), abort path
  evidenced at exit 2 with no launch; `--help` and `py_compile` clean.
- No commits made by R3; only this report written in-tree.
