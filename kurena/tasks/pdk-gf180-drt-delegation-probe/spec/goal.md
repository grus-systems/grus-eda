# pdk-gf180-drt-delegation-probe: measurement-only gf180mcuD detailed-routing delegation probe

Measure how far the OpenROAD detailed-routing delegation path gets on the
public gf180mcuD gcd when driven by the grus-eda global-route guide. This is
the next bounded step after `pdk-gf180-congestion-probe`: the guide exists,
overlaps the OpenROAD reference at 0.949 box-weighted, and is accepted by
`read_guides`. The untested unknown is what happens when OpenROAD
`detailed_route` actually consumes it on gf180mcuD layer geometry. It is
measurement only: do not implement production PDK abstraction, do not patch
production Rust to make the probe pass, do not implement native grus-eda
detailed routing, and do not claim gf180mcu or multi-PDK support.

Public baseline facts:

- The routing input is the placement probe's clean OpenROAD reference placed
  DEF `runs/placement-probe/ref/gcd.ref.def` (81,621 bytes, sha256
  `04772711e3caeaf74fd54d678d353c266ac33ad56632b979e07ec8ebd9ebbf3e` in the
  committed `placement_probe_census.json`).
- The delegated-guide input is the congestion probe's grus-eda guide
  `runs/congestion-probe/probe/gcd.ours.guide` (75,972 bytes, sha256
  `2998747f0bb8c785c35e69418f89ac680ddaa27769aed9bb0bce2481e9eb1b76` in the
  committed `congestion_probe_census.json`), emitted by `grus-eda route
  --layer-adjust 0.3 --guide-out` on that same DEF: 291 nets, 2,145 boxes.
- The congestion probe's OpenROAD reference condition is
  `set_routing_layers -signal Metal2-Metal5` plus
  `set_global_routing_layer_adjustment Metal2-Metal5 0.3` (LibreLane's
  gf180mcuD `GRT_ADJUSTMENT: 0.3`). Both probe variants in this ticket must
  use the identical routing setup so the delta means guide provenance, not
  routing configuration.
- gf180mcuD routing layers are capitalized `Metal1` through `Metal5`;
  `Metal1` carries the pin-access/local-interconnect role and is not in the
  signal routing window. Via definition names and cut-layer names in the
  gf180 tech LEF differ from sky130 — parse them generically from the tech
  LEF `VIA` blocks, never hardcode sky130 names.
- The committed sky130 harness `tests/designs/generate_drt_ref.sh` is the
  structural template: two clean-state OpenROAD processes (baseline
  `global_route` + `detailed_route`, delegated `read_guides` +
  `detailed_route`), both ending with `check_antennas` + `write_def`, with a
  stdlib-only step-C metrics assembly. Reuse its arithmetic; do not weaken or
  rewrite the sky130 harness itself.
- The sky130 gcd measuring-stick outcome (committed
  `tests/designs/gcd/gcd.drt.reference.json`): both variants finished with 0
  DRC violations and 0 antenna violations; delegated wirelength was -1.76%
  vs baseline, total via count +10, delegated total runtime 29.8 s vs
  baseline 23.7 s. These are measuring sticks only, not pass/fail gates.
- The LibreLane gf180mcuD scoping flow already ran OpenROAD detailed routing
  end-to-end inside the pinned container on its own placement, so the tool
  side is known to execute; this probe measures the delegation path on the
  placement probe's DEF, not whether `detailed_route` exists.

## Pre-registered questions

1. Can both direct inputs (`runs/placement-probe/ref/gcd.ref.def` and
   `runs/congestion-probe/probe/gcd.ours.guide`) be reused with the committed
   census hashes, or regenerated exactly once through the committed probe
   phases without rewriting any committed census?
2. Does the baseline variant — OpenROAD `global_route` with the congestion
   probe's exact reference setup, then `detailed_route`, `check_antennas`,
   `write_def` — complete in the pinned container on this DEF? Record exit
   code, per-phase runtime, DRC violation count, antenna violation counts,
   routed-DEF wirelength, via counts per cut layer, warning/error code
   census, and output hashes.
3. Does the delegated variant — identical prelude, `read_guides` on the
   grus-eda guide, then the same `detailed_route`, `check_antennas`,
   `write_def` — complete? Record the same fields plus `read_guides`-time
   warnings and errors (including any `EST-0026`-class pin-access or
   guide-coverage complaints surfaced at DRT time).
4. Do the two routed DEFs differ in ways consistent with the sky130
   measuring sticks: DRC violation delta, antenna violation delta, total
   wirelength signed/percent delta, per-cut-layer and total via count
   deltas, and runtime ratio? Treat mismatches as measurements; do not tune
   flags or production code in this ticket.
5. How many signal nets in each routed DEF are fully routed vs present, and
   does either variant leave unrouted or partially routed nets?
6. What is the first blocking compatibility class, if any: artifact
   acquisition, container handoff, baseline global-route, baseline
   detailed-route, delegated read-guides, delegated detailed-route, antenna
   check, output-parse, comparison impossibility, or none?

## Required probe shape

- Add a committed `tests/designs/gf180mcu/drt_probe.sh` phase harness and
  `tests/designs/gf180mcu/emit_drt_probe.py` emitter. The Python side must
  be stdlib-only. It may copy or import small helpers from the committed
  gf180 probe harnesses and adapt the sky130 `generate_drt_ref.sh` step-C
  arithmetic, but do not weaken or rewrite existing probe behavior.
