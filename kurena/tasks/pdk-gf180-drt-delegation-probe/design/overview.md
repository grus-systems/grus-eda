# pdk-gf180-drt-delegation-probe — Overview

Measurement-only probe: how far does the OpenROAD detailed-routing
delegation path get on the public gf180mcuD `gcd` when driven by the
grus-eda global-route guide? This is the next bounded step after
`pdk-gf180-congestion-probe`: the guide exists
(`runs/congestion-probe/probe/gcd.ours.guide`, 291 nets / 2,145 boxes,
box-weighted overlap 0.948536 vs the OpenROAD reference guide) and is
accepted by `read_guides`. The untested unknown is what happens when
OpenROAD `detailed_route` actually consumes it on gf180mcuD layer
geometry. It is measurement only: **no production Rust changes, no PDK
abstraction, no native grus-eda detailed routing, no STA on routed
output, no gf180mcu/sg13g2/multi-PDK support claim**. The sky130
`generate_drt_ref.sh` measuring sticks (both variants 0 DRC / 0
antenna, delegated wirelength −1.76 %, total via count +10, delegated
runtime 29.8 s vs baseline 23.7 s on gcd) are measuring sticks only —
a miss is a recorded finding, not a bug to fix here.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Can the two direct inputs (`runs/placement-probe/ref/gcd.ref.def`, `runs/congestion-probe/probe/gcd.ours.guide`) be reused with the committed census hashes, or regenerated exactly once through the committed probe phases without rewriting any committed census? | `inputs.artifacts` — per-file match records, `direct_inputs[].decision` (`reused`/`regenerated`/`unavailable`/`mismatch`), `congestion_rerun` exits/runtimes |
| Q2 | Does the baseline variant — `global_route -verbose -allow_congestion -guide_file` then `detailed_route`, `check_antennas`, `write_def` — complete in the pinned container on this DEF? | `variants.baseline` — command/exit/runtime/log/version, per-phase seconds, DRC count, antenna counts, wirelength, per-cut-layer + total vias, nets routed vs present, output hashes, warning/error census, surface+probe records |
| Q3 | Does the delegated variant — identical prelude, `read_guides` on the pinned grus-eda guide, then the same tail — complete? Same fields plus `read_guides`-time vs `detailed_route`-time warning split. | `variants.delegated` — same shape plus `phase_warnings` buckets |
| Q4 | Do the routed DEFs differ consistently with the sky130 measuring sticks? | `comparison` — delegated−baseline signed deltas for DRC, antenna, wirelength (µm + %), per-cut-layer + total vias, runtime ratio; `possible:false`+`blocker` when either routed DEF is missing/unparseable |
| Q5 | How many signal nets are fully routed vs present per variant; does either leave unrouted nets? | `variants.*.signal_nets.{in_def, routed}` |
| Q6 | First blocking compatibility class, if any. | `first_blocking_class` — one of the 10 pre-registered categories or `none`, with basis |

## Verified starting facts (planning-stage inspection, 2026-12-17)

- The placement census pins `runs/placement-probe/ref/gcd.ref.def`:
  81,621 B, sha256
  `04772711e3caeaf74fd54d678d353c266ac33ad56632b979e07ec8ebd9ebbf3e`
  (`placement_probe_census.json` → `reference.def_bytes`/
  `def_sha256`). The congestion census pins
  `runs/congestion-probe/probe/gcd.ours.guide`: 75,972 B, sha256
  `2998747f0bb8c785c35e69418f89ac680ddaa27769aed9bb0bce2481e9eb1b76`
  (`congestion_probe_census.json` → `grus_eda.route.out_guide`,
  duplicated under `comparison.guide_comparison.guides.ours`).
  PDK files + final SDC pin against `census.json` (scoping) exactly
  as the congestion probe does. **This worktree's `runs/` holds
  only `probe/` and `reader-probe/`** — `runs/placement-probe/`
  and `runs/congestion-probe/` are absent, so both direct inputs
  are currently missing and the first `artifacts` pass is
  expected to exercise the full committed regeneration cascade
  (`congestion_probe.sh artifacts` → its own cascade
  `placement_probe.sh artifacts`+`ref` → possibly `probe.sh
  env`+`flow`, then `congestion_probe.sh probe`). That is the
  designed path — `congestion_rerun` records it.
- PDK root `$PDK_ROOT/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD`
  (`PDK_ROOT` default `~/.ciel`); container path `/pdk/...` in
  `ghcr.io/librelane/librelane:3.0.16` (same image/OpenROAD build
  `dcf36133…` as every prior gf180mcu probe).
- gf180mcuD tech LEF (`…__nom.tlef`, 33,043 B) routing layers are
  capitalized `Metal1`–`Metal5`; `Metal1` carries pin access and is
  **not** in the signal window. Signal band is exactly
  `set_routing_layers -signal Metal2-Metal5` +
  `set_global_routing_layer_adjustment Metal2-Metal5 0.3` (the
  congestion probe's verified reference setup; LibreLane gf180mcuD
  `GRT_ADJUSTMENT: 0.3`). No `-clock` clause — gf180 has no
  separate clock layer set here.
- **Via grammar differs from sky130 in a way that breaks a naive
  port**: the gf180 `__nom.tlef` writes ` VIA Via1_HH  DEFAULT` and
  ` END Via1_HH` **indented** (verified at planning time, lines
  334–440+). sky130's step-C regex `^VIA (\S+)` / `^END \1` anchored
  at column 0 matches nothing here. The via→cut-layer parser must
  allow leading whitespace (`^\s*VIA\s+(\S+)` … `^\s*END\s+\1`).
  Cut layers are `Via1`–`Via4`; via-def names look like `Via1_HH`,
  `Via1_HV`, `Via1_2CUT_H`, `Via1_2X2_0_60_10_60_H_H`, plus
  `VIARULE ViaN_GEN_*` generate rules. First `LAYER` inside each
  `VIA` block is the cut layer (`Via1`/`Via2`/…), then Metal1, then
  the next Metal — same 3-layer shape as sky130.
