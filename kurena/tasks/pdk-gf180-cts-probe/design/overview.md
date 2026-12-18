# pdk-gf180-cts-probe — Overview

Measurement-only probe: how far does the current `grus-eda cts`
get on the public gf180mcuD `gcd` placement, and what does the
TritonCTS reference golden on the same inputs look like? This is
the next bounded step after `pdk-gf180-drt-delegation-probe`:
placement, congestion/global-route, and detailed-routing
delegation are all measured; CTS is the remaining unmeasured
core-flow stage. It is measurement only: **no production Rust
changes, no PDK abstraction, no CTS parameterization** (buffer
names, wire layers, and max-loads stay hardcoded
`CtsConfig::default()` sky130 values — the expected follow-up
ticket is informed by this measurement), **no STA endpoint
golden on post-CTS output**, **no gf180mcu/multi-PDK support
claim**. The committed sky130 harness
`tests/designs/generate_cts_ref.sh` is the structural template
for the reference leg; its step-B metrics assembly is ported
with one deliberate semantic change — unmatched parse
expectations degrade to explicit records instead of failing.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Can the direct inputs (`gcd.ref.def`, final SDC, tt liberty, cell LEF, tech LEF) be reused with the committed census hashes, or regenerated exactly once through the committed placement-probe phases without rewriting any committed census? | `inputs.artifacts` — per-file match records, `direct_inputs[].decision` (`reused`/`regenerated`/`unavailable`/`mismatch`), `placement_rerun` exits/runtimes |
| Q2 | Does OpenROAD `clock_tree_synthesis` with root buffer `gf180mcu_fd_sc_mcu7t5v0__clkbuf_16`, buffer list `clkbuf_8 clkbuf_4 clkbuf_2`, `-wire_unit 20` complete on the reference DEF in the pinned container? | `reference` — command/exit/runtime/log/version, per-command markers, inserted-instance census (per master, output fanout), tree stats from the report surface, setup/hold worst skew, max/min insertion latency, sink-pin count, clock-net count + HPWL, DEF component/net counts, warning/error census, output hashes |
| Q3 | Does `repair_clock_nets` run, and does `estimate_parasitics -placement` with `set_wire_rc -layer Metal2` complete on the post-CTS state? | `reference.commands` — per-command completion booleans from `CTS-BEFORE`/`CTS-TIME` markers |
| Q4 | Does `grus-eda cts` load the gf180 inputs and what is the exact first failure? | `grus_eda` — argv, exit code, runtime, stdout/stderr, first error verbatim, per-load-phase completion evidence, output presence/hash, build status |
| Q5 | What does the gf180 clock-buffer family look like from the pinned inputs? | `buffer_family` — `clkbuf_{1,2,3,4,8,12,16,20}` presence in cell LEF + tt liberty, `clkbuf_2` pin names + inversion behavior, parse status per file |
| Q6 | What is the first blocking compatibility class? | `first_blocking_class` — one of the 12 pre-registered categories or `none`, with quoted evidence |

## Verified starting facts (planning-stage inspection, 2026-12-18)

- The placement census pins `runs/placement-probe/ref/gcd.ref.def`:
  81,621 B, sha256
  `04772711e3caeaf74fd54d678d353c266ac33ad56632b979e07ec8ebd9ebbf3e`
  (`placement_probe_census.json` → `reference.def_bytes`/
  `def_sha256`). The scoping census (`census.json`) pins the tt
  Liberty (20,122,761 B `330aa943…`), cell LEF (671,072 B
  `47dadf84…`), nom TLEF (33,043 B `1e15a88b…`), and the final
  SDC `runs/probe/final/sdc/gcd.sdc` (8,503 B `c01130eb…`).
  **This worktree's `runs/` holds only `probe/` and
  `reader-probe/`** — `runs/placement-probe/` is absent, so the
  DEF direct input is currently missing and the first `artifacts`
  pass is expected to exercise the committed cascade
  (`placement_probe.sh artifacts` → its own cascade `probe.sh
  env`+`flow` only if its inputs miss → `placement_probe.sh
  ref`). That is the designed path — `placement_rerun` records
  it.
