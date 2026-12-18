# pdk-gf180-cts-quality-probe — Overview

Measurement-only probe: how good is the grus-eda clock tree on
gf180mcuD, now that `grus-eda cts` completes end-to-end on it?
Since v0.18.23 the grus-eda CTS leg exits 0 on the pinned gf180
inputs (6 buffers, depth 2, 35 sinks — the re-measurement is in
the private log, not a committed census), but **skew and
insertion latency have never been measured for a grus-eda tree
on this PDK**. This ticket measures timing quality and legality
by feeding **both** post-CTS DEFs through one identical
analysis-only OpenROAD surface: the committed TritonCTS
reference DEF `runs/cts-probe/ref/gcd.cts.def` (re-measured,
not copied from its in-CTS census) and a freshly produced
grus-eda post-CTS DEF. It is measurement only: **no production
Rust changes, no PDK abstraction, no CTS algorithm or parameter
tuning** — whatever gap appears is the next ticket's input.
**No gf180mcu/multi-PDK support claim.**

The committed sky130 harness `tests/designs/generate_cts_ref.sh`
is the measuring-stick context (its step-A in-CTS scalars and
step-C clean-parasitics WNS/TNS assembly are the precedents the
analysis Tcl ports); `tests/designs/gf180mcu/cts_probe.sh` +
`emit_cts_probe.py` are the structural template for phases,
capture discipline, and census shape.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Does OpenROAD read the grus-eda post-CTS DEF cleanly — no parse errors, no dangling nets, no missing macros? | `analysis.ours` — per-stage `ANALYZE-BEFORE`/`ANALYZE-TIME` markers, `openroad_analysis.exit`, read-stage error excerpts, `first_blocking_class=def_parse` evidence when it fails |
| Q2 | Are the grus-eda-inserted buffers legally placed (`check_placement`: 0 violations or how many, of what kind)? | `analysis.{ref,ours}.check_placement` — `violations` sum via the placement probe's `parse_check_placement`, bounded CHECK-block excerpt for per-kind detail |
| Q3 | Under the identical analysis, what are worst clock skew (setup/hold), insertion latency (min/max) for each tree, and the delta? | `comparison.clock_skew`, `comparison.insertion_latency` — both legs' `wcs_*`/`lat_*` scalars + `worst_clock_skew`/`report_clock_skew` tables + deltas |
| Q4 | Does the re-measured analysis-only reference surface reproduce the committed in-CTS census values? | `comparison.reference_recheck` — analysis-only ref scalars next to `cts_probe_census.json`'s `reference.metrics.golden` values, per-field delta |
| Q5 | What do the secondary timing surfaces say — WNS/TNS setup+hold per post-CTS design? | `comparison.wns`/`comparison.tns` — `sta::worst_slack`/`sta::total_negative_slack` `-max`(setup)/`-min`(hold) per leg + deltas |
| Q6 | What is `first_blocking_class` — none, or the first stage at which the grus-eda leg cannot be compared? | `first_blocking_class` + `blocking_evidence` — one of `def_parse`/`placement_illegal`/`analysis_crash`/`output_parse`/`none`, verbatim evidence |

## Verified starting facts (planning-stage inspection, 2026-12-18)

- The six pinned inputs and their committed oracles:
  - 3 PDK files + final SDC `runs/probe/final/sdc/gcd.sdc`
    (8,503 B `c01130eb…`) — scoping `census.json`.
  - `runs/placement-probe/ref/gcd.ref.def` (81,621 B
    `04772711…`) — `placement_probe_census.json`
    `reference.def_bytes`/`def_sha256`.
  - `runs/cts-probe/ref/gcd.cts.def` (108,230 B `4acc2daf…`)
    — `cts_probe_census.json` `reference.outputs.cts_def`.
    **This worktree's `runs/` holds only `probe/` and
    `reader-probe/`** — `runs/placement-probe/` and
    `runs/cts-probe/` are absent, so the first `artifacts`
    pass is expected to exercise the full committed cascade
    (`placement_probe.sh artifacts` → `placement_probe.sh
    ref` → `cts_probe.sh ref`, once each, never any census).
    That is the designed path — `artifacts.json` records it.
- The committed in-CTS reference values
  (`cts_probe_census.json` → `reference.metrics.golden`):
  skew setup/hold −0.002444 ns (`wcs_*`
  −0.0024437119686153263), insertion latency 0.539190–
  0.541634 ns, 6 inserted instances (5× `clkbuf_16` tree +
  1× `clkbuf_2` dummy), 35 sinks, depth 2, clock-net HPWL
  1,227,598 dbu = 613.799 µm at the DEF-declared 2000
  dbu/µm, post-CTS DEF 422 components / 296 signal nets.
  These were captured **inside the CTS process**; Q4
  re-measures them analysis-only.
- The final SDC declares `create_clock -name core_clk
  -period 5.0000 [get_ports {clk}]` **and**
  `set_propagated_clock [get_clocks {core_clk}]` — so
  `read_sdc` in the analysis leg propagates the clock
  before any report, matching the propagated state the
  in-CTS process had after `clock_tree_synthesis`.
