# drt-s4-posture-eval-head — overview

Measurement-only ticket: re-run **jpeg** on HEAD
(v0.18.17 tree) under both routing postures with the eval's
`--max-iters 2` cap, refresh the stale per-design verdicts in
the `drt-s4-posture-eval` decision table, and re-issue the
recommendations. **No routing-code changes.** The deliverable
is the updated `docs/results.md` decision table plus the
docs/status refresh — same shape as `drt-s4-posture-eval`,
scoped to the one design whose keep-opt-in call is still
unverified on HEAD.

## Why the eval verdict is stale

`drt-s4-posture-eval` (2026-12-06, `dev` @ `5f572a0`,
v0.18.13) returned verdict **preset** with per-design calls —
`aes keep opt-in`, `jpeg (capped@2) keep opt-in` — measured on
the pre-B1 tree. Four later tickets moved the ground:

| ticket | version | effect on the measured postures |
|---|---|---|
| `drt-quality-preset` | v0.18.14 | `--preset quality` CLI sugar for the exact s4 argv — no route change (DEF byte-identical on gcd + picorv32) |
| `drt-neg-attach-residual` | v0.18.16 | B1 `NetRun::extend_clean_miss` — **displacer-gated** (`maze.rs` ~5954: `if displacer && attach_offers.is_some()`); s4 routes changed (aes probe 2,028→1,923 unrouted nets, picorv32 790→752, gcd 12→10), BothParties byte-identical by construction |
| `drt-neg-wave-postb1` | v0.18.17 | `NW|` census bitmasks — write-only attribution fields, no route effect |
| `drt-blocker-ext-w4-postb1` | (revert) | `ATTACH_EXT_MAX_WINDOWS` 3→4 measured and reverted — shipped tree identical to v0.18.17 |
| `drt-s4-drc-regression` | (measurement) | aes s4 probe leg + `drc_posture_diff.py`; proved the eval-era aes finding regression (3→9) is **flat on HEAD (3→3)** and the antenna delta is coverage/composition |

Consequence: the **default** posture's routes are unchanged
since the eval (BothParties never reaches `extend_clean_miss`;
the only other `src/` diffs are the preset CLI layer and
probe-only plumbing) — the eval `default`/`default-i2` DEFs
remain valid HEAD-equivalent artifacts. The **s4** posture's
routes DID change (B1) — every s4 number in the eval table is
pre-B1. aes is already re-measured (regression ticket, probe
leg); jpeg is the only large unrouted design left
unverified, hence this ticket.

## Postures (unchanged from the eval)

| label | argv delta vs bare `grus-eda drt` | meaning |
|---|---|---|
| `default-i2` | `--max-iters 2` | shipped steered default (`occ=enabled`, `MAX_ITERS` overridden to the jpeg baseline cap 2, `RES_HIST_STEP_DEFAULT=0`, `wave_steer` on, `steer_surcharge=relative-min`, `ripup=both-parties`) |
| `s4-i2` | `--max-iters 2 --res-hist-step 4 --ripup-mode displacer` | the opt-in quality-frontier posture; `displacer` can fire up to `ATTACH_EXT_MAX_WINDOWS=3` extension windows, each granting `ATTACH_EXT_SOFT_ITERS+1 = 4` iterations **on top of** `--max-iters` → ceiling `iterations=14` |

The `--max-iters 2` cap is stated explicitly on **both** legs
(eval convention; acceptance requirement). `--preset quality`
would be byte-identical sugar for the s4 flags, but the
explicit argv is used so the legs match the eval's recorded
command lines verbatim.

## Work packages (detail in steps.md)

1. **jpeg `default-i2` leg** (~40–70 min wall) + `grus-eda
   drc` + extract + interim results.md entry.
2. **jpeg `s4-i2` leg** (~3.8–4.5 h wall, attended, serial) +
   `grus-eda drc` + extract + results.md entry. Session-restart
   protocol per the eval's attempt-1/attempt-2 precedent.
3. **`drc_posture_diff.py`** on the new HEAD pair (no `--eo` —
   see decision 1) → committed diff extract.
4. **Determinism spot-check** — jpeg s4-i2 rerun if wall-time
   permits, else the cheap gcd s4 leg; choice + reason
   recorded.
5. **Decision refresh** — aes row folded to HEAD numbers,
   jpeg row to the new numbers, per-design recommendations
   re-issued, `docs/e6-drt.md`/`docs/status.md` updated,
   verify+clippy gate.

## Key decisions (and rejected alternatives)

1. **CLI legs only — no jpeg probe leg in `tests/drt.rs`.**
   `grus-eda drt` prints every acceptance field (`guided/
   routed/unrouted/iterations/route_ms`, `unrouted_kinds`,
   `unrouted_blockers`, `iter_progress`/`iter_prov`,
   `drt: blocker-ext window=` under `GRUS_DRT_TIMING=1`) and
   emits the DEF the `drc` leg consumes. `drc_posture_diff.py`
   parses the CLI log format directly (`  unrouted <name>`
   census, `wirelength_um ours=`, `via.* ours=` — all present
   without `--reference`). An `EO|` owner census would need a
   new jpeg leg cell plus a **second ~4 h route** — the jpeg
   verdict question (does DRC/antenna still regress on every
   axis + is pin yield still weak) does not need
   owner-level attribution; the eval didn't have it either.
   `crates/grus-eda-core/tests/drt.rs` stays untouched unless
   implementation hits an unanticipated gap (then escalate via
   the kurena card — do not silently add legs).