- The final SDC declares `create_clock -name core_clk -period
  5.0000 [get_ports {clk}]`, `set_propagated_clock`, and I/O
  delays — the same clock the sky130 measuring stick CTS'd.
- PDK root `$PDK_ROOT/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD`
  (`PDK_ROOT` default `~/.ciel`); container path `/pdk/...` in
  `ghcr.io/librelane/librelane:3.0.16` (same image/OpenROAD
  build `dcf36133…` as every prior gf180mcu probe).
- **gf180 buffer family verified at planning time** (the census
  re-parses, never hardcodes): all eight
  `gf180mcu_fd_sc_mcu7t5v0__clkbuf_{1,2,3,4,8,12,16,20}` exist as
  `MACRO` in the cell LEF and as `cell(...)` in the tt Liberty.
  `clkbuf_2` signal pins are `I` (input) / `Z` (output) in both
  files; the Liberty `pin(Z)` `function : "I"` — non-inverting.
- **grus-eda cts as-is is expected to fail loudly at buffer
  resolution** — recorded as an expectation, not a classification
  assumption. `CtsConfig::default()` hardcodes
  `sky130_fd_sc_hd__clkbuf_{8,4,2}` + root `clkbuf_16` and wire
  layer `met2` (`crates/grus-eda-core/src/cts/mod.rs`); gf180
  tech-DB macro names and `Metal2` (capitalized) differ. Inside
  `run_cts` (`cts/tree.rs`) the order is: config checks →
  **buffer-macro validation against `tech.macro_by_name`** →
  `WireRc::from_layer(tech, "met2")` → `clock_roots` → tree loop →
  `legalize_inserted_only` → `balance_clock_trees` →
  `repair_clock_levels` → census/`verify_legality`. Every stage
  error carries a `cts:`/`cts balance:`/`cts repair:` context —
  that context chain is the classifier's evidence.
- The `grus-eda cts` CLI is exactly `--tlef --lef --lib --def
  --sdc --def-out [--report]` (`crates/grus-eda/src/main.rs`
  `CtsArgs`); load order is `cts.load.lef` (tlef+lef) →
  `cts.load.liberty` → `cts.load.def` → `cts.load.sdc` →
  `cts.tree` (`run_cts`) → `cts.write.def` (`write_def_full`).
  `GRUS_PHASE_TIMING=1` prints `phase cts.*` stderr lines **only
  on the success path** (`timing::print_report` runs after
  `write_def`; a `?` early-return skips it) — on failure the
  per-load-phase evidence is the `lef: skipped N statements`
  stderr line (proof the tech-DB load completed) plus the
  anyhow error chain. Both are captured verbatim.
