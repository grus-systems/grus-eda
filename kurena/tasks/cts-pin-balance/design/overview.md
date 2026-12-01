# cts-pin-balance — Overview

E5 follow-up: close the picorv32 clock-skew residual named by
`e5-cts-e2e` (`v0.5.1`). Our depth-balanced tree scores **70.563 ps**
spread vs the reference latency spread **36.209 ps** — a +34.35 ps gap
against the `max(25 ps, 25%)` criterion. The engine is exonerated
(ours-STA reproduces every reference clock-pin latency to ≤0.41 ps), so
the gap is tree-shape: depth balance equalizes buffer *count*, not
per-pin RC/load delay (`docs/e5-cts.md` §6).

Note on the acceptance arithmetic: the gate is
`|our_spread − ref_spread| <= max(25 ps, 25%·ref_spread)` = **25 ps**,
i.e. our spread must land in [11.2, 61.2] ps. The spec's "bound ≈
45.3 ps" is the stricter `1.25·ref` reading (36.209 × 1.25 = 45.26) —
treat 45.3 ps as the stretch target; either way the verdict is recorded
honestly, never by widening a bound.

## Work phases (per goal.md)

1. **Diagnose before fixing.** Decompose the +34.4 ps into wire-RC /
   buffer-delay / dummy-load contributions *with numbers* in
   `docs/results.md`, committed **before** the fix is chosen. The
   instrument is an exact per-pin replay of STA's propagated-clock
   arithmetic — not a new approximate model (`diagnosis.md`).
2. **Implement the balancing the diagnosis supports.** Default plan: a
   post-build latency-equalization pass inside `run_cts`
   (`balancing.md`). Dummy-load insertion happens **only if** the
   diagnosis shows it moves the skew number — otherwise the named
   residual stands and may be its own ticket.
3. **Measure against the gate.** picorv32 skew vs bound; gcd must not
   regress (2.150 vs 1.372 ps today); buffer census + HPWL proxy;
   per-endpoint STA residuals re-measured; floor constants
   (`PICORV32_CTS_SKEW_ABS_NS`, `CtsTol::PICORV32_CTS`) re-pinned only
   downward-with-lineage or held with a named residual.
4. **Honest residuals.** Whatever remains named in
   `docs/status.md`/`docs/results.md` with numbers.

## Key decisions

- **Exact replay, not a proxy model.** `propagate_clock`'s arrival at a
  clock pin is `seed + Σ_hops (wire_elmore·derate + cell_dmp·derate)` —
  every term reproducible from `pub` APIs (`NetRcTree::elmore_ns` /
  `pi_model`, `sta::dmp`, `sta::nldm`, `Sdc::derate`). The breakdown
  must reproduce `arrival_max[RISE]` per pin to ~1e-6 ns on both
  committed trees *before* any attribution is believed — a mismatched
  instrument is fixed, not rationalized (AGENTS.md §7.7).
- **Post-pass over construction change, by default.** The constructor's
  depth-balance invariant and byte-identical non-clock DEF contract
  stay; balancing runs after legalization on a `DesignDb` clone and is
  adopted only if the *estimated* spread improves — gcd is protected
  automatically (its ~2 ps spread yields no improving plan).
- **Corrections are conservative.** No cell-removal API exists, so
  every operator is chosen to be near-monotone: dummy caps only on
  below-target nets with estimated overshoot bounded; reparents only
  slow→fast with margin; adopt-best across passes bounds residual
  nonmonotonicity.
- **Determinism is contractual.** Fixed input ⇒ identical DEF: all
  iteration in sorted order (`BTreeMap`/sort by metric then `PinId`),
  no randomness, no `HashMap`-order dependence; the existing
  emit-twice and committed-`gcd.cts.ours.def` tests are the contract.
- **Version**: `0.17.1 → 0.17.2` **patch** rides the balancing commit
  (bug fix / internal improvement, no API break; the 0.x rule).

## Files

Implementation is expected to touch:

- `crates/grus-eda-core/src/cts/delay.rs` — **new**: the clock-path
  delay breakdown (`#[cfg(test)]` in the diagnosis commit, ungated when
  the balance pass lands)
- `crates/grus-eda-core/src/cts/mod.rs` — `mod delay;`, breakdown +
  decomposition tests in `#[cfg(test)] mod tests`
- `crates/grus-eda-core/src/cts/tree.rs` — balance pass inside
  `run_cts` (conditional on diagnosis), `dummy_loads` census,
  `CtsReport` doc updates
- `crates/grus-eda-core/src/sta/analysis.rs` — **contingent, 2 words**:
  `RD_SCALE` / `WIRE_SLEW_FACTOR` → `pub(crate)` so the breakdown
  cannot drift on magic constants (precedent: `run_sta_with_state`)
- `tests/designs/gcd/gcd.cts.ours.def`,
  `tests/designs/gcd/gcd.cts.ours.report.json` — regenerated via
  `generate_cts_ours.sh gcd` **only if** the gcd tree changes
  (adopt-if-better should leave it identical; verify, don't assume)
- `tests/designs/README.md` — artifact row update if gcd ours-DEF
  regenerates
- `Cargo.toml` — `0.17.1 → 0.17.2` in the balancing commit
- `docs/results.md` — diagnosis entry (before fix) + post-fix entry
- `docs/status.md` — E5 row verdicts + floor list
- `docs/e5-cts.md` — §2 mechanism (balance pass), §5 gaps
  (`dummy_loads` no longer unconditionally empty), version note