- `grus-eda cts` CLI (`CtsArgs`, `crates/grus-eda/src/
  main.rs`) now exposes `--root-buf`, `--buf-list`,
  `--wire-layer`, `--max-loads`, `--dummy-cells` on top of
  the cts probe's `--tlef --lef --lib --def --sdc
  --def-out --report`. `WireRc::from_layer` matches the
  LEF layer name **case-sensitively**
  (`sta/parasitics.rs`), so the gf180 value is `Metal2`
  (capitalized — the congestion probe's verified spelling),
  not the sky130 default `met2`.
- The goal's grus invocation (release build, the flag
  surface quoted in `ours.md`, `inv_4` standing in for
  sky130's `inv_6` which gf180mcuD does not carry) is
  asserted to exit 0 in ~50 ms. That is an **expectation
  to verify, not an assumption** — the ours leg records
  whatever happens; a failure is evidence, not a fix
  target.
- `check_placement -verbose` bracketed in
  `CHECK_BEGIN`/`CHECK_END` + `emit_placement_probe.
  parse_check_placement` is the committed legality
  precedent (placement probe `validate` leg); the same
  `check failed (N)` summation applies to post-CTS DEFs.
- `sta::worst_slack -max/-min` + `sta::total_negative_slack
  -max/-min` is the committed WNS/TNS surface
  (`generate_cts_ref.sh` step C; `-max` = setup corner,
  `-min` = hold corner — recorded under `*_setup_ns` /
  `*_hold_ns` keys so the mapping is explicit).
- `report_clock_skew -setup/-hold -digits 6`,
  `worst_clock_skew -setup/-hold`, and the propagated-
  clock `arrival_max_rise` sink sweep are ported verbatim
  from the cts probe's `cts.tcl` / `generate_cts_ref.sh`
  step A — same Tcl bodies, different DEF input.
- `tests/designs/gf180mcu/runs/` is gitignored — all Tcl,
  staged DEF copies, logs, scalars, and census text stay
  under `runs/cts-quality-probe/`; post-CTS DEFs are
  **never committed**.

## What runs vs what does not

**Runs** (see `harness.md`/`ours.md`/`analysis.md`/
`comparison.md`/`census.md` for detail):

1. `artifacts` (host) — pin 6 inputs (3 PDK files + final
   SDC + `gcd.ref.def` + `gcd.cts.def`) against three
   committed censuses; on any miss/mismatch run the
   committed `placement_probe.sh artifacts` +
   `placement_probe.sh ref` + `cts_probe.sh ref` **exactly
   once each** (placement artifacts itself cascades
   `probe.sh env`+`flow` as committed), re-hash, record
   `reused`/`regenerated`/`mismatch` per input. Never any
   probe's `census` phase.
2. `ours` (host) — `cargo build --release -p grus-eda`
   then exactly one `grus-eda cts` invocation with the
   spec-fixed gf180 flag surface (`ours.md`); argv, exit,
   runtime, stdout/stderr, first error verbatim,
   per-load-phase evidence, output presence/hash.
3. `analyze` (pinned container, own re-exec) — stage a
   hash-recorded copy of each post-CTS DEF
   (`runs/cts-probe/ref/gcd.cts.def` → `analyze/ref/`,
   `ours/gcd.cts.ours.def` → `analyze/ours/`), generate
   one Tcl template instantiated per leg **differing only
   in the DEF path**, run one clean `openroad
   -no_init -no_splash` process per leg (reference
   first): `read_liberty`/`read_lef`×2/`read_def`/`read_sdc`
   → `set_wire_rc -layer Metal2` →
   `estimate_parasitics -placement` → `check_placement
   -verbose` → `report_clock_skew -setup/-hold -digits 6` +
   `worst_clock_skew` → propagated-clock latency sweep +
   WNS/TNS → clock-cell instance census + clock-net HPWL →
   scalars file. Marker-bracketed per stage.
4. `compare` (host; `comparison` alias) —
   `emit_cts_quality_probe.py compare` parses both
   capture sets into `runs/cts-quality-probe/compare/
   comparison.json` with degrade-not-fail semantics.
5. `census` (host) — `emit_cts_quality_probe.py census`
   writes the committed `cts_quality_probe_census.json`.

**Explicitly not run** (must appear in `not_run`):
production Rust / `Cargo.toml` / `Cargo.lock` changes, CTS
algorithm or parameter tuning, modification of the
committed cts probe harness or census (or any existing
probe), re-measurement of the reference tree's
construction, routed-DEF or multi-corner analysis,
picorv32, other PDKs / gf180mcu variants / sg13g2,
multi-PDK support claims, OpenSTA, PDK data or large
artifacts committed, committed post-CTS DEFs, input
mutation, extra CLI flags beyond the spec surface, any
other probe's `census` subcommand.

## Files

- `tests/designs/gf180mcu/cts_quality_probe.sh` —
  committed phase harness (`all|artifacts|ours|analyze|
  compare|comparison|census`)
- `tests/designs/gf180mcu/emit_cts_quality_probe.py` —
  path resolution, input pinning, ours/analyze capture
  parsing, comparison + census emission (stdlib-only)
- `tests/designs/gf180mcu/cts_quality_probe_census.json`
  — committed compact census (written by the emitter
  after a real run)
- `docs/results/2026-12.md` — one dated verification
  entry in the established format
- `kurena/tasks/pdk-gf180-cts-quality-probe/design/` —
  these documents; `census.md` gains a measured-results
  appendix at implement time

**Deliberately not in the spec's `## Files` list** (same
precedent as `pdk-gf180-min-period-recheck`):
`tests/designs/README.md` and `docs/results.md` — the
committed-file list and "Latest dated entries" index stay
untouched; flagged here so the reviewer can decide.
