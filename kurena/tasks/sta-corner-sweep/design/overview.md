# sta-corner-sweep — overview

Thin multi-corner wrapper around `grus-eda sta`: a corner table in, one
aggregated WNS/TNS table out. Sweep = loop + aggregate; no scheduling, no
caching, no result database.

## Decision: CLI subcommand, in-process

**`grus-eda sta-sweep`** — a new subcommand, not a script and not a flag on
`sta`.

- **vs. committed script**: the spec prefers the subcommand when arg plumbing
  is small, and it is — every `StaArgs` field maps 1:1 onto a corner-table
  override. A script would still spawn N processes and parse N `--json`
  dumps; the in-process loop reuses the typed `StaReport` directly and adds
  unit-testable schema/aggregation code. No new crate deps either way, but
  the subcommand keeps the single-binary UX.
- **vs. `sta --corner <file>`**: folding the sweep into `sta` makes `--lib`
  conditionally optional and overloads every existing flag's meaning. A
  sibling subcommand keeps `sta`'s CLI contract untouched.
- **vs. subprocess fan-out** (`current_exe()` + N `sta` invocations): no
  precedent for spawning in this codebase, costs N× startup+LEF parse, and
  needs temp files for `--json`. Rejected.

## Mechanism

The body of the `Commands::Sta` arm — everything from the parasitics-mode
check through `let report = ...` (main.rs ~1224–1379) — is extracted into

```rust
struct StaComputation {
    report: grus_eda_core::sta::StaReport,
    mode: &'static str,      // "zero wire" | "placement RC" | "SPEF" | "guide RC"
    elapsed_ms: f64,         // analysis-phase time, same value sta prints today
}

fn sta_compute(args: &StaArgs) -> anyhow::Result<StaComputation>
```

`Commands::Sta` destructures the result and its printing/`--json`/`--strict`
tail is unchanged, so existing `sta` behavior is preserved by construction.
The sweep calls `sta_compute` once per corner with an effective `StaArgs`
built from the shared flags plus that corner's overrides — each corner is
therefore literally the same computation `grus-eda sta` performs (same
loads, same setup+hold merge, same warnings on stderr).

Nothing is shared between corners: LEF/DEF/SDC/liberty are re-read per
corner exactly as N manual invocations would. That is deliberate — it is
the honest wall time a user would pay, and it keeps the sweep a pure
composition of the existing command. Sharing `tech_db` across corners is a
possible later optimization, explicitly out of scope ("no caching layer").

## Why main.rs only

`grus-eda-core` needs no changes: `StaReport` is already `Serialize`,
`merge_corner_reports`/`run_sta_*` are already `pub use`d through
`sta::mod`, and the corner-table/aggregate types are CLI-surface concerns
that belong next to `StaArgs` in the binary crate. `grus-eda-core` is not
touched.

## Files

- `crates/grus-eda/src/main.rs`
- `Cargo.toml` (workspace version bump, feat commit only)
- `docs/e3-sta.md` (short `sta-sweep` section: schema + semantics)
- `docs/results.md` (dated entry with the real-corner aggregate table)
- `kurena/tasks/sta-corner-sweep/design/` (these documents)
