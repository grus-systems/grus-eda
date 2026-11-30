# e7-antenna: antenna-ratio checking in the DRC subset

Antenna is the one E6/E7 surface still outside every correctness
claim: `grus-eda` DRT *reports* antenna counts (OpenROAD
`check_antennas`: picorv32 106 net / 152 pin violations vs our
delegated 14/16 — different tools, different denominators) but
nothing in the E7 checker computes antenna ratios, and E6's
stage gate explicitly excludes antenna checks
(`docs/e6-drt.md`: "antenna checks are e2e scope").

## Scope

1. **Feasibility first.** Determine what antenna data the
   inputs actually carry: sky130 LEF `ANTENNAMODEL` /
   `DIFFUSION` entries, the routed DEF's pin/via geometry, and
   what OpenROAD `check_antennas` consumes (the committed
   `<d>.drt.ours.reference.json` / Magic antenna surfaces in
   `docs/e7-drc.md` are the comparison targets). If the LEF
   lacks usable antenna models, say so with evidence and scope
   down to what's computable (e.g., partial-antenna / charge-
   sharing proxies) — do not fabricate a model.
2. **Implement the check** at the level the data supports:
   per-net / per-pin antenna ratio accumulation over the routed
   DEF (wire area on each layer × antenna-model factor vs gate
   diffusion area at connected pins), violation listing in the
   `drc` report format, and a named residual for anything
   approximated.
3. **Compare honestly.** Against the OpenROAD antenna counts
   already recorded for gcd (0/0) and picorv32 (106/152) — our
   numbers will not match denominators-for-denominators; report
   both and name the semantic gap (which pins/nets we flag that
   OpenROAD doesn't and vice versa, if the join is possible).
4. **Wire into the gate where honest.** If the check is
   precise enough, add it to the E7 report surface; if it is
   approximate, it stays report-only with the approximation
   named — matching how `magic_only` rules are handled.

## Hard constraints

- No invented antenna models: every factor traces to LEF data
  or a documented approximation.
- `grus-eda drc` CLI/report schema extends additively — existing
  rule-id joins and goldens unchanged.
- Determinism and the existing 50-rule `lef_expressible` gate
  unaffected.

## Files

- `crates/grus-eda-core/src/drc/` (new antenna module or
  extension), `crates/grus-eda-core/src/readers/` (LEF antenna
  fields if unexposed)
- `crates/grus-eda-core/tests/` drc fixtures
- `docs/e7-drc.md`, `docs/results.md`, `docs/status.md` (E7 row)