- The sky130 `generate_cts_ref.sh` step-A Tcl is the reference
  template: one clean-state OpenROAD process — `read_liberty`,
  `read_lef` ×2, `read_def`, `read_sdc`, pre-instance snapshot,
  `clock_tree_synthesis` + `repair_clock_nets` +
  `set_wire_rc -layer met2` + `estimate_parasitics -placement`,
  the report surface (`report_cts_config`, `report_cts`,
  `report_clock_skew -setup/-hold -digits 6`,
  `worst_clock_skew -setup/-hold`), a propagated-clock
  per-register-pin `arrival_max_rise` sweep, an odb inserted-
  instance census, clock-net HPWL arithmetic, scalar emission
  through a Tcl file, `write_def`. gf180 deltas: cell names
  `gf180mcu_fd_sc_mcu7t5v0__clkbuf_*`, `set_wire_rc -layer
  Metal2` (capitalized — the congestion probe's verified
  spelling), and `CTS-BEFORE`/`CTS-TIME` markers added for
  per-command completion evidence (same rationale as the DRT
  probe's markers).
- sky130 step B is a bash-heredoc Python assembler that `fail()`s
  on any unmatched expectation. The gf180 port **must not**
  inherit that: every expectation becomes a `parse_status` /
  `checks.*` record so a gf180 report-surface surprise is data,
  not a crash (`reference.md`).
- `tests/designs/gf180mcu/runs/` is gitignored (root
  `.gitignore` line 15) — `runs/cts-probe/` needs no new ignore
  rule. Tcl, logs, census text, scalars, and the post-CTS DEF
  never leave `runs/`; post-CTS DEFs are **never committed**.

## What runs vs what does not

**Runs** (see `harness.md`/`reference.md`/`probe.md`/
`comparison.md`/`census.md` for detail):

1. `artifacts` (host) — pin 5 inputs (3 PDK files + final SDC +
   `gcd.ref.def`) against two committed censuses; on any
   miss/mismatch run the committed `placement_probe.sh
   artifacts` then `placement_probe.sh ref` **exactly once
   each** (the placement artifacts phase itself cascades
   `probe.sh env`+`flow` as committed), re-hash, record
   `reused`/`regenerated`/`mismatch` per input. Never any
   probe's `census` phase.
2. `ref` (pinned container, own re-exec) — one clean-state
   OpenROAD process on the exact pinned inputs with the
   spec-fixed CTS invocation, the sky130 report surface, the
   inserted-instance census, clock-net HPWL arithmetic, and
   `write_def` to scratch.
3. `probe` (host) — `cargo build --release -p grus-eda` then
   exactly one as-is `grus-eda cts` invocation with the
   documented CLI flags on the same inputs; argv, exit code,
   runtime, stdout/stderr, first error verbatim, per-load-phase
   completion evidence, output presence/hash, build status.
4. `compare` (host; `comparison` accepted as alias) —
   `emit_cts_probe.py compare` parses the reference captures
   and the grus leg into `runs/cts-probe/compare/
   comparison.json` (asymmetric: golden summary vs blocker
   evidence; single-sided where only one leg produced a
   quantity).
5. `census` (host) — `emit_cts_probe.py census` writes the
   compact committed `cts_probe_census.json`, including the
   stdlib-only buffer-family census parsed from the pinned
   cell LEF + tt liberty.

**Explicitly not run** (must appear in `not_run` and the
results entry): STA endpoint golden on post-CTS output, any
STA at all, routing/DRT, DRC, antenna, IR-drop, multi-corner,
picorv32 scaling, production Rust/`Cargo.toml`/`Cargo.lock`/CI
changes, CTS parameterization of any kind, renamed-cell or
renamed-layer synthetic inputs, input mutation, extra CLI
flags, PDK data or large artifacts committed, modification of
`generate_cts_ref.sh` or any existing gf180mcu probe, any
probe's `census` subcommand, gf180mcu (other variants)/
sg13g2/multi-PDK support claims, OpenSTA.

## Files

- `tests/designs/gf180mcu/cts_probe.sh` — committed phase
  harness (`all|artifacts|ref|probe|compare|census`)
- `tests/designs/gf180mcu/emit_cts_probe.py` — path resolution,
  input pinning, ref/probe capture parsing, buffer-family
  census, comparison + census emission (stdlib-only)
- `tests/designs/gf180mcu/cts_probe_census.json` — committed
  compact census (written by the emitter after a real run)
- `tests/designs/gf180mcu/runs/cts-probe/` — gitignored
  scratch Tcl/logs/census text/scalars/post-CTS DEFs/JSONs
- `tests/designs/README.md` — gf180mcu committed-file list +
  measurement-only scope statement update
- `docs/results/2026-12.md` — one dated verification entry
- `docs/results.md` — "Latest dated entries" line + 2026-12
  month count
- `kurena/tasks/pdk-gf180-cts-probe/design/` — these documents;
  `census.md` gains a measured-results appendix at implement
  time
