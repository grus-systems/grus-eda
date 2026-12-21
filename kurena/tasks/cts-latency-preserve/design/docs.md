# cts-latency-preserve — Documentation checklist

## `docs/e5-cts.md`

Branch-dependent; in both branches the file gains the ticket's record.

**Branch P (production change)**:

- **§2.5 Buffer sizing** — update to the shipped rule: if Shape T, the
  new threshold values + which level each gates + calibration pointer;
  if Shape W, the new severity dimension (formula, units, statistic
  choice and why it beat tau), the per-level gate dispatch, and the
  measured outcome paragraph (what the factorial showed: which level
  carried the jpeg win, which carried picorv32's latency cost). Keep
  the mixed-leaf-strength warning — it remains true and load-bearing.
- **§2.8** — cross-check the strength-order paragraph still reads
  correctly under the new mix (e.g., leaf `clkbuf_8` + trunk
  `clkbuf_16` mixes give §2.8 real retarget work again — say what was
  measured).
- **§2.9** — cross-check `outputCap` description: child-buffer input
  caps now differ per level mix; dummy planning interacts — state the
  measured dummy counts.
- **§2.10** — behavior note only if the rule's semantics changed in a
  way a flag user would notice (no new flags either way).
- **§3 report schema** — `tree_buffers` row: update the mix description
  if interior strength is no longer uniform `clkbuf_16`.
- **§4 tests** — add new test rows.
- **§5 gaps** — update the level-shift bullet and dummy thinness bullet
  with the new measured numbers.
- **§6 e2e table** — re-measured gcd/picorv32 values; floor lineage
  sentence extended.
- Header/version note per file convention.

**Branch N (negative result)**:

- **§2.5** — append a short "insertion-latency cost" paragraph: the
  +21/+25 ps decomposition by level, the mechanism (input
  `rise_capacitance` 7.894 vs 4.157 fF compounding per level), and the
  pointer to the results entry. The shipped-rule description itself
  stays — v0.18.27 remains the code.
- **§5 gaps** — the level-shift bullet gains the measured tradeoff
  sentence (uniform strong drive bought ~11 ps of level shift at the
  measured latency cost; no level-uniform geometry gate separated the
  two designs — see results entry).
- **§6** — criterion-2 row note only if the latency numbers moved the
  written comparison (they did not — no code change; state that the
  e2e surface is untouched).

## `docs/results/2026-12.md` + `docs/results.md`

One dated entry either way, containing (acceptance-mandated):

- The experiment table for spec questions 1–3: per-(leg, design)
  stdev, slope, lat_min, lat_max, spread, wcs, inserted count, buffer
  mix — including every negative leg and every skipped leg with reason.
- Phase-A separability tables (per-level feature histograms; the
  threshold/wirelength candidate evaluation).
- Q1 latency decomposition by level (factorial `lat_min` deltas +
  per-level arrival attribution).
- Q2 threshold-scan / wirelength-gate evidence on both jpeg and
  picorv32.
- Q3 leaf-only vs trunk-only vs both latency cost and jpeg-win
  attribution.
- Q4 net assessment + the dominance decision and its rationale.
- V0 reproduction record (fresh v0.18.27 numbers vs the recorded
  entry), ref-leg determinism note, per-phase runtimes, what was not
  run (census phase, harness edits, other designs/PDKs), verify-lane
  summary, fail-proof record pointer.
- Branch P only: golden regen record + floor re-pin lineage +
  determinism SHA-256s.

`docs/results.md`: month count via `rg -c "^#{2,3} 2026-"
docs/results/2026-12.md`, prepend the latest-entry line — same commit.

## `docs/status.md`

- E5 row: update only if the measured outcome changes a verdict or
  named residual (PARTIAL likely stays; say what moved — e.g., the
  latency-cost side of the drive-strength tradeoff is now measured).
- Follow-up #4 ("E5 latency level"): record what this ticket measured —
  the remaining level shift now has its latency-cost explanation on
  record, and whether any operator remains (uniform level padding is
  still a different operator; note if the experiment ruled out
  strength-selective refinement).

## `tests/designs/README.md`

- `gcd.cts.ours.def` row counts — update **iff** the golden
  regenerated (Branch P only, and only if `git diff` showed a change).
- No other rows: probe harnesses, emitters, Tcl recipes, and census
  JSONs are untouched by acceptance.

## Explicitly not touched

- `tests/designs/jpeg/cts_probe.sh`, `cts_variance_probe.sh`,
  `emit_cts_{,variance_}probe.py`, `cts_*_probe_ref*.tcl` — committed
  harnesses, run as-is.
- `tests/designs/jpeg/cts_probe_census.json`,
  `cts_variance_probe_census.json` — historical records; the `census`
  phase is never invoked.
- `tests/designs/{jpeg,picorv32}/runs/` — gitignored experiment
  evidence; nothing under `runs/` is committed.
- `.kurena/` — spec/design artifacts only; no hand edits.
- `Cargo.toml` version — Branch N only (docs carry no functional
  change).
