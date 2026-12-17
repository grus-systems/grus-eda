# pdk-gf180-placement-probe — Overview

Measurement-only probe: how far does the current `grus-eda place`
pipeline get on the public gf180mcuD `gcd` floorplan artifacts whose
generation was measured in `pdk-gf180-scoping`? This is the next
bounded step after `pdk-gf180-reader-probe`, `pdk-gf180-min-period-recheck`,
and `pdk-sky130-assumption-inventory`.

It is measurement only: **no production Rust changes, no PDK
abstraction, no gf180mcu/sg13g2/multi-PDK support claim**. The sky130
E2 criterion (`check_placement` zero violations, `detailed_placement`
accepts, legalized HPWL within 5% of OpenROAD) is used as a measuring
stick only — a miss is a recorded finding, not a bug to fix here.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Can the pinned post-IO-placement gf180mcuD DEF be canonicalized into a floorplan input by the sky130 `generate_ref.sh` step-3 transform, and what are its instance/type/status, row, track, net, and site/DBU counts? | `placement_probe_census.json` `canonicalization` — command/exit/runtime/log, pre/post counts by OpenROAD master type + placement status, output hash, DEF-text row/track/net/site/DBU counts |
| Q2 | Does `grus-eda place --target-density 0.55` load that canonical input and complete GP/legalization/DEF write? | `grus_eda.probe` — argv, exit, runtime, stdout/stderr logs, parsed load/GP/legalization/write metrics, warnings, first error, output presence/hash, build status |
| Q3 | Does OpenROAD `check_placement -verbose` report zero violations, and does a separate `detailed_placement` accept the grus-eda DEF without moving it? | `validation.check_placement` + `validation.detailed_placement` — exit, runtime, full log paths, parsed violation count or explicit parse failure, displacement/HPWL metrics or explicit parse failure |
| Q4 | How does legalized HPWL compare with OpenROAD `global_placement -density 0.55` + `detailed_placement` on the same canonical DEF, both recomputed by the same `getTermBBox` script? | `hpwl_comparison` — signed DBU gap `(ours - ref)`, signed/absolute percent gap, within-5% flag, or `possible:false` + blocker |
| Q5 | Does grus-eda stdout `final_hpwl` agree with the independent OpenROAD recomputation on the grus-eda DEF? | `stdout_hpwl` — exact integer DBU difference and parse status |
| Q6 | First blocking compatibility class, if any. | `first_blocking_class` — pre-registered category or `none`, with basis |

## Verified starting facts (planning-stage inspection, 2026-12-17)

- The scoping census (`tests/designs/gf180mcu/census.json`) pins the
  five inputs this probe needs; hashes verified against the goal:
  tt Liberty `…__tt_025C_5v00.lib` 20,122,761 B `330aa943…`, cell LEF
  `gf180mcu_fd_sc_mcu7t5v0.lef` 671,072 B `47dadf84…`, nom tech LEF
  `…__nom.tlef` 33,043 B `1e15a88b…`, final SDC
  `runs/probe/final/sdc/gcd.sdc` 8,503 B `c01130eb…`, and the
  canonicalization input `runs/probe/21-openroad-ioplacement/gcd.def`
  81,496 B `4b8f4cbd…`.
- PDK root is `$PDK_ROOT/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD`
  (`PDK_ROOT` default `~/.ciel`); container path is `/pdk/...` in
  `ghcr.io/librelane/librelane:3.0.16`. `tests/designs/gf180mcu/runs/`
  is gitignored; at planning inspection `runs/probe/` already held the
  pinned scoping artifacts (hashes match `census.json`), so the
  `artifacts` phase should verdict `reused`; on any miss/mismatch it
  still materializes inputs via the committed `probe.sh env` +
  `probe.sh flow` path, never `probe.sh census`.
- `grus-eda place` is already wired (`crates/grus-eda/src/main.rs`
  `Commands::Place`): `load_lef_tech_db` → `readers::parse_def` →
  movable = `Unplaced|Placed` AND macro class `Core|CoreTie` →
  `run_nesterov_placement` → `legalize_placement` →
  `readers::write_def(&design_db, &tech_db, &args.def, &args.out_def)`.
  `write_def` uses the **input DEF as template** and replaces only the
  `COMPONENTS` section (`readers/def.rs`), so the canonical DEF must be
  a complete DEF — OpenROAD `write_def` output qualifies.
