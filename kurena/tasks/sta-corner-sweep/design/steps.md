# sta-corner-sweep — implementation steps

Two commits. Order matters: the refactor lands and is verified alone before
the feature touches it.

## Commit 1 — `refactor:` extract the STA compute path

No version bump (no functional change).

1. In `crates/grus-eda/src/main.rs`, move the block of the `Commands::Sta`
   arm from `let mode = match (args.parasitics, ...)` through
   `let report = match (&lib_hold_db, ...) { ... }` into

   ```rust
   struct StaComputation {
       report: grus_eda_core::sta::StaReport,
       mode: &'static str,
       elapsed_ms: f64,
   }

   fn sta_compute(args: &StaArgs) -> anyhow::Result<StaComputation>
   ```

   `t0`/`elapsed` become `elapsed_ms` inside the struct. Everything the
   block used (`args`, `load_lef_tech_db`, `compute_parasitics` closure,
   `spef_out` write, pd-check warning) moves verbatim — this is a move,
   not a rewrite.

2. The `Commands::Sta` arm becomes:

   ```rust
   Commands::Sta(args) => {
       let StaComputation { report, mode, elapsed_ms } = sta_compute(args)?;
       // ...existing println!/json/strict/timing tail, `report`/`mode`/
       // `elapsed_ms` bound by the destructure; `args.paths`, `args.json`,
       // `args.strict` still read off `args`
   }
   ```

3. **Verify before committing**: build, then run `grus-eda sta` on
   `tests/designs/gcd/gcd.placed.def` + `gcd.sdc` (zero wire and
   `--spef tests/designs/gcd/gcd.routed.spef`) against a binary built from
   the pre-refactor tree and `diff` the stdout — must be byte-identical.
   This is the "existing `sta` behavior unchanged" evidence; record the
   diff result in the commit message.

## Commit 2 — `feat:` sta-sweep + docs + version bump (`0.17.1` → `0.17.2`)

All in `crates/grus-eda/src/main.rs` unless noted.

1. `Commands::StaSweep(StaSweepArgs)` variant after `Sta`,
   `#[command(name = "sta-sweep")]`; `StaSweepArgs` per `api.md` (explicit
   fields, `#[derive(Args)]`).
2. `CornerTable`/`CornerSpec` serde types (`deny_unknown_fields`) +
   `load_corner_table(path) -> Result<CornerTable>` doing the validation
   list in `api.md`.
3. `effective_sta_args(base: &StaSweepArgs, corner: &CornerSpec) -> StaArgs`
   implementing the inheritance table in `api.md`.
4. `CornerRow`/`SweepReport` serde types per `api.md`; helpers
   `finite_or_none(f32) -> Option<f32>` for the JSON null guard, and
   `worst_corners(&[CornerRow]) -> WorstCorners` (argmin per metric,
   file-order tiebreak, skipping error/null rows).
5. `format_sweep_table(&[CornerRow], &WorstCorners) -> String` producing
   the markdown pipe table + `worst:` line; print it with `print!`.
6. The `Commands::StaSweep` arm:

   ```
   let table = load_corner_table(&args.corners)?;
   let mut rows = Vec::with_capacity(table.corners.len());
   for c in &table.corners {
       let eff = effective_sta_args(&args, c);
       let t = Instant::now();
       match sta_compute(&eff) {
           Ok(comp) => rows.push(CornerRow::from_result(c, &eff, &comp, t.elapsed())),
           Err(e) => rows.push(CornerRow::from_error(c, &eff, e)),   // continue
       }
   }
   print!("{}", format_sweep_table(&rows, &worst));
   if let Some(p) = &args.json { write SweepReport JSON }
   if args.strict && rows.iter().any(|r| !r.skipped_clean) { bail!(...) }
   if rows.iter().any(|r| r.error.is_some()) { bail!("N corner(s) failed: ...") }
   if timing::enabled() { timing::print_report(); }
   ```

   **Error policy — continue, don't fail fast**: a corner whose lib/SPEF/SDC
   is bad records an `error` row and the sweep keeps going, so one typo'd
   path doesn't hide the other 15 corners' numbers. The table and JSON are
   still emitted; the command exits non-zero afterwards naming the failed
   corners. Determinism is unaffected (same inputs ⇒ same rows). This is
   ~15 lines over fail-fast and the right QoL trade-off for a signoff
   iteration tool; `--strict` composes on top independently. Error rows
   carry `skipped_clean: true` (vacuous — there is no run to judge) so the
   strict check only evaluates successful corners; `wall_ms` still records
   the elapsed attempt.

7. Tests in the existing `#[cfg(test)] mod tests` (no PDK needed):
   - `sta-sweep` clap parsing: required flags enforced, `--json` accepted.
   - `load_corner_table`: minimal table, per-field overrides vs. inherited
     defaults (assert on `effective_sta_args` output), `deny_unknown_fields`
     rejection, empty `corners`, empty/duplicate `name`, missing file.
   - `worst_corners`: synthetic rows — argmin per metric, file-order tie,
     error/null rows excluded.
   - `format_sweep_table`: contains each corner name, the `worst:` line,
     and renders an error row without panicking.
   Per-corner real runs are covered by the manual validation below, not by
   a PDK-dependent unit test (consistent with the binary crate having no
   PDK-fixture tests today).

8. Docs:
   - `docs/e3-sta.md`: new short subsection (end of Section 1 area or a
     `###` under the usage discussion) documenting `sta-sweep`, the corner
     table schema, inheritance semantics, per-corner-error policy, and that
     paths in the table are CWD-relative. Cross-link the aggregate JSON
     fields.
   - `docs/results.md`: dated entry per `validation.md`.
   - `Cargo.toml`: `[workspace.package] version` `0.17.1` → `0.17.2`
     (feature addition, 0.x ⇒ patch).

## Non-goals (do not grow)

- No parallelism (`rayon`/threads) — sequential loop, wall time honest.
- No result cache, no database, no scheduling/retry.
- No per-corner `--paths`, `--spef-out`, `domains`, histogram, or
  pulse-width columns in the aggregate (run `sta` for those).
- No `grus-eda-core` changes.
- No changes to `status.md`/`roadmap.md` (release-notes concern).
