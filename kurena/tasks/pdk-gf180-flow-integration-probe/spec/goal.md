# pdk-gf180-flow-integration-probe: measurement-only end-to-end flow composition on gf180mcuD

Measure whether the individually-proven stages compose: run the maximal
grus-eda chain — grus-eda placement → grus-eda CTS → grus-eda global-route
guides → OpenROAD detailed routing — end to end on gf180mcuD gcd, against a
pure-OpenROAD reference chain, with both routed outputs scored on the
identical analysis surface. Every stage has passed in isolation
(placement -2.04% HPWL vs reference, CTS timing parity with clean
legality, DRT delegation -2.13% wirelength); what has never been measured
is composition — each prior probe fed stages with reference-tool inputs,
not with grus-eda's own upstream output. Measurement only: no production
changes, no tuning to make stages pass, no multi-PDK claims.

Public baseline facts:

- Prior probes are chained on reference inputs, not composed: the CTS
  probes consumed the OpenROAD reference placed DEF `gcd.ref.def`; the
  congestion and DRT-delegation probes consumed that same reference
  placement; all routed DEFs so far are from designs without any clock
  tree.
- Since v0.18.24 grus-eda writes IO pin shapes back (`def-pin-shapes`),
  so a grus-eda-placed DEF no longer loses port geometry through CTS and
  routing writebacks — this probe is the first consumer of that fix in
  composition.
- The committed harness pieces already exist and are the templates:
  `tests/designs/gf180mcu/placement_probe.sh` (canonical DEF + grus-eda
  place), `cts_probe.sh` / `cts_quality_probe.sh` (CTS + analysis
  surface), `drt_probe.sh` (OpenROAD detailed routing + check_antennas +
  DRC census, generic gf180 via parsing). Reuse their arithmetic and
  capture discipline; do not modify them.
- gf180mcuD layer/buffer facts are all recorded in the committed
  censuses: routing layers Metal2-Metal5 at adjustment 0.3, CTS flag
  surface as committed in `cts_quality_probe.sh` (clkbuf family +
  `--wire-layer Metal2` + `--dummy-cells` with the documented `inv_4`
  substitution).
- The reference chain pieces exist as committed artifacts: reference
  placed DEF (`placement_probe_census.json` hash-pinned) and TritonCTS
  post-CTS DEF (`cts_probe_census.json` hash-pinned). What does not exist
  yet anywhere: a routed post-CTS design — neither chain has ever been
  routed with a clock tree present.

## Pre-registered questions

1. Does `grus-eda cts` accept grus-eda's own placed DEF — composition of
   place→CTS without a reference-tool intermediate?
2. Does `grus-eda` global routing complete on the post-CTS design (more
   instances, more nets, a clock tree), and what do its guides look like
   versus the no-CTS congestion probe's?
3. Does OpenROAD `read_guides` + `detailed_route` complete on the
   grus-eda-chain design — exit, DRC violations, antenna violations,
   wirelength, via census?
4. Does the pure-OpenROAD reference chain (reference placement →
   TritonCTS-post-CTS DEF → `global_route` + `detailed_route`) complete
   on the same terms?
5. On the identical post-route analysis surface, what are routed clock
   skew, WNS/TNS (setup/hold), and how do they compare across chains —
   and how does the routed skew compare with the placement-parasitics
   skew the quality probe measured (-0.002251 ns ours / -0.002444 ns
   reference)?
6. `first_blocking_class` — none, or the first stage where the grus-eda
   chain cannot continue (place / cts / guide / drt_input / drt_run /
   analysis / output_parse), with verbatim evidence.

## Required measurement design

One driver `tests/designs/gf180mcu/flow_integration_probe.sh` plus a
Python compare/emit module, everything large under gitignored
`tests/designs/gf180mcu/runs/flow-integration-probe/`, one committed
census `tests/designs/gf180mcu/flow_integration_probe_census.json`.
Phases:

- **artifacts**: hash-pin the shared inputs (tt liberty, cell LEF, nom
  TLEF, final SDC, canonical unplaced DEF, reference placed DEF, TritonCTS
  post-CTS DEF) against the committed upstream censuses. On miss/mismatch
  regenerate exactly once through the committed upstream phases — never
  rewrite any upstream census. Record reused vs regenerated per input.
- **chain-ours**: host release-built grus-eda running, in order, each as
  its own captured invocation: `place` on the canonical DEF → `cts` with
  the committed gf180 flag surface on *that* output → global routing
  producing the guide file. Each stage's stdout/stderr/exit/report/DEF
  captured; a failure stops the chain and is evidence, not fixed.
- **route-ours**: one OpenROAD container process — read the chain-ours
  post-CTS DEF, `read_guides` the chain-ours guide, `detailed_route`,
  `check_antennas`, DRC census with the drt probe's generic via parsing,
  `write_def` — marker-bracketed.
- **chain-ref**: one OpenROAD container process — read the committed
  TritonCTS post-CTS DEF, `global_route` (Metal2-Metal5, adjustment 0.3,
  the congestion probe's exact settings) + `detailed_route` + the same
  census surface. Same markers, same capture shape.
- **analyze**: both routed DEFs through one identical analysis-only Tcl
  (differing only in the DEF path): read → post-route parasitics surface
  → clock skew setup/hold → WNS/TNS setup/hold → routed wirelength/via
  census if not already captured. Record the exact parasitics command in
  the census.
- **compare/census**: degrade-not-fail parsing into
  `flow_integration_probe_census.json`: per-stage completion matrix for
  both chains, DRC/antenna/via/wirelength censuses, skew and WNS/TNS
  comparisons, routed-vs-unrouted skew shift, guide census comparison,
  `first_blocking_class` with verbatim evidence, input provenance,
  runtimes, versions. Never fabricate numeric agreement across a failed
  stage — missing sides are null with reasons.

## Required honesty rules

- Every number in the census traces to a committed-script capture; no
  hand-copied values. DEF UNITS come from the file being analyzed.
- The comparison is symmetric only where both chains produced the
  quantity; single-sided quantities are labeled.
- `docs/results/2026-12.md` gains the entry in the established format.
- The reference chain's construction inputs are the committed artifacts;
  only routing and analysis are freshly run — no re-measurement of
  reference placement or reference CTS.

## Non-goals

- No production Rust changes, no `Cargo.toml`/`Cargo.lock` changes, no
  algorithm or parameter tuning — whatever breaks composition is the next
  ticket's input.
- No modification of the existing probe harnesses or their committed
  censuses.
- No hold-time repair, no timing-driven anything, no multi-corner, no
  picorv32 or larger designs, no native grus-eda detailed routing.

## Files

- `tests/designs/gf180mcu/flow_integration_probe.sh`
- `tests/designs/gf180mcu/emit_flow_integration_probe.py`
- `tests/designs/gf180mcu/flow_integration_probe_census.json`
- `docs/results/2026-12.md`
- `docs/results.md`
- `tests/designs/README.md`
