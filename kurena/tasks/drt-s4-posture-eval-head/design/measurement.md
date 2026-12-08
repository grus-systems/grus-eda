# measurement — leg commands, artifacts, extracts, anchors

All run artifacts land in the **main checkout**
(`/Users/q0tzly/dev/github.com/grus-systems/grus-eda`)
`tests/designs/<d>/runs/drt-s4-posture-eval-head/`
(gitignored scratch that survives worktree deletion —
kurena#39). Committed `.log` extracts are copied back into the
worktree's `tests/designs/<d>/` before each commit. Legs are
**serial** — `route_ms` is single-process wall time (see
`drt-blocker-ext-w4/design/measurement.md` preamble for the
contention precedent). Both postures carry the jpeg baseline
cap `--max-iters 2` — stated on every command below and in
the results entry (acceptance requirement).

## Step 0 — prep (main checkout)

```sh
cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda
git status --porcelain        # expect clean, on dev
git log --oneline -1          # record HEAD (expect 95043d0, v0.18.17+spec)
git diff HEAD -- crates/ | wc -l   # sanity: no uncommitted routing drift
cargo build --release -p grus-eda
PDK=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd
TLEF=$PDK/techlef/sky130_fd_sc_hd__nom.tlef
LEF=$PDK/lef/sky130_fd_sc_hd.lef
ls "$TLEF" "$LEF"
ls tests/designs/jpeg/jpeg.placed.def tests/designs/jpeg/jpeg.guide
mkdir -p tests/designs/jpeg/runs/drt-s4-posture-eval-head
mkdir -p tests/designs/gcd/runs/drt-s4-posture-eval-head   # determinism fallback only
```

Inputs verified present in the main checkout: `jpeg.placed.def`
+ `jpeg.guide` (both gitignored, generated once — confirmed
present this session). jpeg has **no** `jpeg.drc.reference.json`
— no `--reference` on its DRC legs (eval convention).

## Route-leg template

```sh
GRUS_DRT_TIMING=1 target/release/grus-eda drt \
  --tlef "$TLEF" --lef "$LEF" \
  --def   tests/designs/jpeg/jpeg.placed.def \
  --guide tests/designs/jpeg/jpeg.guide \
  --out-def tests/designs/jpeg/runs/drt-s4-posture-eval-head/jpeg.<leg>.def \
  --no-self-drc --max-iters 2 \
  [--res-hist-step 4 --ripup-mode displacer] \
  2>&1 | tee tests/designs/jpeg/runs/drt-s4-posture-eval-head/jpeg.<leg>.log
```

`GRUS_DRT_TIMING=1` gates the `drt: blocker-ext window=N
iter=I attach_blk=… wave_blk=… failed=… soft_iters=3` fire
lines and the `drt: phases`/`phase`/`hard done`/`res totals`
cpu-sum census — the "iterations fired" evidence. No
`GRUS_DRT_MEM` (not a decision input). No `--reference`
(posture-vs-posture comparison; the eval used none on drt
legs).

Per-leg argv:

| leg | extra argv | est. wall (eval actuals, this host class) |
|---|---|---|
| `default-i2` | `--max-iters 2` | ~40–70 min total (`route_ms` 2,198,462 ms eval; `drt: total` 2,198.7 s) |
| `s4-i2` | `--max-iters 2 --res-hist-step 4 --ripup-mode displacer` | ~3.8–4.5 h+ (`route_ms` 13,663,058 ms eval; post-B1 unknown — B1 reduced unrouted on both measured s4 postures) |

Leg naming keeps the eval's `i2` suffix — the `--max-iters 2`
cap is explicit in the artifact name.

**Session-restart protocol** (eval precedent): if the s4-i2
leg dies mid-run, restart from scratch; rename the killed
log `jpeg.s4-i2.attempt<N>.log` before rerunning. Iteration
markers (`iter bad=` counts, `blocker-ext window=` fires)
through the kill point should be identical across attempts —
verify and record, as the eval did (its attempt-2 matched
attempt-1 through iter 7). A leg that errors or diverges is
logged, not hidden (AGENTS §2).

## DRC-leg template (after each route DEF exists)

```sh
target/release/grus-eda drc \
  --tlef "$TLEF" --lef "$LEF" \
  --def tests/designs/jpeg/runs/drt-s4-posture-eval-head/jpeg.<leg>.def \
  --json tests/designs/jpeg/runs/drt-s4-posture-eval-head/jpeg.<leg>.drc.json \
  2>&1 | tee tests/designs/jpeg/runs/drt-s4-posture-eval-head/jpeg.<leg>.drc.log
```

No `--reference` (no `jpeg.drc.reference.json`). Eval wall
for the s4-i2 DRC was `check=782 s` (~13 min); expect similar
each. The stdout carries `DRC jpeg_encoder: N rules, M
findings`, the per-rule table, `claim boundary:`, and
`antenna jpeg_encoder: X net violations, Y pin violations`;
the JSON adds per-finding bboxes + the `antenna` block. DRC
legs run serially, never overlapping a route leg.

## Posture-diff invocation (after both DRC JSONs exist)

```sh
python3 tests/designs/drc_posture_diff.py \
  --default-drc tests/designs/jpeg/runs/drt-s4-posture-eval-head/jpeg.default-i2.drc.json \
  --s4-drc      tests/designs/jpeg/runs/drt-s4-posture-eval-head/jpeg.s4-i2.drc.json \
  --default-log tests/designs/jpeg/runs/drt-s4-posture-eval-head/jpeg.default-i2.log \
  --s4-log      tests/designs/jpeg/runs/drt-s4-posture-eval-head/jpeg.s4-i2.log \
  --default-def tests/designs/jpeg/runs/drt-s4-posture-eval-head/jpeg.default-i2.def \
  --s4-def      tests/designs/jpeg/runs/drt-s4-posture-eval-head/jpeg.s4-i2.def \
  --tlef "$TLEF" --lef "$LEF" \
  --label "jpeg s4-posture-eval-head (HEAD pair)" \
  --out tests/designs/jpeg/runs/drt-s4-posture-eval-head/jpeg.diff.json \
  > tests/designs/jpeg/jpeg.drc.s4-posture-eval-head.diff.log
```

No `--eo`/`--eo-def-sha256` — no EO census exists for jpeg
(overview decision 1); the report prints `(no --eo file:
ext_window tags all 'none')` — record that line verbatim
in the results entry, it is the honest scope statement. The
script's DEF self-checks (nets-with-geometry == `routed=`,
wirelength ≤0.1%, via totals == `via.* ours=` sums, TLEF via
mapping) must pass — jpeg DEFs are 32/48 MB so expect a few
minutes of Python parse time; a `SELF-CHECK FAIL` is a
parser/emit surprise to name, not to route around. stdout is
the committed extract verbatim (script output is already
filtered report text — no hand edits).

