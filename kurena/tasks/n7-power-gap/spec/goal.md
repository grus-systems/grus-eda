# n7-power-gap: close the power-estimator total gap (N7 → E8)

N7 power estimation is implemented and group-accurate on the
microbenchmarks (~0.4–2% of OpenSTA `report_power`), but on real
designs the **total** diverges hard: `inst_feed_total_w` compares
our N7 feed at **−72.5% on gcd / −43.5% on picorv32** vs OpenSTA's
per-instance feed. Because the E8 IR-drop solve is linear in the
feed, this estimator gap is the **dominant term** in the E8
residual (mesh/solver axis already reproduces golden maps inside
~0.7 mV on the OpenSTA feed). Roadmap item 3 names this the
priority.

Named residuals already on record (`docs/status.md` N7 row,
`docs/results.md`): zero-wire-parasitics switching term,
state-weighted `when` leakage attribution, per-pin/per-net
annotation gap, unknown-net semantics, unmeasured override
precedence, OpenSTA/ours user-input accounting differences.

## Scope

1. **Decompose first.** Build the gap attribution table in
   `docs/results.md`: our total vs OpenSTA `report_power
   -instances` (or the committed per-instance feed path used by
   `generate_irdrop_ref.sh`) split by power group
   (internal/switching/leakage) and, where possible, by the
   named residuals above — which term carries the −43~72%?
   Switching-vs-internal-vs-leakage split per design; pin-level
   or instance-level top divergences if cheap. The
   `test_irdrop_reference_power_axis` decomposition is the
   existing instrument — extend or reuse it.
2. **Fix the largest contributor(s).** Attack in measured
   priority order. Each fix must move the number honestly —
   no tolerance widening. Candidates the residuals name:
   zero-wire switching (we have no parasitics in the power
   path — quantify what OpenSTA's switching term assumes),
   state-weighted `when` leakage, per-pin annotation
   propagation. One well-closed residual beats three half
   fixes — scope honestly if the gap needs multiple tickets.
3. **Re-measure end to end.** N7 totals vs OpenSTA on gcd +
   picorv32 (the `mb`/`mbw`/`mba` microbenchmarks must not
   regress — they are the tight-tolerance fixtures); the E8
   `irdrop.rs` gate numbers before/after (worst-drop deltas
   should shrink roughly with the feed gap); `inst_feed_total_w`
   delta recorded.
4. **Name what remains.** Whatever is still open goes into
   `docs/status.md` N7 residuals + `docs/results.md` with
   numbers — the goal is a *smaller, understood* gap, not a
   claimed closure.

## Hard constraints

- Microbenchmark tolerances (~0.4% total, ~2% groups) must not
  regress — they are the strict fixtures.
- No fabrication: every number in results.md comes from a run
  you actually executed; record contended-vs-clean timing
  honestly.
- VCD/SAIF/annotation input paths unchanged at the CLI
  contract level.

## Files

- `crates/grus-eda-core/src/power.rs`, `src/activity.rs`,
  `src/sta/` (power-relevant paths)
- `crates/grus-eda-core/tests/` power + irdrop fixtures
- `docs/results.md`, `docs/status.md` (N7 + E8 rows),
  `docs/roadmap.md` if item 3 status moves