- Inputs must be pinned before use against the committed censuses: the tt
  Liberty, cell LEF, tech LEF, final SDC (against the scoping census),
  `runs/placement-probe/ref/gcd.ref.def` (against the placement census), and
  `runs/congestion-probe/probe/gcd.ours.guide` (against the congestion
  census). Record present/missing, bytes, sha256, expected bytes/sha256, and
  match for every input.
- If the guide or the DEF is missing or mismatched, run the committed
  `congestion_probe.sh artifacts` phase once and then `congestion_probe.sh
  probe` once (the congestion artifacts phase itself cascades into the
  placement probe regeneration exactly as committed). Never run any `census`
  phase of any probe to rewrite a committed census. Re-hash afterward and
  record whether each input was reused or regenerated. If still missing or
  mismatched, classify artifact acquisition as the blocker rather than
  measuring a substituted input.
- All generated outputs stay under gitignored
  `tests/designs/gf180mcu/runs/drt-probe/`. Invalidate the relevant outputs
  before each regeneration or container handoff so a failed handoff cannot
  be compared against stale captures. A rerun of one variant must invalidate
  that variant's downstream captures including the comparison.
- Both variants run inside the pinned `ghcr.io/librelane/librelane:3.0.16`
  container as separate clean-state OpenROAD processes on the exact same
  input DEF:
  - common prelude: read the pinned tech LEF and cell LEF, read the
    reference placed DEF, read the final SDC, `set_routing_layers -signal
    Metal2-Metal5`, `set_global_routing_layer_adjustment Metal2-Metal5 0.3`;
  - command-surface probes (`DRT-SURFACE`-style markers for route/antenna/
    guide commands) and a pre-routing bare `check_antennas` catch probe,
    mirroring the sky130 harness;
  - baseline: `global_route -verbose -allow_congestion -guide_file <scratch
    baseline guide>`;
  - delegated: `read_guides <gcd.ours.guide>`;
  - both then: `detailed_route -output_drc <scratch drc report> -verbose 0`,
    `check_antennas -report_file <scratch antenna report>`,
    `write_def <scratch routed def>`, with `DRT-TIME`-style millisecond
    markers per phase;
  - record command, exit code, runtime, full log, OpenROAD version, and all
    output hashes.
- The metrics assembly must be script-emitted with no hand-written numbers:
  per variant the DRC violation count (the committed sky130 non-blank-lines
  convention, empty report = 0), antenna net/pin violation counts from the
  report plus the ANT log grammar, routed-DEF total wirelength in microns
  using the committed sky130 golden arithmetic (Manhattan point-chain parse
  over NETS, `*` axis-repeat across NEW breaks, wire-extension grammar
  surprise aborts), per-via-name counts mapped to cut layers parsed from the
  gf180 tech LEF `VIA` blocks, via count total, signal nets routed vs
  present, routed-DEF bytes/sha256, per-phase seconds, and the warning/error
  code census.
- The comparison reports delegated-minus-baseline signed deltas for DRC
  violations, antenna violations, wirelength (absolute microns and percent),
  total vias and per-cut-layer vias, plus the runtime ratio; if either
  variant failed before producing a parseable routed DEF, the census says
  comparison was impossible and classifies the blocker instead of implying
  agreement or disagreement.
- `first_blocking_class` is exactly one of: `artifact_acquisition`,
  `container_handoff`, `baseline_global_route`, `baseline_detailed_route`,
  `delegated_read_guides`, `delegated_detailed_route`, `antenna_check`,
  `output_parse`, `comparison_impossible`, `none` — with supporting
  evidence. A quality gap (nonzero DRC, wirelength regression, missing-pin
  routes) is recorded data, not a tool/environment blocker.
- Emit a compact committed `tests/designs/gf180mcu/drt_probe_census.json`
  (well under 1 MB) covering environment, input pinning, reuse/regeneration
  decisions, per-variant summaries, the comparison table,
  `first_blocking_class`, up to 20 warning/error excerpts, and explicit
  `not_run` entries for everything this ticket does not measure.
- Append one dated entry to `docs/results/2026-12.md` and one index line to
  `docs/results.md` recording what ran, the headline numbers, the comparison
  deltas, and the blocking class. Update the gf180mcu scope statement in
  `tests/designs/README.md` in the same style as the congestion-probe entry.

## Non-goals

- No production Rust, `Cargo.toml`, `Cargo.lock`, or CI configuration
  changes.
- No native grus-eda detailed routing implementation or measurement.
- No STA/parasitics comparison on the routed DEFs, no antenna repair, no
  CTS, no IR-drop, no multi-corner, no picorv32 scaling.
- No fixing of grus-eda guide quality issues (the 17 `EST-0026`
  missing-pin routes are input data here, recorded but not repaired).
- No gf180mcu (other variants), sg13g2, or multi-PDK support claims.

## Files

- `tests/designs/gf180mcu/drt_probe.sh`
- `tests/designs/gf180mcu/emit_drt_probe.py`
- `tests/designs/gf180mcu/drt_probe_census.json`
- `docs/results/2026-12.md`
- `docs/results.md`
- `tests/designs/README.md`

## Verify

- test-workspace
- clippy
