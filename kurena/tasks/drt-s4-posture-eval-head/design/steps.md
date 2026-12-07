# steps — ordered work packages and commit plan

One ticket ≈ small commits; each leg's extracts + results
entry is its own commit so the ~4 h s4-i2 leg cannot lose
the completed default-i2 work.

## WP0 — prep (no commit)

- Verify main checkout clean on `dev` @ `95043d0`
  (v0.18.17 + this spec; `git diff HEAD -- crates/` empty),
  `cargo build --release -p grus-eda`, PDK files present,
  jpeg inputs present, `runs/drt-s4-posture-eval-head/`
  dirs created (measurement.md Step 0).
- Sanity: nothing to run yet — the `default-i2` leg IS the
  pipeline proof (its `43f146a1…` sha256 anchor validates
  the whole harness before the long leg commits).

## WP1 — jpeg `default-i2` (~40–70 min) → commit 1

Route leg (`--max-iters 2`, no posture flags) → **sha256
anchor check before anything else**: DEF sha256 must equal
`43f146a1e7038d85aa18dd35145f6869b7aa8fb27126b7e5905de36f3cd13e64`
and census must hit 12,647 unrouted / 22,719 pins / iters 2.
A mismatch is a stop-and-investigate finding (the
BothParties byte-stability argument is the reason it
*should* match — measurement.md §anchors), NOT a license to
proceed to s4-i2 on a broken baseline.

Then DRC leg → extract (route + DRC) → interim
`docs/results.md` entry → copy extracts into the worktree.

Commit: `test: drt-s4-posture-eval-head jpeg default-i2 HEAD leg`
(files: `tests/designs/jpeg/jpeg.drt.s4-posture-eval-head.
default-i2.log`, `…drc.s4-posture-eval-head.default-i2.log`,
`docs/results.md`)

## WP2 — jpeg `s4-i2` (~3.8–4.5 h, attended) → commit 2

Route leg (`--max-iters 2 --res-hist-step 4 --ripup-mode
displacer`) → DRC leg → extracts → results.md entry.
Attempt-N protocol on session kill (measurement.md). Watch
`drt: blocker-ext window=` lines live under
`GRUS_DRT_TIMING=1` — fires at iters 2/6/10 if all three
fire (ceiling `iterations=14`). Record `route_ms`, `drt:
total` wall, `iter_progress`, `unrouted_kinds` split,
`unrouted_blockers`, DEF sha256.

Commit: `test: drt-s4-posture-eval-head jpeg s4-i2 HEAD leg`
(files: `tests/designs/jpeg/jpeg.drt.s4-posture-eval-head.
s4-i2.log`, `…drc.s4-posture-eval-head.s4-i2.log`,
`docs/results.md`)

## WP3 — posture diff (~5–15 min) → commit 3

`drc_posture_diff.py` per measurement.md (no `--eo`) →
committed extract `jpeg.drc.s4-posture-eval-head.diff.log`
+ `--out` JSON sidecar in `runs/`. Self-checks must pass;
a `SELF-CHECK FAIL` is named in results.md, not routed
around. If the script hits a jpeg-specific parse gap, a
minimal fix lands as its own `fix:`/`test:` commit first —
record it (reuse, don't fork).

Commit: `test: jpeg HEAD posture-pair DRC diff`
(files: `tests/designs/jpeg/jpeg.drc.s4-posture-eval-head.
diff.log`, optionally `tests/designs/drc_posture_diff.py`,
`docs/results.md`)

## WP4 — determinism spot-check → fold into WP5 commit

Apply the pre-registered rule (measurement.md §determinism):
jpeg s4-i2 rerun only if ~4 h attended budget clearly
remains; else the gcd s4 CLI leg (~2 min). Record which +
why in the closing results entry. Extract committed per
measurement.md.

## WP5 — decision refresh + close-out → commit 4

- Closing `docs/results.md` entry: refreshed decision table
  (vintage column; aes HEAD row + dated correction note;
  jpeg HEAD row; eval rows carried with labels), per-design
  recommendations with reasoning per decision.md rubric,
  jpeg keep-opt-in verdict stated explicitly, cross-design
  verdict restated, determinism record, version decision.
- `docs/e6-drt.md` dated follow-on paragraph (rewrite the
  stale "keep-opt-in caveat stands" clause).
- `docs/status.md` E6 cell clause + Last-updated prepend.
- Gate: `cargo test --workspace --profile verify` +
  `cargo clippy --workspace -- -D warnings` green in the
  worktree (no code changes expected; this is the
  regression gate, not a measurement).

Commit: `docs: drt-s4-posture-eval-head refreshed posture decision`
(files: `docs/results.md`, `docs/e6-drt.md`,
`docs/status.md`, determinism extract if WP4 ran,
`Cargo.toml` only if a bump was decided — none expected)

## Failure / stall protocol

- `default-i2` anchor divergence → stop before s4-i2;
  record actuals + root-cause hypothesis in results.md;
  surface via kurena card.
- s4-i2 session kill → restart from scratch, keep
  `attempt<N>.log`, verify iteration-marker identity across
  attempts (eval precedent).
- s4-i2 wall threatening budget → surface via kurena card;
  do not kill silently.
- Leg error/non-convergence → keep raw log in `runs/`,
  record failure + root cause in results.md, surface.
- DRC `SELF-CHECK FAIL` in the diff → name it; check
  TLEF via mapping / DEF parse coverage before assuming
  emit drift.
- All legs detached-friendly: each `tee`s its own log;
  polling the log file is sufficient progress monitoring
  (`kurena wait --stall-after 900` pattern). The s4-i2
  leg is the stall risk — it is attended by design.

## Files

- `docs/results.md`
- `docs/e6-drt.md`
- `docs/status.md`
- `Cargo.toml` — conditional, WP5 only (none expected)
- `tests/designs/jpeg/jpeg.drt.s4-posture-eval-head.*.log`
- `tests/designs/jpeg/jpeg.drc.s4-posture-eval-head.*.log`
- `tests/designs/jpeg/jpeg.drc.s4-posture-eval-head.diff.log`
- `tests/designs/jpeg/jpeg.drt.s4-posture-eval-head.s4-i2.det.log`
  — only if the jpeg determinism rerun happens
- `tests/designs/gcd/gcd.drt.s4-posture-eval-head.s4-det.log`
  — only if the gcd fallback runs
- `tests/designs/drc_posture_diff.py` — only if a jpeg parse
  gap forces a fix
- `tests/designs/{jpeg,gcd}/runs/drt-s4-posture-eval-head/`
  (gitignored — not committed)
- `crates/grus-eda-core/tests/drt.rs` — not expected to
  change
- `kurena/tasks/drt-s4-posture-eval-head/design/` — this set
