# api — CLI opt-out pair and the `MazeConfig::default()` flip

Surface changes for `drt-wave-steer-default`. Signatures and call
sites follow `model.md`/`tests.md`; this file fixes the *shape* of
the change. All paths repo-relative.

## CLI (`crates/grus-eda/src/main.rs`)

### Flag pair — `self_drc`/`no_self_drc` idiom

`DrtArgs` gains a `no_wave_steer` bool beside the existing
`wave_steer` bool, wired as a mutual `overrides_with` pair so the
**last flag on the command line wins** (the proven
`self_drc`/`no_self_drc` pattern at `main.rs` ~L984–998):

```rust
#[arg(
    long,
    overrides_with = "no_wave_steer",
    help = "(default) Attach-cost-aware wave steering — price \
            attach-node entry inside the maze wave \
            (docs/e6-negotiation.md §3.4)"
)]
wave_steer: bool,

#[arg(
    long,
    overrides_with = "wave_steer",
    help = "Opt out of wave steering — reproduces the pre-default \
            OFF route byte-identically (docs/e6-negotiation.md §3.4)"
)]
no_wave_steer: bool,
```

`--wave-steer` is kept (not folded away): existing scripts and docs
pass it, and as the override partner it makes the pair self-documenting
in `--help`. With mutual `overrides_with`, at most one of the two is
`true` after parse — the later flag resets the earlier to `false`.

### Resolution — the `MazeConfig` literal (~L2889)

```rust
wave_steer: args.wave_steer || !args.no_wave_steer,
```

Truth table (post-`overrides_with` state):

| argv tail | `wave_steer` | `no_wave_steer` | resolved |
|---|---|---|---|
| *(neither)* | false | false | **true** (new default) |
| `--wave-steer` | true | false | true |
| `--no-wave-steer` | false | true | false (opt-out) |
| `--wave-steer --no-wave-steer` | false | true | false (last wins) |
| `--no-wave-steer --wave-steer` | true | false | true (last wins) |

`args.wave_steer ||` is kept (rather than bare `!args.no_wave_steer`)
so the resolution reads as "explicit-on OR not-explicit-off" — robust
even if a future arg shape bypasses the override reset.

### Help-text updates (steering is default, not opt-in)

- `wave_steer` help: "(default) …" prefix (above).
- `no_wave_steer` help: opt-out wording (above).
- `attach_block_price` help: drop "for --wave-steer" → "Last-resort
  attach-entry price for wave-steer offer pricing … (dead config
  under `--no-wave-steer`; sweep knob)".
- `steer_surcharge` help: "Attach-surcharge normalization for wave
  steering — `relative-min` (default) … `absolute` reproduces the
  unbounded steered route; dead config under `--no-wave-steer`".

### `cli_drt_parses` additions (`main.rs` ~L3495)

Mirror the `self_drc` block: parse `base` + each flag alone and both
orders; assert the post-override bool pair. Also assert a bare `drt`
argv leaves `no_wave_steer == false` (the resolved default is a
`MazeConfig` concern, not a parse concern — same posture as
`self_drc`).

## Library (`crates/grus-eda-core/src/drt/maze.rs`)

### `MazeConfig::default()` — the flip

```rust
wave_steer: true,   // was false
```

Field doc (~L117–121) rewritten: shipped default is the bounded
steered mode (`RelativeMin`); `false` — reachable via
`--no-wave-steer` or explicit config — reproduces the pre-flip OFF
route byte-identically (`0xb5e6912dae8f0634` gcd /
`0x1fd7693db8b786c4` picorv32). `SteerSurcharge` doc already calls
`RelativeMin` "the shipped steered mode" — stays accurate.

`OccMode::Disabled` byte-identity is structural, not config: the
offer-table gate `(wave_steer && mode == OccMode::Enabled)` at
`maze.rs` ~L4164 means `wave_steer:true` under `Disabled` still
never builds the table — `GCD_OCC_OFF_DIGEST` (`0xb774792adf87d13e`)
holds unchanged.

### Unchanged signatures

- `route_one_net` / `route_prepared` / `extend_once` /
  `attach_surcharge_table` — no signature changes; they already
  take `wave_steer`/`steer_surcharge`.
- `probe_unrouted` / `probe_net` (`probe.rs` ~L333/L409) — already
  take `wave_steer`, `attach_block_price`, `steer_surcharge`;
  callers mirror `leg.cfg.*` (see `tests.md` §3).

## Version

`Cargo.toml` `[workspace.package] version`: `0.17.9` → `0.18.0` in
the flip commit (`decision.md` §4 — minor per the 0.x breaking-change
rule; the default flip changes CLI output and `MazeConfig::default()`
consumer behavior).

## Explicit non-changes

- No new public types; `SteerSurcharge`, `OccMode`, `RipupMode`
  untouched.
- `ATTACH_BLOCK_PRICE`, `RES_HIST_STEP_DEFAULT`, `MAX_ITERS` unchanged.
- `--steer-surcharge absolute` remains the unbounded-steered
  reproduction escape; `--no-wave-steer` is the OFF reproduction.
- No golden/probe literal is re-pinned without a measured source —
  `tests.md` cites the committed log per value.

## Files

- `crates/grus-eda/src/main.rs` — flag pair, `MazeConfig` literal,
  help text, `cli_drt_parses`
- `crates/grus-eda-core/src/drt/maze.rs` — `Default` impl + field doc
- `Cargo.toml`, `Cargo.lock` — `0.18.0`
- `crates/grus-eda-core/tests/drt.rs` — see `tests.md`
