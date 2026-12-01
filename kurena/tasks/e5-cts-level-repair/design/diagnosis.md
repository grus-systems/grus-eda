# e5-cts-level-repair — Diagnosis (test-only commit 1)

Before choosing repair operators, measure *what criterion-3 field
diffs are actually made of*. Two questions, both answerable from
committed artifacts + the existing STA scoring path:

## Q1 — Level vs shape of the per-pin clock delta

The decomposition already joins ours/ref per-pin arrivals. Extend
its printout (or add a sibling test) to report the distribution of
`Δ(p) = arrival_ours(p) − arrival_ref(p)` over shared clock pins:

- `mean Δ` — the level (expected ≈ −36 ps: ours lower).
- `p5 / p50 / p95`, `min / max` — the shape residual after the mean
  is removed (`Δ(p) − mean`).

This quantifies how much of the 68 ps worst-pin diff is uniform
level vs per-pin shape. It also gives the *shape floor*: after any
level repair, per-pin diffs can only shrink to ~`shape` magnitude —
the irreducible part without matching ref topology.

## Q2 — Clock-map exposure of criterion-3 endpoint fields

For each endpoint field diff in `StaScore`/`EP_FIELDS` (8 fields),
the question is whether the diff is *explained* by clock-pin
arrival deltas or by data-path/slew residuals. For the worst-K
fields (all of `max_slack`/`min_slack`, top `min_req`/`max_req`,
`tns_max` contributors):

- **Capture side**: the endpoint's own cell clock pin — find it via
  the cell's pin that appears in `delays.per_pin` as a reached
  clock sink (pin dir input, non-driver, on a `clknet`/`clk` net).
- **Launch side**: trace the endpoint pin's net driver → driver
  cell → that cell's clock pin (same lookup). Output-port endpoints
  have no capture clock — fully level-exposed on the launch side.
- **Report**: endpoint, field, field diff (ours − ref),
  `Δarr_capture`, `Δarr_launch`, and
  `residual = field_diff − (Δarr_capture − Δarr_launch)` (sign per
  STA slack convention; the test prints both raw terms so the
  reader can check the algebra rather than trusting a formula).

Interpretation guide (written into `docs/results.md` with the
numbers, not asserted a priori):

- If `|residual|` dominates the worst slack fields → the residual
  is slew/data-path, not clock map; dummy-load repair has bounded
  leverage and the honest outcome is "clock fields improved,
  endpoint fields partially".
- If `(Δcap − Δlaunch)` dominates → per-pin *shape* (not just
  level) drives criterion-3; equalization that reshapes our delay
  map toward ref's sibling-equalized structure has real leverage.
- `min_req`/`min_arr` fields are level-exposed almost by
  definition (arrival = clock arrival + data delay; data delay is
  engine-side and already exonerated) — expect the gcd ~9.5 ps
  `min_req` cluster and picorv32 `min_arr` diffs to shrink roughly
  by the level actually repaired.

## Instrument reuse

- `clock_pin_delays` (delay.rs) — already ungated production code,
  exact replay of `propagate_clock` RISE walk; per-pin
  `arrival/wire/cell/slew` decomposition.
- `collect_diffs`, `StaScore`, `EP_FIELDS`, `print_axis`,
  `cts_decomposition` in `cts/mod.rs` `#[cfg(test)]` — the join
  infrastructure exists; this commit extends printout, adds the
  launch/capture pin tracer (~60–100 lines of test code), and writes
  the numbers to `docs/results.md`.
- The `_1145x` reset-launched axis stays named-out-of-scope; the
  diagnostic prints it as its own line so the exclusion is visible.

## What this commit must NOT do

- No `src/` changes outside `#[cfg(test)]`.
- No floor/tolerance changes — floors move only in the
  implementation commit, downward-with-lineage.
- No claims: the results.md entry records measurements and the
  interpretation guide above; the operator choice happens in
  `repair.md`'s implementation commit.
