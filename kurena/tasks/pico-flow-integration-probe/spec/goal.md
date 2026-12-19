# pico-flow-integration-probe: measurement-only end-to-end flow composition at scale on sky130 picorv32

Measure whether the grus-eda flow composes end-to-end at real-design
scale: grus-eda placement → grus-eda CTS → grus-eda global-route guides →
OpenROAD detailed routing on sky130 picorv32 (10,205 cells, 1,597 clock
sinks — about 40× the gcd design the gf180mcuD series was measured on),
against a pure-OpenROAD reference chain, with both routed outputs scored
on the identical analysis surface. Every stage is individually proven on
this design (placement within 5% HPWL and legal, CTS depth 4 / 230
buffers / spread 38.3 ps vs reference 36.2 ps, DRT delegation with
antenna comparisons); composition — each stage consuming grus-eda's own
upstream output rather than reference artifacts — has never been measured
at scale anywhere. Measurement only: no production changes, no tuning, no
new claims beyond what the numbers say.

Public baseline facts:

- The gf180mcuD `flow_integration_probe` (committed
  `tests/designs/gf180mcu/flow_integration_probe.sh` +
  `flow_integration_probe_census.json`) is the structural template:
  chained stage captures, completion matrix, `first_blocking_class`,
  identical-analysis comparison. Reuse its architecture and capture
  discipline; do not modify the gf180 harness or census.
- Committed picorv32 artifacts: `picorv32.floorplan.def` (unplaced
  floorplan input), `picorv32.placed.def` (OpenROAD reference placement),
  `picorv32.cts.def` (TritonCTS post-CTS reference), `picorv32.cts.sdc`,
  `picorv32.guide` and the guide-readback SPEFs. The sky130 PDK lives in
  the pinned LibreLane container / ciel volume exactly as the existing
  harnesses consume it.
- The gf180 series' key measurement-design lesson: raw post-CTS output
  of the reference chain can fail detailed routing outright
  (`DRT-0073` on TritonCTS's dummy load), while the real ORFS flow inserts
  `detailed_placement` after CTS. This probe models the realistic flow:
  both chains get exactly one `detailed_placement` legalization step
  between CTS and routing, with per-chain displacement measured as
  evidence — a near-zero displacement on the ours leg is itself the
  legalization-free claim tested, not assumed.
- grus-eda CTS on sky130 needs no flag overrides — the defaults are the
  sky130 configuration. All prior picorv32 measurements used them.
- Runtime is a first-class question at this scale: grus-eda stage
  runtimes on a 10k-cell design have never been recorded in
  `docs/benchmarks.md`.

## Pre-registered questions

1. Does `grus-eda place` complete on `picorv32.floorplan.def` and what is
   its runtime and HPWL versus the committed reference placement surface?
2. Does `grus-eda cts` accept grus-eda's own picorv32 placement — the
   place→CTS composition — and what are its runtime, buffer census,
   depth, and spread?
3. Does `detailed_placement` on the grus-eda post-CTS DEF move anything
   (displacement census) — is the legalization-free claim true at scale?
4. Does grus-eda global routing complete on the post-CTS picorv32 design,
   and what does its guide census look like?
5. Does OpenROAD `read_guides` + `detailed_route` complete on the
   chain-ours design — exit, DRC violations, antenna violations,
   wirelength, via census, runtime?
6. Same for the reference chain (committed `picorv32.cts.def` →
   `detailed_placement` → `global_route` → `detailed_route`)?
7. On the identical post-route analysis surface: routed clock skew,
   WNS/TNS setup/hold for both chains, deltas, and the routed-vs-placement
   skew shift per chain.
8. `first_blocking_class` — none, or the first stage where either chain
   cannot continue, with verbatim evidence.

## Required measurement design

One driver `tests/designs/picorv32/flow_integration_probe.sh` plus a
Python compare/emit module, everything large under gitignored
`tests/designs/picorv32/runs/flow-integration-probe/`, one committed
census `tests/designs/picorv32/flow_integration_probe_census.json`.
Phases:

- **artifacts**: hash-pin the committed inputs (`picorv32.floorplan.def`,
  `picorv32.placed.def`, `picorv32.cts.def`, `picorv32.cts.sdc` — these
  are small committed files, not regenerable products) plus the sky130
  PDK files against recorded hashes. Missing committed inputs are a hard
  failure — never regenerate reference artifacts in this probe.
- **chain-ours**: host release-built grus-eda, each stage its own captured
  invocation with wall-time records: `place` on the floorplan DEF → `cts`
  on *that* output → then (one container step) `detailed_placement` on the
  post-CTS DEF with a displacement census + legalized DEF written → `grus-eda`
  global routing reading the *legalized* DEF producing the guide.
- **route-ours**: one OpenROAD container process — read the legalized
  chain-ours DEF, `read_guides` the chain-ours guide, `detailed_route
  -output_drc`, `check_antennas`, DRC census, `write_def` — marker-bracketed.
- **chain-ref**: one OpenROAD container process — read the committed
  `picorv32.cts.def`, `detailed_placement` with the same displacement
  census, `global_route -verbose -allow_congestion -guide_file` (the
  sky130 measuring-stick settings used by the existing sky130 harnesses),
  then the identical detailed_route/check_antennas/write_def tail.
- **analyze**: both routed DEFs through one identical analysis-only Tcl
  pair (differing only in DEF path): post-route parasitics surface →
  clock skew setup/hold → WNS/TNS → placement-surface metrics for the
  shift computation. Record the exact parasitics command.
- **compare/census**: degrade-not-fail parsing into
  `flow_integration_probe_census.json`: completion matrix for both chains,
  per-stage runtimes, HPWL comparison, CTS census comparison against the
  committed reference values, displacement censuses, DRC/antenna/via/
  wirelength censuses, skew and WNS/TNS comparisons with deltas, skew
  shift per chain, `first_blocking_class` with verbatim evidence, input
  provenance with hashes, versions. Never fabricate numeric agreement
  across a failed stage — missing sides are null with reasons.

## Required honesty rules

- Every number in the census traces to a committed-script capture; no
  hand-copied values. DEF UNITS come from the file being analyzed.
- Symmetric comparison only where both chains produced the quantity;
  single-sided quantities labeled.
- `docs/results/2026-12.md` gains the entry in the established format;
  `docs/results.md` index and `tests/designs/README.md` inventory updated.
- The runtime numbers go into `docs/benchmarks.md` in its established
  format if and only if they are measured in this probe's captures.

## Non-goals

- No production Rust changes, no `Cargo.toml`/`Cargo.lock` changes, no
  algorithm or parameter tuning.
- No modification of the gf180mcuD probe harnesses or any committed
  census/golden.
- No hold-time repair, no multi-corner, no aes/ibex/jpeg, no native
  grus-eda detailed routing claims — the E6 freeze/OpenROAD-delegation
  boundary stands as documented.

## Files

- `tests/designs/picorv32/flow_integration_probe.sh`
- `tests/designs/picorv32/emit_flow_integration_probe.py`
- `tests/designs/picorv32/flow_integration_probe_census.json`
- `docs/results/2026-12.md`
- `docs/results.md`
- `docs/benchmarks.md`
- `tests/designs/README.md`
