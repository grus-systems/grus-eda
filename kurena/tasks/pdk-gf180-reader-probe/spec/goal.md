# pdk-gf180-reader-probe: measurement-only gf180mcuD reader and zero-wire STA probe

Measure how far the current grus-eda readers and zero-wire STA get on the
public gf180mcuD artifacts whose generation was measured in
`pdk-gf180-scoping`. This is the second bounded step toward a second public
PDK. It is measurement only: do not implement production PDK abstraction, do
not patch production Rust to make the probe pass, and do not claim gf180mcu or
multi-PDK support.

The scoping ticket established these public facts:

- LibreLane `3.0.16` / Ciel `2.4.0` acquires gf180mcuD at open_pdks revision
  `54435919abffb937387ec956209f9cf5fd2dfbee`.
- The selected standard-cell library is `gf180mcu_fd_sc_mcu7t5v0`.
- The public `tests/designs/gcd/gcd.v` flow completes through
  `OpenROAD.DetailedPlacement` and emits final DEF / Verilog / SDC artifacts.
- The relevant input hashes recorded in `tests/designs/gf180mcu/census.json`
  are:
  - `runs/probe/final/def/gcd.def`, 90,211 bytes, sha256
    `c583aa53eb87382ca79ea276ea0463e345c34f6bf010bb6a4f720af7906d4606`
  - `runs/probe/final/nl/gcd.nl.v`, 45,940 bytes, sha256
    `05fc2e2c6d4273d4476ae378dfd7cfc2f91fa0846fa7a99ae7511ed6328a68ba`
  - `runs/probe/final/sdc/gcd.sdc`, 8,503 bytes, sha256
    `c01130eb564dadc38e369bc731445b23dec96906ed6d8edd28e0d72f8f7710c4`
  - `runs/probe/02-yosys-synthesis/gcd.nl.v.json`, 437,836 bytes, sha256
    `10c93ab078c0f75afd0fe3f29d08e159715bb0ee5a609ea3729d1ea300615b89`
- The tt corner used by LibreLane's pre-PnR STA corner directory is
  `nom_tt_025C_5v00`; the corresponding Liberty file is
  `libs.ref/gf180mcu_fd_sc_mcu7t5v0/lib/gf180mcu_fd_sc_mcu7t5v0__tt_025C_5v00.lib`,
  20,122,761 bytes, sha256
  `330aa9439255e3870ad7adfb987cd4d7bcfa7b6f9fb0cd0a712400e9bd80e38a`.
- The cell LEF and nominal tech LEF are
  `libs.ref/gf180mcu_fd_sc_mcu7t5v0/lef/gf180mcu_fd_sc_mcu7t5v0.lef` and
  `libs.ref/gf180mcu_fd_sc_mcu7t5v0/techlef/gf180mcu_fd_sc_mcu7t5v0__nom.tlef`.

## Pre-registered questions

1. Which existing readers accept the unmodified gf180mcuD inputs: Liberty,
   tech+cell LEF, Yosys JSON, final gate-level Verilog, final placed DEF, and
   final SDC (the last through the STA path)? Record exit codes, counts,
   runtimes, stderr/stdout diagnostics, and the first blocking parse error.
2. Are `gf180mcu_fd_sc_mcu7t5v0__*` cell names resolved across LEF, Liberty,
   Verilog, and DEF, or do unmapped-cell / unresolved-arc skips appear? Record
   exact skip counts and representative names; do not infer this from a zero
   exit code alone.
3. Does `grus-eda sta` complete zero-wire STA on the final placed DEF/SDC?
   Record endpoints, WNS/TNS, skip summary, runtime, and the separate outcome
   of `--strict`.
4. When grus-eda produces a zero-wire report, how does it compare with an
   OpenSTA/OpenROAD zero-wire reference collected from the same public inputs?
   Use the existing E3 comparison tolerance, `max(5 ps, 1%)`, as a measuring
   stick only. Report endpoint-set differences, per-field differences, and the
   count within tolerance; do not convert the result into a support claim.
5. What is the first blocking compatibility class, if any: duplicate or
   unsupported Liberty construct, LEF construct, netlist syntax/cell naming,
   DEF construct, SDC command, STA graph construction, or numeric semantics?

