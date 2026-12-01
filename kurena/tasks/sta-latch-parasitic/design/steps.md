# sta-latch-parasitic — Steps (revision 2)

The fixture/golden/scripts are committed; this revision is test +
engine-detail + docs work. Order matters: the `eval_setup` item can
move endpoint values, so it goes first and the subset lists are
derived from the post-fix state. Commit boundaries follow kurena
one-ticket-one-commit; the implementer commits.

## Step 1 — `eval_setup` min-extreme slew pairing (api.md §4)

- Implement the fix-or-name in `collect_endpoints` (~line 7317): pass
  the constraint time (or slew pair) into `eval_setup`; the
  `arrival_min` latch call uses `s.slew_min[pol]` +
  `clk_state.slew_min[edge]`, the `arrival_max` call unchanged.
- Re-run the fixture both modes (debug CLI is enough for iteration;
  commands in api.md §5) and diff `report.endpoints` vs the pre-change
  `/tmp/lp_*.json` captures — record per-endpoint min-side deltas.
- Keep iff: no §3-list pin regresses beyond GATE_TOL AND
  `cargo test -p grus-eda-core --lib sta::` stays green. Otherwise
  revert and prep the "name precisely" paragraph for results.md.
- If kept: this is a functional change — check whether
  `[workspace.package]` needs the patch bump (it is already 0.17.2 for
  this ticket; same-ticket revisions do not re-bump — record the
  decision in the commit message).

## Step 2 — Re-measure + docstring/count/delta corrections

- With the final engine state, regenerate `/tmp/lp_zero.json` +
  `/tmp/lp_spef.json`; recompute the STRICT-tolerance agreement sets
  (the api.md §3 lists) and the strict-test `failures` counts.
- `analysis.rs` test docstrings (~13291-13340): 14 -> 13 latches;
  residual named per api.md §1 (per-launch-event arrival state,
  follow-up ticket); spef coupling "~0.3 ns" -> +1.227 ours /
  +0.624 OpenSTA; updated `failures` counts if moved.
- `test_sta_edge_latch_parasitic_icg_latches_spef`: add the
  `recognized_check_arcs == {Clear:3, Preset:1, MinPulseWidth:3}`
  assert inside the per-mode loop (api.md §2).

## Step 3 — Golden-subset gate test

- Add `test_sta_edge_latch_parasitic_golden_subset` per api.md §3:
  pin-set equality + FULL/MAX_ONLY field asserts at GATE_TOL, both
  modes; lists taken from the step-2 measurement.
- Prove it fails (api.md §3.4): rename `u_icg` in the DEF, watch the
  pin-set assert go red, restore; note the run in the commit message.

## Step 4 — Measurement records + docs

- Release-build timing run (api.md §5 command, both modes): wall ms +
  `sta.eval.walk` count into `docs/results.md`.
- `docs/results.md` 2026-12-01 `latch_parasitic` entry — extend in
  place (same date/ticket):
  - 14 -> 13 latches;
  - coupling deltas corrected to +1.227 ours / +0.624 OpenSTA;
  - `recognized_check_arcs` named;
  - wall time + `sta.eval.walk` x1 (no latch-D re-convergence
    iteration — borrowing is inline in the levelized walk);
  - period 3.4 ns + latch-D census (5 saturated / 2 past cap / 6
    positive, both modes);
  - eval_setup outcome (kept-with-deltas or named residual);
  - subset-gate description + the lists' provenance;
  - refreshed strict `failures` counts.
- `tests/designs/README.md` `sta_edge` bullet: 14 -> 13 latches;
  mention the active golden-subset gate alongside the ignored strict
  tests.
- `docs/e3-sta.md` "Not scheduled" bullet: 14 -> 13 latches; add the
  subset gate to the coverage sentence.

## Step 5 — Verify

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
- Rerun `tests/designs/sta_edge/latch_parasitic/generate_ref.sh`
  end-to-end -> `git diff --exit-code` on the fixture dir (golden is
  OpenSTA output; engine changes must not move it — a diff here means
  the container/tooling drifted, investigate before committing).
- `git status` clean except the intended files; no `git add -A`.
