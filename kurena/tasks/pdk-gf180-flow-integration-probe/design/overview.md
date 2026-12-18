# pdk-gf180-flow-integration-probe — Overview

Measurement-only probe: do the individually-proven grus-eda
stages **compose**? Every prior gf180mcu probe fed its stage
with a *reference-tool* input — the CTS probes consumed the
OpenROAD reference placed DEF `gcd.ref.def`, the congestion and
detailed-routing probes consumed that same reference placement,
and no routed DEF with a clock tree has ever existed in this
harness. This ticket runs the maximal grus-eda chain —
`place` → `cts` → global-route guides → OpenROAD
`detailed_route` — end to end on gf180mcuD gcd, against a
pure-OpenROAD reference chain (committed TritonCTS post-CTS DEF
→ `global_route` → `detailed_route`), with both routed outputs
scored on **one identical analysis surface**. It is measurement
only: **no production Rust changes, no tuning to make stages
pass, no multi-PDK claims** — whatever breaks composition is
the next ticket's input.

The committed harness pieces already exist and are the
templates: `placement_probe.sh`/`emit_placement_probe.py`
(canonical DEF + `grus-eda place`), `cts_probe.sh`/
`emit_cts_probe.py` + `cts_quality_probe.sh`/
`emit_cts_quality_probe.py` (CTS + the identical-Tcl analysis
surface), `congestion_probe.sh`/`emit_congestion_probe.py`
(`grus-eda route --guide-out` + guide parsing), and
`drt_probe.sh`/`emit_drt_probe.py` (OpenROAD
`read_guides`/`global_route` + `detailed_route` +
`check_antennas` + the generic gf180 via/wirelength DEF
arithmetic). This probe reuses their arithmetic and capture
discipline by import; it does not modify them.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Does `grus-eda cts` accept grus-eda's own placed DEF — composition of place→CTS without a reference-tool intermediate? | `chains.ours.stages.{place,cts}` records — argv (the `--def` path is the place stage's own `out_def`), exit codes, `cts.json`/`place.json` metrics, `out_def.sha256` chain |
| Q2 | Does `grus-eda` global routing complete on the post-CTS design (more instances, more nets, a clock tree), and what do its guides look like versus the no-CTS congestion probe's? | `chains.ours.stages.guide` record (route stdout metrics: grid/totals/congestion_metrics/Guide line) + `guides.ours` census (parse_guide_file nets/boxes/layer histogram) vs `guides.no_cts_committed` (congestion_probe_census.json values) |
| Q3 | Does OpenROAD `read_guides` + `detailed_route` complete on the grus-eda-chain design — exit, DRC, antenna, wirelength, via census? | `routing.ours` variant record — DRT-SURFACE/PROBE/FATAL verbatim, DRT-TIME markers, `drc_violations`, antenna verdicts, `wirelength_um`, `vias.per_cut_layer`, `signal_nets` |
| Q4 | Does the pure-OpenROAD reference chain (TritonCTS post-CTS DEF → `global_route` + `detailed_route`) complete on the same terms? | `routing.ref` variant record — same parser, same surface; `chains.ref` construction provenance |
| Q5 | On the identical post-route analysis surface, what are routed clock skew, WNS/TNS (setup/hold), and how do they compare across chains — and how does the routed skew compare with the placement-parasitics skew the quality probe measured? | `analysis.{ours,ref}` leg records (two parasitic surfaces each) + `comparison.metrics` per-surface deltas + `comparison.skew_shift` (routed−placement per chain, quality-probe committed values alongside) |
| Q6 | `first_blocking_class` — none, or the first stage where the grus-eda chain cannot continue? | `first_blocking_class` + `blocking_evidence` + `blocking_leg` — ordered classifier per `comparison.md` |

## Verified starting facts (planning-stage inspection, 2026-12-18)

- The seven pinned inputs and their committed oracles:
  - 3 PDK files + final SDC `runs/probe/final/sdc/gcd.sdc`
    — scoping `census.json` (via
    `emit_reader_probe.expected_hashes()`).
  - `runs/placement-probe/canonical/gcd.floorplan.def`
    (77,071 B `605e875f…`) —
    `placement_probe_census.json` `canonicalization.
    output_bytes`/`output_sha256`. **Consumed** by the
    chain-ours `place` stage.
  - `runs/placement-probe/ref/gcd.ref.def` (81,621 B
    `04772711…`) — `placement_probe_census.json`
    `reference.def_bytes`/`def_sha256`. Pinned for
    provenance (it anchors the reference chain's
    construction); **not consumed** by this probe.
  - `runs/cts-probe/ref/gcd.cts.def` (108,230 B
    `4acc2daf…`) — `cts_probe_census.json`
    `reference.outputs.cts_def`. **Consumed** by the
    chain-ref routing leg.
  - This worktree's `runs/` holds only `probe/` —
    `runs/placement-probe/` and `runs/cts-probe/` are
    absent, so the first `artifacts` pass is expected to
    exercise the committed cascade
    (`placement_probe.sh artifacts` → `placement_probe.sh
    ref` → `cts_probe.sh ref`, once each, never any
    census) — the same cascade `cts_quality_probe.sh`
    runs. That is the designed path; `artifacts.json`
    records it.