- The committed sky130 harness `tests/designs/generate_drt_ref.sh`
  is the structural template: two clean-state OpenROAD processes
  (baseline `global_route -guide_file` + `detailed_route`,
  delegated `read_guides` + `detailed_route`), both ending
  `check_antennas -report_file` + `write_def`, with a stdlib step-C
  metrics assembly (`kurena/tasks/e6-drt-ref/design/golden.md` is
  the arithmetic spec). This probe **adapts** that arithmetic into
  `emit_drt_probe.py`; it does not weaken or rewrite the sky130
  harness or any existing gf180mcu probe.
- sky130 measuring sticks (`tests/designs/gcd/gcd.drt.reference.json`):
  baseline 0 DRC / 0 antenna / 6,154.505 µm / 1,797 vias / 23.655 s;
  delegated 0 / 0 / 6,046.305 µm (−1.7581 %) / 1,807 vias (+10) /
  29.824 s. Via keys in that golden are via-def names mapped through
  `via_names_meaning` (name → cut layer from the PDK LEF `VIA`
  blocks) — this probe reports **true per-cut-layer** aggregation
  (see `comparison.md`) because the spec asks for per-cut-layer
  counts and gf180 cut names differ.
- The delegated leg's known input defect is data, not a blocker:
  the congestion probe recorded **17 `EST-0026` missing-route
  warnings** on `gcd.ours.guide` at `estimate_parasitics` time —
  guide nets lacking pin routes. `read_guides`-time and
  `detailed_route`-time complaints of that class are counted and
  excerpted, never repaired.
- `tests/designs/gf180mcu/runs/` is gitignored (root `.gitignore`
  line 15) — `runs/drt-probe/` needs no new ignore rule. Routed
  DEFs, DRC/antenna reports, guides, Tcl, and logs never leave
  `runs/`; the committed census carries metrics, hashes, and ≤20
  short excerpts only.

## What runs vs what does not

**Runs** (see `harness.md`/`reference.md`/`comparison.md` for detail):

1. `artifacts` (host) — pin 6 inputs (3 PDK files + final SDC +
   `gcd.ref.def` + `gcd.ours.guide`) against three committed
   censuses; on any miss/mismatch run the committed
   `congestion_probe.sh artifacts` then `congestion_probe.sh probe`
   **exactly once each** (the congestion artifacts phase itself
   cascades `placement_probe.sh artifacts`+`ref` → `probe.sh
   env`+`flow` as committed), re-hash, record
   `reused`/`regenerated`/`mismatch` per input. Never any probe's
   `census` phase.
2. `baseline` (pinned container, own re-exec) — one clean-state
   OpenROAD process: pinned tlef + cell lef + `gcd.ref.def` + final
   SDC, `set_routing_layers -signal Metal2-Metal5`,
   `set_global_routing_layer_adjustment Metal2-Metal5 0.3`,
   command-surface + bare `check_antennas` probes, then
   `global_route -verbose -allow_congestion -guide_file
   <scratch>`, `detailed_route -output_drc <rpt> -verbose 0`,
   `check_antennas -report_file <rpt>`, `write_def <routed def>`.
3. `delegated` (pinned container, own re-exec) — identical prelude
   and probes; `read_guides <gcd.ours.guide>` replaces
   `global_route`; same `detailed_route`/`check_antennas`/`write_def`
   tail.
4. `compare` (host; `comparison` accepted as alias) —
   `emit_drt_probe.py compare` parses both
   variant logs/reports/routed DEFs and writes
   `runs/drt-probe/compare/comparison.json` (per-variant metrics +
   delegated−baseline deltas or classified impossibility).
5. `census` (host) — `emit_drt_probe.py census` writes the compact
   committed `drt_probe_census.json`.

**Explicitly not run** (must appear in `not_run` and the results
entry): STA of any kind on routed output, antenna repair, CTS,
IR-drop, multi-corner, picorv32 scaling, native grus-eda detailed
routing or its measurement, production Rust/`Cargo.toml`/
`Cargo.lock`/CI changes, multi-PDK abstraction, any
gf180mcu/sg13g2/multi-PDK support claim, PDK data or large
artifacts committed (routed DEFs never committed), modification of
the sky130 `generate_drt_ref.sh` or any existing gf180mcu probe,
guide-quality repair (the 17 EST-0026 routes are input data),
flag/setup overrides beyond the spec-fixed prelude, OpenSTA.

## Files

- `tests/designs/gf180mcu/drt_probe.sh` — committed phase harness
  (`all|artifacts|baseline|delegated|compare|census`)
- `tests/designs/gf180mcu/emit_drt_probe.py` — path resolution,
  input pinning, compare/census emission, ported step-C DEF
  arithmetic (stdlib-only)
- `tests/designs/gf180mcu/drt_probe_census.json` — committed
  compact census (written by the emitter after a real run)
- `tests/designs/gf180mcu/runs/drt-probe/` — gitignored scratch
  Tcl/logs/reports/routed DEFs/guides/JSONs
- `tests/designs/README.md` — gf180mcu committed-file list +
  measurement-only scope statement update
- `docs/results/2026-12.md` — one dated verification entry
- `docs/results.md` — "Latest dated entries" line + 2026-12 month
  count
- `kurena/tasks/pdk-gf180-drt-delegation-probe/design/` — these
  documents; `census.md` gains a measured-results appendix at
  implement time
