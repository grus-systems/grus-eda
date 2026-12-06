# api — CLI surface

All changes are in `crates/grus-eda/src/main.rs`. No
`grus-eda-core` changes: the preset expands to existing
`MazeConfig` fields, so `crates/grus-eda-core/` stays untouched
(goal.md hard constraint — expansion in the CLI layer).

## New enum (next to `RipupArg`/`OccArg`, ~L918–953)

```rust
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum PresetArg {
    /// `--res-hist-step 4 --ripup-mode displacer` — the measured
    /// s4+displacer posture (`docs/results.md` 2026-12-06).
    Quality,
}

impl PresetArg {
    /// The exact argv the preset stands for. `4` is a literal, not
    /// `maze::RES_HIST_STEP` — the preset is bound to the measured
    /// posture and must not silently track a re-measured K2 pick
    /// (same rule as `s4_leg_for`, tests/drt.rs ~L1567).
    fn posture(self) -> (u32, RipupArg) {
        match self {
            PresetArg::Quality => (4, RipupArg::Displacer),
        }
    }
}
```

`PartialEq, Eq` are needed for `assert_eq!` in parse tests
(`RipupArg` already derives them).

## New `DrtArgs` field

```rust
#[arg(
    long,
    value_enum,
    conflicts_with_all = ["res_hist_step", "ripup"],
    help = "Named routing posture — `quality` is exactly \
            `--res-hist-step 4 --ripup-mode displacer`, the measured \
            s4+displacer posture (docs/results.md 2026-12-06: \
            unrouted nets -35%..-83% at 3.6-7.3x route_ms; DRC/antenna \
            regresses on aes/jpeg-scale designs — keep opt-in there). \
            The preset IS those flags: combining it with \
            --res-hist-step/--ripup-mode is a parse error."
)]
preset: Option<PresetArg>,
```

Notes:

- `conflicts_with_all` takes **clap arg ids = field names**:
  `"res_hist_step"` and `"ripup"` — *not* `"ripup-mode"` (that is
  the `long`, not the id). Wrong ids fail loudly at parse-build
  time, but get them right.
- Conflict is declared on `preset` only; clap's conflict gather is
  bidirectional (`validator.rs` `gather_conflicts` checks both
  directions), so `--res-hist-step 4 --preset quality` errors just
  like `--preset quality --res-hist-step 4`.
- `default_value_t` args are exempt: `validate_conflicts` iterates
  only `check_explicit(&ArgPredicate::IsPresent)` matches, so the
  defaulted `res_hist_step`/`ripup` do not conflict with a bare
  `--preset quality` (verified in clap_builder 4.6.7 source).
- Repeating `--preset` errors (no `args_override_self`) — correct:
  two presets is meaningless.

## Expansion point — `Commands::Drt` arm (~L2874–2917)

Current code converts `args.ripup` → `RipupMode` at ~L2878 and
feeds `args.res_hist_step` into `MazeConfig` at ~L2912. Replace with
a single resolution before the `MazeConfig` literal:

```rust
// `--preset` is sugar for an exact measured argv; clap's
// conflicts_with_all guarantees the explicit knobs carry only
// their defaults whenever it is set, so the preset values replace
// them wholesale.
let (res_hist_step, ripup_arg) = match args.preset {
    Some(preset) => preset.posture(),
    None => (args.res_hist_step, args.ripup),
};
let ripup = match ripup_arg {
    RipupArg::BothParties => grus_eda_core::drt::RipupMode::BothParties,
    RipupArg::Displacer => grus_eda_core::drt::RipupMode::Displacer,
    RipupArg::ResHist => grus_eda_core::drt::RipupMode::ResHistOnly,
};
```

and `MazeConfig { …, res_hist_step, …, ripup }` uses the resolved
locals (the existing `res_hist_step: args.res_hist_step` field
becomes `res_hist_step`).

Everything downstream — `route_nets_with_progress`, `apply_routes`,
`write_routed_def`, self-DRC — is untouched; the preset can only
move `MazeConfig` through the two resolved fields.

## Help-text touch-ups (same edit, keep short)

- `--res-hist-step` help (~L1037): append a clause pointing at the
  preset, e.g. `— bundled with --ripup-mode displacer as
  --preset quality`.
- `--ripup-mode` help (~L1085): same one-clause pointer.
- The `docs/e6-drt.md` §8 CLI synopsis gains `[--preset quality]`
  (see docs.md).

## Semantics table (what parses / what it means)

| argv | result |
|---|---|
| `--preset quality` | `res_hist_step=4`, `ripup=Displacer`; all other knobs default |
| `--preset quality --max-iters 2` | OK — the jpeg `capped@2` posture shape |
| `--preset quality --occ disabled` | OK — `OccMode::Disabled` makes res-hist a documented no-op and degenerates every ripup mode to failed-only; combination is inert-but-defined |
| `--preset quality --no-wave-steer` | OK — offer table absent → attach-blocker extension inert; res-hist edge pricing still applies in soft iters |
| `--preset quality --res-hist-step 4` | **parse error** (conflict — even though the value agrees; the preset IS the flags) |
| `--preset quality --ripup-mode displacer` | **parse error** (same) |
| `--preset quality --res-hist-step 0` | **parse error** (explicit presence conflicts regardless of value) |
| `--preset bogus` | **parse error** — value_enum lists `quality` |
| `--preset quality --preset quality` | **parse error** — arg not repeatable |

## Files

- `crates/grus-eda/src/main.rs`