2. **`drc_posture_diff.py` runs without `--eo`.** The script's
   `eo` input is optional; without it every `eo_member` tag is
   `none` and the report says so. The finding diff, antenna
   decomposition (`s4_only_routed`/`changed_both`/wirelength
   split), and residual co-location — the evidence the
   refreshed verdict actually needs — are all EO-independent.
   Reuse the committed script; no fork. A parser fix for a
   jpeg-specific DEF shape is acceptable as its own `fix:`/
   `test:` commit if the self-checks expose one — record it.
3. **Serial legs only, in the main checkout.** `route_ms` is
   single-process wall time (the `drt-blocker-ext-w4`
   contention precedent); all artifacts land in
   `tests/designs/jpeg/runs/drt-s4-posture-eval-head/`
   (gitignored, survives worktree deletion — kurena#39).
   Committed `.log` extracts are copied back into the
   worktree before each commit.
4. **Antenna "regression" is judged on the diff
   decomposition, not raw counts.** The regression ticket
   showed aes's eval-era antenna growth was mostly *coverage*
   (54/72 new violating nets were unrouted under default —
   `dwl=0.0`, mechanically added by routing more nets) plus
   composition, not per-net degradation. The refreshed jpeg
   verdict applies the same standard: count deltas AND the
   `s4_only_routed`-vs-`changed_both` split decide whether
   keep-opt-in stands. The rubric is fixed in decision.md
   before the numbers land.
5. **No `--reference` on DRC legs.** jpeg has no
   `jpeg.drc.reference.json` (eval convention). The
   `default-i2` DEF sha256 anchor transitively re-proves the
   DRC surface: a byte-identical DEF must produce the eval's
   29 findings / 377-net / 550-pin antenna counts — any delta
   is DRC-code drift, a finding to name.
6. **Version bump: none expected.** Measurement + docs only
   (the `drt-blocker-ext-w4`/eval precedent); decided at
   close-out and recorded in the commit message.

## Evidence surface

- Route extracts (committed):
  `tests/designs/jpeg/jpeg.drt.s4-posture-eval-head.{default-
  i2,s4-i2}.log` — emit census, `unrouted_kinds`,
  `unrouted_blockers`, `iter_progress`/`iter_prov`,
  `drt: blocker-ext window=` fires, phase/res totals — the
  eval's grep-ERE contract verbatim.
- DRC extracts (committed):
  `tests/designs/jpeg/jpeg.drc.s4-posture-eval-head.{default-
  i2,s4-i2}.log` — header + rule table + claim boundary +
  antenna line(s), per-finding bbox lines dropped.
- Diff extract (committed):
  `tests/designs/jpeg/jpeg.drc.s4-posture-eval-head.diff.log`
  — `drc_posture_diff.py` stdout verbatim + `--out` JSON
  sidecar in `runs/`.
- Determinism extract (committed, if run):
  `jpeg.drt.s4-posture-eval-head.s4-i2.det.log` or
  `gcd.drt.s4-posture-eval-head.s4-det.log`.
- Raw logs, DEFs (~32/48 MB), DRC JSONs, diff sidecar stay in
  `runs/drt-s4-posture-eval-head/` — never committed.

## Risks / honest-runtime notes

- **jpeg s4-i2 is the long pole: ~3.8–4.5 h** (eval
  `route_ms` 13,663,058 ms + emit; post-B1 direction unknown —
  B1 *reduced* unrouted on both measured s4 postures, which
  could shorten or lengthen the leg). It runs attended in the
  main checkout; if a session restart kills it, restart from
  scratch and keep the partial as
  `jpeg.s4-i2.attempt<N>.log` (eval precedent — attempt-1/2
  markers were verified identical through iter 7). If it
  threatens the run budget, surface via the kurena card — do
  not kill it silently; the acceptance requires the number.
- **`route_ms` is session-dependent.** The decision compares
  the same-session d→s4 pair; absolute walls are context.
- **Post-B1 jpeg s4 could differ substantially** — that is the
  point of the ticket. No pre-registered literal exists for
  s4-i2; directional expectations only (measurement.md
  §anchors).
- **Main-checkout binary freshness**: main `dev` and this
  worktree are both at `95043d0`; `git diff` under `crates/`
  is empty, so `cargo build --release -p grus-eda` in the
  main checkout produces the HEAD router. Record the HEAD sha
  in the results entry.

## Files

- `docs/results.md` — jpeg HEAD pair entry + refreshed
  decision-table entry (the deliverable)
- `docs/e6-drt.md` — posture paragraph verdict refresh
- `docs/status.md` — E6 row known-gaps cell + Last-updated
- `tests/designs/jpeg/jpeg.drt.s4-posture-eval-head.*.log`,
  `tests/designs/jpeg/jpeg.drc.s4-posture-eval-head.*.log` —
  committed extracts
- `tests/designs/gcd/gcd.drt.s4-posture-eval-head.s4-det.log`
  — only if the gcd determinism fallback runs
- `tests/designs/jpeg/runs/drt-s4-posture-eval-head/` (+
  `tests/designs/gcd/runs/drt-s4-posture-eval-head/`) —
  gitignored scratch
- `tests/designs/drc_posture_diff.py` — reuse; fix only if a
  jpeg-specific parse gap surfaces
- `crates/grus-eda-core/tests/drt.rs` — **not expected to
  change** (see decision 1)
- `Cargo.toml` — version bump only if close-out decides one is
  warranted (none expected)
- `kurena/tasks/drt-s4-posture-eval-head/design/` — this
  design set
