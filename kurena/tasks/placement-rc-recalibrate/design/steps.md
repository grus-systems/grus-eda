# placement-rc-recalibrate — steps

Ordered work sequence. Steps 1–3 are pre-flip (measurement +
evidence, no production change); step 4 is the flip commit. Each
step ends green before the next starts. Everything under
`tests/designs/*/runs/` is gitignored — only the script edit in
step 1 and the flip-commit files are committed.

## Step 0 — prerequisites (no code)

- Confirm inputs (all verified present in this worktree;
  `worktree_seed` covers `tests/designs/`):
  `tests/designs/{gcd,picorv32,jpeg}/*.placed.def` + `*.sdc`,
  `gcd|picorv32 *.rcx.spef` + `*.routed.def`, jpeg routed surfaces
  + upstream DEFs under sibling
  `../jpeg-guide-accuracy-probe/tests/designs/jpeg/runs/
  guide-accuracy-probe/`.
- PDK at `$PDK_ROOT`/`~/.ciel` (`sky130_fd_sc_hd` lib/tlef/lef) —
  the emitters and `generate_*` scripts fail loudly without it.
- `cargo build --release -p grus-eda` and a release test build —
  the probe emitters' `est_ms`/wall numbers and the golden scripts
  need release.

## Step 1 — `sweep` subcommand + probe artifacts (commit 1)

- `tests/designs/emit_placement_tree_probe.py`: add the `sweep`
  subcommand per sweep.md (argparse, `_load_joined_cases`,
  `_case_score`, JSONL output, `--promote`). ~60 lines; no changes
  to existing subcommands.
- Run the chain: `placement_tree_probe_dump` (release, ignored) →
  `join` ×4 → `calibrate`. **Gate**: join anchors 269 / 6,744 /
  46,568; calibrate reproduces pd ≈ (1.04, 5.7e-5) @ ~0.1383 —
  drift means bad inputs, stop.
- Run `sweep` box then fine per sweep.md; record actual grids,
  point counts, runtime, winner, score.
- `sweep --promote` on the shipping pass → `calibration.json` `pd`
  entry = winner.
- Commit: `test: Add placement-rc refined-sweep subcommand to
  emit_placement_tree_probe` (or fold into commit 2 if the
  pipeline prefers one commit — the script must land no later
  than the flip commit that cites its output).

## Step 2 — before/after evidence (no commit)

- `placement_tree_probe_emit` (release, ignored) — **before the
  flip**; emits `pd` (winner) and `pd-shipped` (old constants)
  SPEFs.
- `sta gcd pd-shipped` + `sta gcd pd`; `sta picorv32 pd-shipped` +
  `sta picorv32 pd`.
- `report` → Q2 before/after table.
- **Gate**: `pd-shipped` slack deltas reproduce the committed
  anchors (gcd 0.008755 / picorv32 0.261224 ns median); picorv32
  `pd` improves toward ~0.145; jpeg/gcd guardrail per
  evidence.md — resolve winner per sweep.md rule before
  proceeding.

## Step 3 — flip commit (commit 2)

- `parasitics.rs`: `CALIBRATED = {wire_cap_scale: α*,
  coupling_kappa: κ*}` + doc-comment calibration pointer.
- `emit_placement_tree_probe.py`: `CALIBRATED` mirror → same
  values.
- `Cargo.toml`: `0.18.30 → 0.18.31`.
- Regenerate: `generate_placement_ours_spef.sh gcd` + `picorv32`;
  `generate_cts_ours.sh gcd` **only if** CTS moved (decide by
  running the CTS tests first).
- Verify lanes (`test-workspace`, `clippy`, `sta-regression`):
  classify every red per tests.md — golden caps go red until
  regenerated (expected), `*_PLACEMENT`/`*_CTS` re-pin to measured
  values only where exceeded, NEUTRAL tests must stay green.
- Fail-proof breaks + byte-determinism checks per tests.md.
- Docs in the same commit: shard entry + `docs/results.md` index,
  `docs/e3-sta.md`, `docs/status.md`, any re-pinned `Tol`
  comments.
- Commit: `fix: Recalibrate placement-parasitics caps to the
  refined-sweep optimum` (Conventional Commits, English,
  agent trailer; enumerate constants before→after, evidence
  summary, goldens/tols moved).

## Cross-cutting

- No topology/estimator/density/guide changes; `PlacementTreeKind`,
  `estimate_placement_parasitics_kind`, `PlacementDensity`,
  `NetWork`, probe `join`/`calibrate`/`report`/`sta` untouched.
- No committed census JSON edits; `runs/` artifacts stay
  gitignored.
- `never_auto` guards (`crates/`, `Cargo.toml`) mean the flip
  commit waits for human approval at the decision card — expected.
- If `sweep`'s argmin lands far from (1.04, 5.7e-5) or the
  guardrail forces a non-argmin ship, the shard must carry the
  justification — that is the acceptance's explicit escape hatch,
  not a failure.
