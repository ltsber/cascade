# Wave 3 — R1 Review (I1 runbook + I5 +32 verts)

Reviewer R1, read-only audit. Spec: `docs/waves/wave-03-spec.md` §§R1/§I1/§I5.
Tree note: during this audit I3's temporary mouse instrument landed in the
same working tree (`play.rs` hunks at :903/:919, +23 lines, R2's scope). It
shifts post-919 line numbers by +22 in the *current* tree and does not touch
I1's or I5's owned hunks. Line refs below are judged against HEAD+I5 numbering
(the numbering I1/I5 landed against), with the +22 shift noted where relevant.

## A) I1 — runbook bound restatement (`docs/waves/wave-02-fps-runbook.md`)

### A1. §8.2 restated bound == spec §5 verbatim — **PASS**
Python whitespace-normalised compare (my own run): spec §5 block from
"Historical texts are **not** rewritten; runbook §8.2…" to just before
"`tools/stream_classify.py` (I7) encodes" vs the same block in runbook §8.2
(lines 513–537) — normalised lengths both 1766 chars, **equal**.
Floor numbers trace to PERF2: `wave-02-perf2.md` §§3–5 contain 59.5–61.8 ms
zero-work floor (3/99 idle windows, line 241), 71.6 ms walk2-w6 streaming
worst (lines 134/147), legacy crosses 329–370 ms. ✓

### A2. `PENDING-I1` tags — **PASS**
`grep -c PENDING-I1` on the runbook = **0** (also zero `PENDING` of any kind).
No historical marked mentions remain to judge; spec accept ("no
`PENDING-I1` string remains") met literally.

### A3. `CASCADE_*` vars exist in code; stream semantics present-tense — **PASS**
Runbook vars extracted: `CASCADE_FPS_LOG`, `CASCADE_ASSETS`,
`CASCADE_ASSETS_DIR` (launcher), `CASCADE_STREAM_JOBS`, `CASCADE_STREAM_BUDGET`,
`CASCADE_STREAM_WALK`, `CASCADE_LAUNCHER_SMOKE`, `CASCADE_LAUTCHER_SMOKE`
(legacy alias). Every one found in code (`play.rs`, launcher `main.rs:15-16`,
`settings.rs:46`). (`CASCADE_STREAM` in the grep hit list is the §preamble
grep pattern `CASCADE_STREAM\|cascade-stream`, not a claimed var.)
`parse_stream_jobs` (`play.rs:327-339`, read at :555) verified against §3:
None/empty/non-numeric incl. `"abc"`/`"-1"` → 1 (parse `Err` arm), `"0"` → 0
legacy-unlimited, `1..=8` as-is (`n.min(8)`), `>8` → 8. Runbook §3/§10.7 state
exactly this. `CASCADE_STREAM_BUDGET`/`CASCADE_STREAM_WALK` exact-`"1"`
(`is_ok_and(|v| v == "1")`, :556-557) as stated. Present-tense accurate. ✓
Note (not a defect): I5's new `CASCADE_STREAM_DEBUG_VERTS` is not in the §3
table — I1/I5 landed in parallel and §3's re-grep instruction surfaces it;
integrator/D2 may add a row.

### A4. Diff scope — touched sections only — **PASS**
`git diff` on the runbook (245 lines changed) clusters in: preamble
(purpose + streaming-vars status), §3 env table, §4.4 (one walk-comparability
line), §5.1 (probe semantics + jobs/stream_ms classification note, ref
:831-841), §6.2 (landed-streaming startup note), §8/§8.1/§8.2/§8.3 (probe
formats, restated bound, KD#12 pointer, border-click row → `tools/border_click_test.py`),
§9 streaming matrix/rules, §10.7 env exactness, Appendix B source index.
Every hunk is a spec'd I1 touch or a direct consequence (PENDING-I1 removal /
bound reference). §§1,2,4.1–4.3,5.2–5.5,6.1,7, App A untouched.
Stale line refs in untouched sections were spot-checked and are **not
misleading for execution**: §1.1 atlas-candidate refs (`:268-276`, fallback
`:290` — actually `load_atlas` :187ff) and §4.1's Wave-2 "§I5 ladder"
cross-reference (the ≥5-windows/40 s criterion is stated inline, §4.3
procedure works as written) pre-date I1 and do not change any procedure.
Refreshed refs in touched sections verified correct at landing numbering
(e.g. `parse_stream_jobs` :327-339, env reads :555-557, `desired_vertices`
:708-722, settled emission :1037-1047, `queues_pending` :290-292, teleport
block :935-950 pre-I3 → :957-972 current tree after I3's +22 instrument).
The §8.2 verbatim block's internal `play.rs:844` is spec §5's own text, frozen.

### A5. KD#12 pointer — **PASS**
Blockquote at runbook lines 501–508, inside §8.2 immediately above the
restated bound (line 510): names KD#12, the integrator PASS-WITH-WAIVER, and
"historical texts are not rewritten… Do not re-judge the Wave-2 runs as PASS
under the new bound." Also cross-ref'd in §8 intro (437–439) and App B (677).

**I1 overall: PASS.**

## B) I5 — legacy +32 verts (`play.rs` gated dump + evidence in `/tmp/opencode/w3i5/`)

### B1. Dump code scope and gate — **PASS**
`git diff` on `play.rs`: the I5 hunk is **+31 lines, 0 deletions**, inserted
immediately after the existing `cascade-stream-settled:` `eprintln!` inside
the settled-edge block (was :1037-1047 pre-I3; gate now :1073 after I3's +22).
Existing probe/settled format strings untouched (pure insertion). Gate is
`std::env::var("CASCADE_STREAM_DEBUG_VERTS").is_ok_and(|v| v == "1")` —
exact `"1"`, read at settle emission only, inert when unset. One line per
`desired_chunks(stream_center)` chunk (49/settle: dumps show 245 = 5×49,
343 = 7×49 ✓), additive `cascade-stream-verts:` lines, unmeshed chunks emit
zeros. No pump change (correct: no H1-class fix proven, §I5 "fix only if
proven"). Note: the dump inherits the settled block's `stream_log` gate, so
it requires `CASCADE_STREAM_BUDGET=1` as well — runs set both; spec's
"at settled emission" wording permits this.

### B2. Evidence audit — **PASS** (with two precision notes)
Re-ran `diffdumps.py` plus an independent python parse of all 7 `.err` files:
every dump's per-settle chunk sums match its `vertices_desired` (49 chunks
each), and every chunk row's `total` equals the sum of its 4 layers.

- **Clean A/B:** `w3i5-budget3bare` vs `w3i5-legacy2bare` — both bare,
  identical centre sequence (0,0)→(1,0)→(2,0)→(3,3)→(6,3), settled
  `vertices_desired` sequence **369012 / 326624 / 303104 / 276472 / 282072 in
  both modes**, `jobs_total` identical at every settle (142/168/194/277/345),
  **per-chunk diff empty over 245 rows** (`diffdumps.py`: "total differing
  rows: 0 of 245 A-rows"). Claim confirmed exactly.
- **Historical +32 geometry:** spec/PERF1 intermediates were +32 at
  (1,0)/(2,0)/(3,3) (326656/303136/276504), equal at spawn and final. A single
  persistent culprit chunk must lie in ∩squares(1,0),(2,0),(3,3) =
  x∈[0,4], z∈[0,3], minus final square (6,3) (x≥3) → **x∈[0,2], z∈[0,3]** ✓
  sound. (Spawn equality additionally requires the culprit's mesh to change
  after the spawn settle — true in the live repro below.)
- **Live reproduction:** `w3i5-legacy3act` (activated, drifted centres):
  chunk **(0,0)** reads (2264, 216, 0, 0, 2480) at spawn settle, then
  **(2272, 224, 0, 0, 2496)** at (1,0) and persistently at (1,1)/(2,0)/(3,3)/
  (2,3) — i.e. **+16 total = solid +8, cutout_mipped +8** (the +8 layer is
  `cutout_mipped`, not plain `cutout`). Chunk (0,0) ∈ x[0,2]×z[0,3] ✓ and
  exits the desired square at final centre (6,3), consistent with final
  equality (282072 in every run).
- **Inert check:** `inert.err` has 10 settled lines, **0** `cascade-stream-verts:`
  lines ✓ consistent with the unset-env gate in code.

Precision notes (do not change the verdict): (i) no saved dump reproduces a
**+32 total** — legacy3act's (1,0) total is +16 vs clean; historical +32 may
be two +16 chunks or a different single-edit delta, and the dumps cannot
distinguish. The load-bearing result — clean budgeted-vs-legacy equality at
all centres with identical visitation — **is** reproduced. (ii) Drifted runs
(budget1, budget2bare, legacy3act) differ from canonical runs by thousands of
verts on edge rows (e.g. centre (2,0), z=-3 row) purely because their visited
centre sequences generated different beyond-square neighbours; settled mesh
is a function of loaded-set history. Only same-sequence pairs are valid A/B,
and the clean pair is same-sequence. ✓ handled correctly by I5's claim scope.

### B3. H1/H2/H3 rejections — **PASS** (sound)
- **H1 (missed reprepare via `:689` guard): rejected soundly, and stronger
  than the jobs_total argument alone.** In `pump_streaming` the priority
  chain (prepare > generate > reprepare, :676-694) means a generate job only
  executes when `pending_prepare` is **empty**; the only entry added before
  the neighbour loop is the generated chunk itself (:685, ≠ any neighbour n).
  So `!pending_prepare.contains(&n)` is always true at gen time — the guard
  cannot skip a reprepare. Corroborated empirically: identical `jobs_total`
  at all 5 clean settles (a missed differential reprepare would desync the
  count) and empty per-chunk diff.
- **H2 (absent vs present-empty section): rejected soundly for vertex
  counts.** `ChunkStore::block` returns AIR for unloaded chunks
  (`mc189-world` :298-301), `Chunk::get` returns AIR for absent sections
  (:196-199) — identical to a present all-air section. The mesher's run path
  never branches on `is_chunk_loaded` (grep: only `block`/`sky_light`/
  `block_light` sampled; `should_cull` uses block states only). Light
  sampling differs (absent section light 0 vs filled 15) but affects vertex
  colour/AO eligibility, not quad emission. Caveat correctly bounded:
  absent vs present-**with-terrain** does change counts (seen in drifted
  runs) — that is ordinary mesh convergence via reprepare-on-gen, not a
  legacy/budgeted mode difference.
- **H3 (stale pre-teleport mesh): rejected soundly.** `rebuild_stream_queues`
  retains pending reprepares across centre changes via
  `retain_pending_reprepare` (:629 — sort only, no clear path);
  `pending_prepare` is retained∩desired and loaded-unmeshed desired chunks
  are re-queued (:634-642); the gen branch enqueues reprepares for meshed
  neighbours with no desired-membership filter (:686-692), so a chunk
  meshed before a neighbour existed is remeshed when that neighbour
  generates, whenever that occurs. No code path strands a stale mesh at
  settle; queues-empty settle therefore implies converged meshes.

Residual honesty note: the dumps prove *where/when* the legacy3act (0,0)
+16 arises (between spawn settle af=1 and (1,0) settle af=180, persistent,
`jobs_total`-invisible) — consistent with an activation-click edit remesh
via `reprepare_block` (uncounted by the pump). No probe line logs edits, so
that positive attribution is inference from timing+counts, not direct log
proof. With H1/H2/H3 structurally excluded and clean A/B equality restored,
this residual does not block the item; T2/PERF should treat historical
activated-legacy intermediates as artefact-prone (KD-worthy via D2 if the
integrator agrees), not as a streaming defect. No pump fix was made — correct
per §I5 ("fix only an H1-class missed enqueue").

### B4. Tests — **PASS**
`TMPDIR=/home/ltsber/.cache/mc189-tmp CARGO_BUILD_JOBS=2 cargo test --offline
-j 2 -p mc189-game` run by R1: **`test result: ok. 43 passed; 0 failed`**
(exactly the expected 43; run includes I3's temporary instrument, which adds
no tests). Clippy/fmt per instructions spot-checked via diff scope only (no
additional heavy cargo under contention): I5 hunk is a single additive block
matching surrounding style (4-space indent, `eprintln!` shape mirroring the
settled line above it); no other crate/file touched by I5.

**I5 overall: PASS.**

## Overall

- **I1: PASS** — §8.2 verbatim (whitespace-normalised equal), zero
  `PENDING-I1`, vars/semantics accurate, KD#12 pointer in place.
- **I5: PASS** — +31-line gated additive dump, inert by default; clean A/B
  equality reproduced from saved dumps (245-row diff empty); geometry and
  chunk-(0,0) +16 reproduction verified in the dump files; H1/H2/H3
  rejections sound on code reading and counts. Notes for integrator/D2:
  (a) refresh post-I3 line refs (+22 after :919) at rebuild and consider a
  `CASCADE_STREAM_DEBUG_VERTS` row in runbook §3; (b) historical +32 total
  vs live +16 single-chunk repro gap, and the unlogged-edit inference —
  candidate KD annotation, not a streaming fix.