## Required probe shape

- Reuse the existing `tests/designs/gf180mcu/probe.sh` acquisition/flow path
  to materialize the gitignored artifacts. If the final artifact hashes already
  match the committed census, the flow may be skipped; otherwise run the
  committed `env` and `flow` phases and record whether the regenerated hashes
  match. Do not rewrite `census.json` merely to update timestamps.
- Add a committed reproduction harness under `tests/designs/gf180mcu/` that:
  - resolves the pinned PDK paths from the host Ciel root without copying PDK
    data into the repository;
  - runs each reader probe independently so a failure in one input does not
    hide the outcome of the others;
  - runs zero-wire `grus-eda sta` without `--strict` and, when meaningful, a
    separate `--strict` invocation;
  - generates an OpenSTA/OpenROAD zero-wire reference inside the pinned
    LibreLane container using Tcl derived from the committed gcd reference
    generation method, adapted only for gf180mcu paths;
  - compares grus-eda and reference endpoint sets and numeric fields when both
    exist;
  - writes large logs and full JSON outputs only under the already-gitignored
    `tests/designs/gf180mcu/runs/` tree.
- Commit a compact `reader_probe_census.json` (or similarly named small JSON)
  containing input logical paths, sizes, sha256s, command exit codes, parsed
  counts, skip counts, first-error excerpts, comparison summaries, top
  numerical divergences, and the selected failure class. Do not commit full
  endpoint tables or large generated artifacts just to bulk out the evidence.
- Record details in `kurena/tasks/pdk-gf180-reader-probe/design/` and a dated
  entry in `docs/results/2026-12.md` (or the current monthly shard if the
  ticket lands later).
- A small harness fix to `probe.sh` is allowed only when needed for fresh-host
  reproduction (for example creating the host PDK root before Docker mounts
  it). Do not otherwise change the scoping probe's behavior.

## Comparison rules

- Treat endpoint pin names as strings; report missing/extra endpoints before
  numeric comparison.
- Compare `max_arr_ns`, `max_req_ns`, `max_slack_ns`, `max_slew_ns` and the
  corresponding `min_*` fields where both sides have non-null values.
- For each field report compared count, missing/null count, maximum absolute
  difference in ps, maximum relative difference, and the count within
  `max(5 ps, 1%)`.
- Include the top 20 endpoint/field divergences by absolute slack or arrival
  difference in the compact census; full tables stay ignored.
- Also compare report-level `wns_max_ns`, `tns_max_ns`, `wns_min_ns`, and
  `tns_min_ns` when both reports exist.
- If either side cannot produce a report, say so and classify the blocker; do
  not manufacture a partial comparison as a pass/fail claim.

## Follow-up boundary

Out of scope for this ticket and requiring separate specs:

- Any production Rust change, including parser support for newly discovered
  gf180mcu constructs.
- Placement RC, guide RC, SPEF, routing, DRC, power, CTS, IR-drop, or
  multi-corner measurements.
- Inventorying or removing sky130-specific assumptions in production source.
- Multi-PDK command-line or configuration abstractions.
- Any gf180mcu, sg13g2, or multi-PDK support claim in README or status docs.

## Hard constraints

- Public evidence only. No private design data and no private-review text.
- Do not commit PDK data or large generated artifacts.
- Do not edit production Rust code, `Cargo.toml`, or `Cargo.lock`.
- Do not silently upgrade LibreLane/Ciel/OpenROAD/OpenSTA versions.
- OpenSTA is GPL: use command output only; do not read or copy its source.

## Files

- `tests/designs/gf180mcu/reader_probe.sh` or an equivalent committed harness
- `tests/designs/gf180mcu/emit_reader_probe.py` or an equivalent comparison /
  census emitter
- `tests/designs/gf180mcu/reader_probe_census.json` or an equivalently named
  compact census
- `tests/designs/gf180mcu/probe.sh` only for a needed fresh-host harness fix
- `tests/designs/README.md` only if the probe inventory entry needs a precise
  cross-reference
- `kurena/tasks/pdk-gf180-reader-probe/design/`
- `docs/results/2026-12.md` or the current monthly shard

## Verify

- `test-workspace`
- `clippy`