- Committed values this probe compares against (read
  live from the censuses at emit time, never hardcoded):
  - quality probe skew: ours wcs_setup −0.002251033 ns,
    ref −0.002443712 ns (`cts_quality_probe_census.json`
    `comparison.metrics`).
  - congestion probe ours guide: 291 nets / 2,145 boxes /
    75,972 B `2998747f…` (`congestion_probe_census.json`
    `comparison.guide_comparison.guides.ours` +
    `grus_eda.route.out_guide`), grid 16×18 @ 16,800 dbu.
  - drt probe routed-DEF precedent: UNITS 2000 DBU/µm,
    291/291 nets routed, 0 DRC / 0 antenna violations,
    delegated wirelength −2.13 % vs baseline — all on the
    **unclocked** reference placement.
- PDK facts: routing layers Metal2–Metal5 at adjustment
  0.3; CTS flag surface committed in
  `emit_cts_quality_probe.py` (`--root-buf …__clkbuf_16
  --buf-list "…__clkbuf_8 …__clkbuf_4 …__clkbuf_2"
  --wire-layer Metal2 --dummy-cells "…clkbuf_{1,2,4,8,16}
  …clkinv_2 …inv_4"`).
- The gf180mcuD nom OpenRCX extraction deck exists in
  the pinned PDK:
  `libs.tech/openlane/rules.openrcx.gf180mcuD.nom`
  ("Extraction Rules for OpenRCX", LayerCount 5) — the
  same file family the sky130 routed flow feeds
  `extract_parasitics -ext_model_file`. It is **stamped,
  not hash-pinned** (no committed oracle covers it; see
  `harness.md`).
- Writer facts that shape expectations (recorded, not
  assumed): `grus-eda place` writes via the template
  `write_def` (canonical DEF header/PINS preserved); `grus-eda
  cts` writes via `write_def_full` (emits GCELLGRID —
  verbatim or derived — which `grus-eda route` consumes via
  `GCellGrid::build`); the quality probe already showed the
  CTS-written DEF fails `check_placement` (DPL-0386, pins
  lack shapes) — composition may hit the same wall
  downstream; that is data.

## Phase flow

`flow_integration_probe.sh` phases (each large output
under gitignored `runs/flow-integration-probe/`):

1. `artifacts` (host) — hash the seven pinned inputs
   against the committed upstream censuses; on
   miss/mismatch regenerate exactly once through the
   committed upstream phases (`placement_probe.sh
   artifacts` → `placement_probe.sh ref` →
   `cts_probe.sh ref`); never rewrite any upstream
   census.
2. `chain-ours` (host) — `cargo build --release -p
   grus-eda`, then three captured invocations in order:
   `place` on the canonical DEF → `cts` with the committed
   gf180 flag surface on *that* output → `route
   --guide-out` on the post-CTS DEF. A failure stops the
   chain and is evidence, not fixed.
3. `route-ours` (container) — one OpenROAD process:
   staged post-CTS DEF + `read_guides` the chain-ours
   guide + `detailed_route` + `check_antennas` +
   `write_def`; DRT marker surface verbatim from
   `drt_probe.sh`.
4. `chain-ref` (container) — one OpenROAD process:
   staged TritonCTS post-CTS DEF + `global_route`
   (Metal2-Metal5, adjustment 0.3, the congestion probe's
   exact settings, `-guide_file`) + the identical
   `detailed_route`/`check_antennas`/`write_def` tail.
5. `analyze` (container) — both routed DEFs through one
   identical analysis-only Tcl differing only in the DEF
   path: read → placement-estimate parasitics surface →
   metrics → `check_placement` (caught) → OpenRCX routed
   parasitics surface (`extract_parasitics` → `write_spef`
   → `read_spef`) → metrics → buffer/clock-net/DEF
   census. Exact commands recorded in the census.
6. `compare`/`census` (host) — degrade-not-fail parsing
   into `runs/flow-integration-probe/compare/
   comparison.json` and the committed
   `flow_integration_probe_census.json`.

**Explicitly not run** (must appear in `not_run`):
production Rust / `Cargo.toml` / `Cargo.lock` changes, any
tuning of stages or parameters, modification of existing
probe harnesses or their committed censuses,
re-measurement of reference placement or reference CTS
construction, native grus-eda detailed routing, hold-time
repair, timing-driven anything, multi-corner, picorv32 or
larger designs, other PDKs / gf180mcu variants / sg13g2,
multi-PDK support claims, OpenSTA, PDK data or large
artifacts committed, committed routed/post-CTS DEFs, SPEF
commits, input mutation, extra CLI flags beyond the spec
surface, any other probe's `census` subcommand.

## Files

- `tests/designs/gf180mcu/flow_integration_probe.sh` —
  committed phase harness (`all|artifacts|chain-ours|
  route-ours|chain-ref|analyze|compare|comparison|census`)
- `tests/designs/gf180mcu/emit_flow_integration_probe.py`
  — path resolution, input pinning, chain/routing/
  analysis capture parsing, comparison + census emission
  (stdlib-only)
- `tests/designs/gf180mcu/flow_integration_probe_census.json`
  — committed compact census (written by the emitter
  after a real run)
- `docs/results/2026-12.md` — one dated verification
  entry in the established format
- `docs/results.md` — one index line under the dated
  entries
- `tests/designs/README.md` — gf180mcuD probe section:
  new committed files + scope sentence
- `kurena/tasks/pdk-gf180-flow-integration-probe/design/`
  — these documents; `census.md` gains a measured-results
  appendix at implement time
