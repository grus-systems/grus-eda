# pdk-gf180-reader-probe — Overview

Measurement-only probe: how far do the **current** grus-eda readers
(Liberty, tech+cell LEF, Yosys JSON, gate-level Verilog, placed DEF)
and the zero-wire `grus-eda sta` path get on the public gf180mcuD
artifacts whose generation was measured in `pdk-gf180-scoping`?

This is the second bounded step toward a second public PDK. It is
measurement only: **no production Rust changes, no PDK abstraction,
no gf180mcu/multi-PDK support claim**. Every outcome — including
failures — is recorded with exit codes, runtimes, counts, and first
error excerpts; nothing is inferred from a zero exit code.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Which existing readers accept the unmodified gf180mcuD inputs (Liberty, tech+cell LEF, Yosys JSON, final gate-level Verilog, final placed DEF, final SDC via the STA path)? | `reader_probe_census.json` `probes.*` — per-probe command, exit code, runtime, parsed counts, first-error excerpt |
| Q2 | Are `gf180mcu_fd_sc_mcu7t5v0__*` cell names resolved across LEF/Liberty/Verilog/DEF — unmapped cells, unresolved arcs, unsupported arc kinds, endpoint skips? | `reader_probe_census.json` `cell_names` + `probes.sta_zero_wire.skipped` |
| Q3 | Does `grus-eda sta` complete zero-wire STA on the final placed DEF/SDC? Endpoints, WNS/TNS, skip summary, runtime, `--strict` outcome. | `probes.sta_zero_wire` / `probes.sta_zero_wire_strict` |
| Q4 | How does a grus-eda zero-wire report compare with an OpenSTA/OpenROAD zero-wire reference on the same inputs (`max(5 ps, 1%)` as measuring stick only)? | `reference` + `comparison` blocks |
| Q5 | First blocking compatibility class, if any. | `first_blocking_class` |

## Verified starting facts (planning-stage inspection, 2026-12-16)

- The scoping census (`tests/designs/gf180mcu/census.json`) hashes
  match the goal's pinned inputs exactly:
  `runs/probe/final/def/gcd.def` 90,211 B `c583aa53…`,
  `runs/probe/final/nl/gcd.nl.v` 45,940 B `05fc2e2c…`,
  `runs/probe/final/sdc/gcd.sdc` 8,503 B `c01130eb…`,
  `runs/probe/02-yosys-synthesis/gcd.nl.v.json` 437,836 B `10c93ab0…`.
- PDK key files in `census.json.pdk.key_files`: tt Liberty
  `…__tt_025C_5v00.lib` 20,122,761 B `330aa943…`, cell LEF
  `gf180mcu_fd_sc_mcu7t5v0.lef` 671,072 B `47dadf84…`, nom tech LEF
  `…__nom.tlef` 33,043 B `1e15a88b…`.
- Host PDK root `~/.ciel/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD/`
  exists on this machine (fetched by the scoping run); container path
  is `/pdk/ciel/gf180mcu/versions/<pin>/gf180mcuD/`.
- The scoping run artifacts live only in the `pdk-gf180-scoping`
  worktree (`runs/` is gitignored); this worktree has **no**
  `tests/designs/gf180mcu/runs/` — the harness must materialize them.
- `grus-eda check-e0` already exercises every needed reader and
  prints parsed counts; `grus-eda sta --json` emits the full
  `StaReport` (endpoints + `skipped` + domains). No Rust change is
  needed to probe.
- The committed reference method is `tests/designs/gcd/generate_ref.sh`
  step 9 (`collect_endpoints_json` Tcl proc + `openroad
  -no_init -no_splash`), which this probe adapts for gf180mcu paths.

## What runs vs what does not

**Runs** (host side, `tests/designs/gf180mcu/reader_probe.sh`):

1. Artifact materialization — hash the 7 pinned inputs against the
   committed scoping `census.json`; on miss/mismatch run the committed
   `probe.sh env` + `probe.sh flow` phases (never `census`, which
   would rewrite `census.json`) and re-hash. Reuse vs regeneration is
   recorded explicitly.
2. Reader probes — one `grus-eda` process per input so a failure in
   one cannot hide the others (see `harness.md` for the two tiers).
3. Zero-wire `grus-eda sta` without `--strict`, plus a separate
   `--strict` invocation when the base run produced a report.
4. OpenSTA/OpenROAD zero-wire reference inside the pinned
   `ghcr.io/librelane/librelane:3.0.16` container (`ref` phase).
5. Comparison + census emission (`emit_reader_probe.py census`) →
   committed compact `reader_probe_census.json`.

**Explicitly not run** (must appear in the census `not_run` and the
results entry):

- Placement/guide RC, SPEF, routing, DRC, power, CTS, IR-drop,
  multi-corner measurements.
- Any production Rust change or multi-PDK abstraction.
- sky130-assumption inventory in production source.
- Committing PDK data or large generated artifacts (everything large
  stays under gitignored `tests/designs/gf180mcu/runs/`).
- Any gf180mcu / sg13g2 / multi-PDK support claim in README/status.
- Reading OpenSTA source (GPL) — command output only.

## Files

- `tests/designs/gf180mcu/reader_probe.sh` — committed harness
  (artifact check → probes → container reference → census)
- `tests/designs/gf180mcu/emit_reader_probe.py` — path resolution,
  probe execution, comparison, census emission
- `tests/designs/gf180mcu/reader_probe_census.json` — committed
  compact census (written by the emitter after a real run)
- `tests/designs/gf180mcu/probe.sh` — only a needed fresh-host fix
  (create the host PDK root before the Docker mount)
- `tests/designs/README.md` — gf180mcu entry cross-reference update
- `kurena/tasks/pdk-gf180-reader-probe/design/` — these documents
  plus `census.md` (measured-results narrative, filled at implement)
- `docs/results/2026-12.md` — dated verification entry
- `docs/results.md` — one-line pointer under "Latest dated entries"