- Exact stdout contract to parse: `Loaded design {name}: {N} cells
  ({M} movable), {nets} nets, {rows} rows, elapsed={:.2}ms`;
  `Global placement: converged|did not converge … final_overflow=…,
  final_hpwl={:.1}um …`; `Legalization: pre_legal_hpwl={} dbu,
  post_abacus_hpwl={} dbu, final_hpwl={} dbu ({:.1}um), avg_disp=…um,
  max_disp=…um, elapsed=…ms`; `Wrote placed DEF successfully in
  {:.2}ms (total placement runtime: {:.2}ms)`.
- The committed sky130 method is `tests/designs/gcd/generate_ref.sh`
  steps 3–4: mark `getType eq "CORE"` instances `UNPLACED`, then
  `global_placement -density 0.55` + `detailed_placement`; HPWL uses
  `getTermBBox` over non-special nets (`xMax-xMin + yMax-yMin` DBU).
- A planning-stage dry run exercised the exact Tcl/command sequence in
  `canonicalization.md`/`reference.md` once (canonical DEF, grus-eda
  place, check/detailed placement, `getTermBBox` recompute). Those
  scratch outputs are **not** the measurement of record; the committed
  harness regenerates every capture under `runs/placement-probe/`.

## What runs vs what does not

**Runs** (see `harness.md` for phase detail):

1. `artifacts` — pin the 5 inputs against `census.json`; on miss run
   `probe.sh env` + `probe.sh flow` exactly once and re-hash.
2. `ref` (pinned container) — canonicalize the post-IO-placement DEF,
   run the OpenROAD reference (`global_placement -density 0.55` +
   `detailed_placement`), and recompute reference HPWL with the same
   `getTermBBox` Tcl.
3. `probe` (host) — `cargo build --release -p grus-eda`, then one
   `grus-eda place --target-density 0.55` process on the exact
   canonical DEF.
4. `validate` (pinned container) — `check_placement -verbose` +
   independent HPWL recompute on the grus-eda DEF, then a **separate**
   `detailed_placement` process whose mutated placement is not used as
   output.
5. `census` — `emit_placement_probe.py census` writes the compact
   committed `placement_probe_census.json`.

**Explicitly not run** (must appear in `not_run` and the results
entry): congestion/global routing, placement-RC STA, SPEF,
routing/DRT, DRC, CTS, power, IR-drop, multi-corner measurements,
picorv32 scaling, any production Rust/`Cargo.toml`/`Cargo.lock`
change, multi-PDK abstraction, PDK data or large artifacts committed,
any gf180mcu/sg13g2/multi-PDK support claim, OpenSTA source reading
(GPL — not needed here), and the LibreLane **final** placed DEF as the
primary reference (only the post-IO-placement DEF is canonicalized;
the final SDC is a pinned input for parity with the sky130 method).

## Files

- `tests/designs/gf180mcu/placement_probe.sh` — committed phase
  harness (artifacts → ref → probe → validate → census)
- `tests/designs/gf180mcu/emit_placement_probe.py` — path resolution,
  artifact pinning, grus-eda probe execution/parsing, census emission
- `tests/designs/gf180mcu/placement_probe_census.json` — committed
  compact census (written by the emitter after a real run)
- `tests/designs/gf180mcu/runs/placement-probe/` — gitignored scratch
  DEFs/Tcl/logs/JSONs
- `tests/designs/README.md` — gf180mcu probe-inventory cross-reference
  update (committed-file list + measurement-only scope line)
- `kurena/tasks/pdk-gf180-placement-probe/design/` — these documents
  plus `census.md` measured-results narrative filled at implement
- `docs/results/2026-12.md` — dated verification entry (or current
  monthly shard if this lands later)
- `docs/results.md` — "Latest dated entries" pointer + month count
  per the index rules
