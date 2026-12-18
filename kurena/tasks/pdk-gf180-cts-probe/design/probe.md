# grus-eda leg — one as-is `grus-eda cts` invocation

Host phase (`cts_probe.sh probe`): build once, run once, on
the **exact same pinned inputs** as the reference leg. No
input mutation, no renamed cells/layers, no extra flags.

## Sequence

1. `invalidate_probe()`; ensure `probe/` exists.
2. `(cd "$REPO_ROOT" && cargo build --release -p grus-eda)`
   → `probe/cargo-build.{log,exit}` (exit recorded even on
   failure; a failed build still lets `emit_cts_probe.py
   probe` run so the leg records `build.status:"failed"`
   rather than vanishing).
3. `python3 emit_cts_probe.py probe`:
   - Guards → `not_ran` records (never fake a run):
     - `probe/cargo-build.exit` missing → `not_ran:
       cargo_build_missing`
     - build exit ≠ 0 → `not_ran: cargo_build_failed`
     - `GRUS` binary (`target/release/grus-eda`,
       overridable via `GRUS_EDA_BIN`) missing →
       `not_ran: binary_missing`
     - any of the 5 pinned inputs missing/mismatched per
       `artifacts.json` → `not_ran: inputs_unavailable`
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
  "--def-out", probe/gcd.cts.ours.def,
  "--report",  probe/cts.report.json,
]
env: GRUS_PHASE_TIMING=1   (plus inherited environment)
timeout: 900 s
stdout → probe/cts.stdout.log
stderr → probe/cts.stderr.log
```

   - Record → `probe/cts.json`:
     `{ran:true, argv, exit_code, timed_out, runtime_ms,
     build:{status, exit_code, log_path},
     logs:{stdout, stderr}, record_path, completed,
     metrics:{...}, load_phases:{...}, warnings,
     first_error, out_def:{path,present,bytes,sha256},
     report:{path,present,bytes,sha256}}`.
   - Post-run: hash `probe/gcd.cts.ours.def` and
     `probe/cts.report.json` if present; absence is data
     (`present:false`), not an error.

`--sdc` is included because `CtsArgs` exposes it and the
spec's flag list includes it; it feeds `clock_roots`
(`cts/tree.rs`) — without it the clock cannot resolve to a
port-driven net and the leg would fail at clock
identification for the wrong reason. This is the documented
CLI, not an extra flag.

## Evidence captured

- **argv** — the exact list above, recorded verbatim.
- **exit code / runtime** — `subprocess` returncode +
  monotonic timing; `timed_out:true` on `TimeoutExpired`
  (partial logs still captured).
- **stdout/stderr** — full text files; the census excerpt
  list takes verbatim `first_error` + up to the cap of
  WARNING/ERROR lines.
- **first error verbatim** — extraction order:
  1. anyhow `Error:`/`error:`/`failed` lines in stderr
     (the `run_cts`/`read_*` chain prints `Error: ...`
     with `{:#}`-style context chains — capture the full
     chain, not just the leaf);
  2. `CTS:` summary line absent + nonzero exit → the
     deepest `cts:`-context line;
  3. fallback: last non-empty stderr line.
  Stored as `first_error` (string) + `first_error_source`.
- **per-load-phase completion evidence** — two channels:
  - `load_phases` parsed from `GRUS_PHASE_TIMING=1` stderr
    lines `phase cts.load.lef` / `cts.load.liberty` /
    `cts.load.def` / `cts.load.sdc` / `cts.tree` /
    `cts.write.def` **with elapsed ms**. Honest caveat
    recorded in the census: these lines print only on the
    success path (`timing::print_report` runs after
    `write_def`); on early `?` returns they are absent.
    Absence is recorded as `load_phases.observed:false`
    with the explanation, not treated as proof of failure
    position.
  - Independent evidence on failure: the
    `lef: skipped N statements` stderr line proves the
    tech-DB/LEF load completed; the anyhow chain's context
    prefix (`cts:`, `lef:`, `def:`, `liberty:`, `sdc:`)
    identifies which stage raised.
- **output presence/hash** — `--def-out` and `--report`
  files hashed if produced; the spec-fixed invocation
  writes the DEF only on success (CTS runs before
  `write_def`), so a tree-stage failure legitimately
  produces neither.
- **build status** — `cargo-build.exit` + binary
  presence/version (`grus-eda --version` is **not** run —
  not in the spec; the binary hash/mtime is not needed,
  `cargo build` log is the record).

## Metrics parsed from outputs (when produced)

- `CTS: design=... clock=... buffers=... depth=... sinks=...
  clock-net HPWL=... um` stdout summary → `metrics.cts_line`
  (regex-parsed fields; the line is emitted after
  `run_cts`+`write_def` succeed).
- `cts.report.json` (the `--report` `CtsReport` struct):
  `design`, `clock`, `cts_root_buf`, `cts_buf_list`,
  `inserted_instances`, `tree_buffers` (map), `dummy_loads`,
  `clock_subnets`, `sinks`, `tree_depth`,
  `avg_sink_wirelength_um`, `clock_net_wirelength_um`,
  `clock_net_wirelength_basis`, `def_components`,
  `def_signal_nets` — projected verbatim into
  `metrics.report` with per-field presence flags.
- These are the **only** quantities eligible for
  two-sided comparison with the reference leg
  (`comparison.md`); everything else is single-sided
  blocker evidence.

## What is deliberately not done

- No `--buf-list`/`--root-buf`/`--wire-layer` flags (they do
  not exist; adding them would violate "as-is").
- No retry, no input copying/renaming, no env vars beyond
  `GRUS_PHASE_TIMING=1` (documented diagnostic, not a
  behavior change).
- No post-processing of the output DEF; the report JSON is
  consumed read-only.
- No production Rust changes to make the leg pass — the
  expected failure is the measurement.