## Determinism spot-check (acceptance — choice recorded)

Pre-registered decision rule, fixed before leg 1:

- **jpeg `s4-i2` rerun** — only if the ticket is otherwise
  complete AND the session clearly has ~4 h of attended
  budget left after WP5 docs. It is the only same-design
  s4-posture determinism evidence on HEAD.
- **else gcd `s4` fallback** — one CLI leg (~1–2 min total):

```sh
GRUS_DRT_TIMING=1 target/release/grus-eda drt \
  --tlef "$TLEF" --lef "$LEF" \
  --def tests/designs/gcd/gcd.placed.def \
  --guide tests/designs/gcd/gcd.guide \
  --out-def tests/designs/gcd/runs/drt-s4-posture-eval-head/gcd.s4-det.def \
  --no-self-drc --res-hist-step 4 --ripup-mode displacer \
  2>&1 | tee tests/designs/gcd/runs/drt-s4-posture-eval-head/gcd.s4-det.log
```

  Compare against the committed HEAD s4 anchor: unrouted
  **10 nets / 12 pins**, `iterations`=20, windows at 8/12/16,
  and DEF sha256 **`0b2b74b1e76f3e2f2de0060bde70e4d98223c123ac3b5836e8b25e1cef45c020`**
  (331,874 B) — the post-B1 `= 3` baseline DEF at
  `tests/designs/gcd/runs/drt-blocker-ext-w4-postb1/
  gcd.s4.base.def` in the main checkout, produced on
  v0.18.17 code (= this HEAD's routing tree). Prefer
  `cmp`/`shasum -a 256` against that file directly over any
  printed literal. Caveat: that DEF came from a probe leg —
  CLI `--out-def` and test-leg `emit_leg`+`write_routed_def`
  are the same emit path (byte-identity pinned historically
  by the eval's `*_DEF_XXH3` consts), so a sha256 match is
  expected; a census-match/sha-mismatch split is itself a
  finding to name, not noise.

  Rationale for expecting the fallback: gcd s4 determinism
  on this exact tree is already triple-proven (two
  separate-process probe runs in `drt-neg-attach-residual`,
  the post-revert reproduction in `drt-blocker-ext-w4-
  postb1`), so the marginal value is a CLI-path confirmation,
  not new information — which is exactly why it is the cheap
  acceptable fallback. Whichever runs, the results entry
  states the choice and the reason.

Note: the `default-i2` leg itself doubles as cross-session
determinism evidence for the default posture — a
`43f146a1…` sha256 match means the v0.18.13-produced DEF and
the HEAD-produced DEF are byte-identical.

## Extract contract (committed artifacts)

Identical to the eval's — filtered verbatim, no editing, no
rounding (perf-jpeg-2 precedent). Implementer verifies each
extract reproduces the numbers quoted in `docs/results.md`.

Route extract `tests/designs/jpeg/jpeg.drt.s4-posture-eval-
head.<leg>.log`:

```sh
grep -E '^(drt: (mem |topos |premark_obs |phases |iter [0-9]+ bad=|attach iter|attach-census|res (iter|totals)|phase (iter|totals)|hard done|hard top|blocker-ext|total )|== drt emit|guided=|unrouted_|self_drc_|iter_progress|iter_prov|pin_collision|area_residual)' \
  <raw log> > tests/designs/jpeg/jpeg.drt.s4-posture-eval-head.<leg>.log
```

Excluded: `drt:   net[…]` per-net progress lines, per-net
`  unrouted <name>` blocks, and per-pin detail (jpeg alone
would add ~12–20 K lines; the counts are the evidence).
`notch_residual`/`hole_residual`/`stub_outside_cover` lines
start with two spaces and are dropped by this ERE — same as
the eval extracts (the counts live on the emit census line;
the diff script reads the RAW log, which keeps them).

DRC extract `tests/designs/jpeg/jpeg.drc.s4-posture-eval-
head.<leg>.log`:

```sh
grep -vE '^    ' <raw drc log> \
  > tests/designs/jpeg/jpeg.drc.s4-posture-eval-head.<leg>.log
```

Drops only the 4-space-indented per-finding bbox detail;
everything else stays verbatim — `DRC jpeg_encoder: N rules,
M findings` header, the 50-rule table, `claim boundary:`,
`antenna …: X net violations, Y pin violations`, and the
2-space-indented `  Net: <name>` antenna listing (the eval
extract `jpeg.drc.s4-posture-eval.s4-i2.log` keeps those —
476 lines — match that shape exactly).

Determinism extract (if gcd fallback):
`tests/designs/gcd/gcd.drt.s4-posture-eval-head.s4-det.log`
— same route ERE. If jpeg s4-i2 rerun: `jpeg.drt.s4-posture-
eval-head.s4-i2.det.log`.

## Sanity anchors (pre-registered — divergence ⇒ stop, investigate)

| leg/metric | expected | source |
|---|---|---|
| `default-i2` unrouted nets | **12,647** | eval entry + perf-jpeg-2 R1 anchor |
| `default-i2` unrouted pins | **22,719** (`NoPath`=16,613 + `Unattachable`=6,106) | same |
| `default-i2` `iterations` | **2** | cap |
| `default-i2` DEF sha256 | **`43f146a1e7038d85aa18dd35145f6869b7aa8fb27126b7e5905de36f3cd13e64`** | eval `jpeg.default-i2.def` == perf-jpeg-2 R1 committed anchor; BothParties route path byte-stable since v0.18.13 (`extend_clean_miss` displacer-gated, `maze.rs` ~5954; only other `src/` diffs are preset CLI + probe plumbing) |
| `default-i2` DRC | **29 findings, all `met1.2`; antenna 377 net / 550 pin** | eval `jpeg.drc.s4-posture-eval.default-i2.log` — a byte-identical DEF must reproduce these exactly (modulo `runtime_ms`); any delta = DRC drift finding |
| `s4-i2` unrouted nets | **no literal** — directional: ≤ 4,411 plausible (B1 reduced unrouted on aes 2,028→1,923 and picorv32 790→752 s4 postures); record actuals either way | eval s4-i2 = 4,411 |
| `s4-i2` `iterations` | ≤ **14** (cap 2 + 3 windows × 4); windows fire at iters 2/6/10 if all three fire | posture ceiling |
| `s4-i2` DEF sha256 | record actual (eval was `f9fbac0e…` — expected to differ, B1 active) | — |
| gcd `s4-det` (fallback only) | unrouted **10/12**, iters 20, windows 8/12/16, DEF sha256 `0b2b74b1…` (331,874 B) | post-B1 HEAD artifact `runs/drt-blocker-ext-w4-postb1/gcd.s4.base.def` |

`route_ms` has no pinned literal (session-dependent); the
same-session s4/default ratio is the comparator, per eval
convention.

## Leg order (serial)

1. `jpeg.default-i2` route → sha256 anchor check **before**
   committing to the s4 leg (a divergence invalidates the
   comparison's baseline — stop and investigate per
   steps.md) → DRC → extract → results.md interim entry →
   commit.
2. `jpeg.s4-i2` route (attended; attempt-N protocol) → DRC →
   extract → results.md entry → commit.
3. `drc_posture_diff.py` → diff extract → commit.
4. Determinism spot-check per the pre-registered rule →
   extract.
5. Decision refresh + docs close-out → commit.

DRC legs may run as soon as their DEF exists — still
serially, never overlapping a route leg.
