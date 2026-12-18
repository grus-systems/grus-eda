# Ours leg — one as-is `grus-eda cts` invocation (gf180 flag surface)

Host phase (`cts_quality_probe.sh ours`): build once, run
once, on the **exact same pinned inputs** as the reference
analysis leg's upstream (`gcd.ref.def` + final SDC + the
three PDK files). No input mutation. The difference from
`pdk-gf180-cts-probe`'s leg is the flag surface: that probe
ran the bare `CtsConfig::default()` sky130 invocation and
measured the buffer-resolution blocker; the
`cts-cli-params`/`cts-dummy-params` tickets have since
exposed the knobs, and the goal fixes the gf180mcuD
invocation below. **A failure here is evidence, recorded,
not fixed** — no retry, no tuning, no extra flags.

## Sequence

1. `invalidate_ours()`; ensure `ours/` exists.
2. `(cd "$REPO_ROOT" && cargo build --release -p grus-eda)`
   → `ours/cargo-build.{log,exit}` (exit recorded even on
   failure; a failed build still lets
   `emit_cts_quality_probe.py ours` run so the leg records
   `build.status:"failed"` rather than vanishing).
3. `python3 emit_cts_quality_probe.py ours`:
   - Guards → `not_ran` records (never fake a run):
     - `ours/cargo-build.exit` missing → `not_ran:
       cargo_build_missing`
     - build exit ≠ 0 → `not_ran: cargo_build_failed`
     - `GRUS` binary (`target/release/grus-eda`,
       overridable via `GRUS_EDA_BIN`) missing →
       `not_ran: binary_missing`
     - any of the 5 inputs this leg consumes (3 PDK
       files + final SDC + `gcd.ref.def`) missing per
       `artifacts.json` → `not_ran: inputs_unavailable`
       (the 6th pinned input, `gcd.cts.def`, is
       analyze-only — its absence skips the ref analysis
       leg, not this one)
   - Else **exactly one** `subprocess.run`:

```
argv = [
  <grus-eda binary>,
  "cts",
  "--tlef",   <cell tlef host path>,
  "--lef",    <cell lef host path>,
  "--lib",    <tt liberty host path>,
  "--def",    runs/placement-probe/ref/gcd.ref.def,
  "--sdc",    runs/probe/final/sdc/gcd.sdc,
  "--def-out", ours/gcd.cts.ours.def,
  "--report",  ours/cts.report.json,
  "--root-buf", "gf180mcu_fd_sc_mcu7t5v0__clkbuf_16",
  "--buf-list", "gf180mcu_fd_sc_mcu7t5v0__clkbuf_8 gf180mcu_fd_sc_mcu7t5v0__clkbuf_4 gf180mcu_fd_sc_mcu7t5v0__clkbuf_2",
  "--wire-layer", "Metal2",
  "--dummy-cells", "gf180mcu_fd_sc_mcu7t5v0__clkbuf_1 gf180mcu_fd_sc_mcu7t5v0__clkbuf_2 gf180mcu_fd_sc_mcu7t5v0__clkbuf_4 gf180mcu_fd_sc_mcu7t5v0__clkbuf_8 gf180mcu_fd_sc_mcu7t5v0__clkbuf_16 gf180mcu_fd_sc_mcu7t5v0__clkinv_2 gf180mcu_fd_sc_mcu7t5v0__inv_4",
]
env: GRUS_PHASE_TIMING=1   (plus inherited environment)
timeout: 900 s
stdout → ours/cts.stdout.log
stderr → ours/cts.stderr.log
```

   `--max-loads` is **not** passed — the spec-fixed
   surface omits it, so `CtsConfig::default().max_loads`
   (8) applies; the argv record is the provenance.
   `--buf-list`/`--dummy-cells` values are single
   whitespace-separated strings (the CLI splits on
   commas/whitespace; `parse_cts_buf_list`/
   `parse_cts_dummy_cells`).
   - Record → `ours/cts.json`: same schema as the cts
     probe's `cts.json` (`{ran, argv, exit_code,
     runtime_ms, timed_out, build, logs, record_path,
     completed, metrics, load_phases, warnings,
     first_error, first_error_source, out_def, report}`)
     — reuse `emit_cts_probe.not_ran_record` /
     `cts_first_error` / `parse_cts_stdout` /
     `parse_load_phases` / `parse_report_json` by import.
   - Post-run: hash `ours/gcd.cts.ours.def` and
     `ours/cts.report.json` if present; absence is data
     (`present:false`), not an error.

## Parameter substitutions vs `CtsConfig::default()`

Recorded in the census (`comparison.md` →
`substitutions`), not hidden in argv alone:

| Parameter | sky130 default | This leg |
|---|---|---|
| `root_buf` | `sky130_fd_sc_hd__clkbuf_16` | `gf180mcu_fd_sc_mcu7t5v0__clkbuf_16` |
| `buf_list` | `sky130_fd_sc_hd__clkbuf_{8,4,2}` | `gf180mcu_fd_sc_mcu7t5v0__clkbuf_{8,4,2}` |
| `wire_layer` | `met2` | `Metal2` (LEF-exact case) |
| `dummy_cells` | `sky130_fd_sc_hd__clkbuf_{1,2,4,8,16}` + `clkinv_2` + `inv_6` | `gf180mcu_fd_sc_mcu7t5v0__clkbuf_{1,2,4,8,16}` + `clkinv_2` + **`inv_4`** |

The spec-required record: **`inv_4` substitutes for
sky130's `inv_6`, which gf180mcuD does not carry** —
`gf180mcu_fd_sc_mcu7t5v0__inv_4` is the strongest
inverting dummy candidate present in the pinned cell
LEF/Liberty (verified by the `clock_cell_family` census,
`census.md`). Every substitution is a documented flag
value, not an input mutation.

## Evidence captured

- **argv** — the exact list above, recorded verbatim.
- **exit code / runtime** — `subprocess` returncode +
  monotonic timing; `timed_out:true` on `TimeoutExpired`
  (partial logs still captured).
- **stdout/stderr** — full text files; the census excerpt
  list takes verbatim `first_error` + up to the cap of
  WARNING/ERROR lines.
- **first error verbatim** — same extraction order as the
  cts probe: anyhow `Error:`/`error:`/`panicked` lines →
  deepest `cts:`-context line → last non-empty stderr
  line; stored as `first_error` + `first_error_source`.
- **per-load-phase completion evidence** —
  `load_phases` parsed from `GRUS_PHASE_TIMING=1` stderr
  `phase cts.*` lines **with elapsed ms**, same honest
  caveat: they print only on the success path; absence is
  recorded as `load_phases.observed:false`, not treated
  as proof of failure position. Independent evidence on
  failure: the `lef: skipped N statements` stderr line +
  the anyhow chain's context prefix.
- **output presence/hash** — `--def-out` and `--report`
  hashed if produced; the DEF is written only on success.
- **build status** — `cargo-build.exit` + binary
  presence.

## Metrics parsed from outputs (when produced)

- `CTS: design=... clock=... buffers=... depth=... sinks=...
  clock-net HPWL=... um` stdout summary → `metrics.cts_line`
  (reuse `parse_cts_stdout`).
- `cts.report.json` (`CtsReport`): `design`, `clock`,
  `cts_root_buf`, `cts_buf_list`, `inserted_instances`,
  `tree_buffers`, `dummy_loads`, `clock_subnets`, `sinks`,
  `tree_depth`, `avg_sink_wirelength_um`,
  `clock_net_wirelength_um`, `clock_net_wirelength_basis`,
  `def_components`, `def_signal_nets` — projected verbatim
  with per-field presence flags (reuse
  `parse_report_json`).

These ours-leg quantities are **construction** evidence —
they describe the tree grus-eda built. The **quality**
quantities (skew, latency, WNS/TNS, legality) come only
from the analyze leg on `ours/gcd.cts.ours.def`; the two
channels are kept distinct in `comparison.md` (a report
count and a DEF-level census can disagree — both are
recorded, never merged silently).

## What is deliberately not done

- No `--max-loads` (spec surface omits it → default).
- No retry, no input copying/renaming, no env vars beyond
  `GRUS_PHASE_TIMING=1`.
- No post-processing of the output DEF; the report JSON is
  consumed read-only.
- No production Rust changes to make the leg pass — a
  failure is the measurement.
