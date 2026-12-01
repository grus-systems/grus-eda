# api — knob plumbing and test-side leg surface

Two small surfaces: (1) `attach_block_price` as a real knob
(`MazeConfig` + CLI + probe mirror), (2) shared steered
`RoutedLeg`s so census/probe/determinism tests share one route
execution. Everything else is unchanged — `wave_steer` semantics,
the offer-table build gate (`wave_steer && mode == Enabled`), and
all pinned literals stay exactly as shipped.

## 1. `attach_block_price` — MazeConfig → route → probe → CLI

`crates/grus-eda-core/src/drt/maze.rs`:

```rust
pub struct MazeConfig {
    // …existing fields unchanged…
    pub wave_steer: bool,
    /// Last-resort attach-entry price inside the `wave_steer`
    /// offer table — the value `attach_offer` returns when a node
    /// offers no admissible §3.2 candidate, and the threshold
    /// `extend_once` counts as `steer_blocked`. `ATTACH_BLOCK_PRICE`
    /// is the shipped value; `--attach-block-price` overrides for
    /// sweeps (`docs/results.md` pick).
    pub attach_block_price: u32,
}
```

`MazeConfig::default()` sets `attach_block_price: ATTACH_BLOCK_PRICE`
(the existing `pub const`, unchanged at `1 << 16`). Struct stays
`Clone, Copy`.

Plumbing (all `pub(crate)`/private — no public API break except
`probe_unrouted`, noted below):

| site | change |
|---|---|
| `attach_offer` (~L4161) | gains trailing `block_price: u32`; final return `if admissible { best } else { block_price }` (was the const) |
| `route_one_net` (~L3334) | gains trailing `attach_block_price: u32`; forwards to `attach_offer` in the offer-table build and to `extend_once` |
| `NetRun::extend_once` (~L3163) | gains `attach_block_price: u32`; `steer_blocked` check becomes `w[v] == attach_block_price` (was the const) |
| `route_prepared` call sites (~L5874 hard, ~L5943 soft) | pass `cfg.attach_block_price` |
| maze.rs unit-test call sites of `attach_offer`/`extend_once`/`route_one_net` | pass `ATTACH_BLOCK_PRICE` except the new non-default pin (`tests.md` §3) |

`crates/grus-eda-core/src/drt/probe.rs` — the probe must mirror the
route leg's price or its wave reach diverges for reasons unrelated
to negotiation (the `api.md` §6 argument from `drt-wave-steer`
applies verbatim):

| site | change |
|---|---|
| `probe_unrouted` (~L333) | gains trailing `attach_block_price: u32`, forwarded to `probe_net` |
| `probe_net` (~L405) | gains the param, forwarded as `route_one_net`'s trailing arg |
| `tests/drt.rs` probe call sites (~L2782, 2858, 2862, 2899, 3026, 3034) | pass `ATTACH_BLOCK_PRICE` — every existing leg runs the shipped value |

`probe_unrouted` is `pub`: the new trailing param is a source-level
break for external callers, same class as the `wave_steer` param
`drt-wave-steer` added in the same patch series — accepted under
the workspace's 0.x patch convention (recorded in the commit
message). The probe/route mirror argument is
`kurena/tasks/drt-wave-steer/design/api.md` §6 — offers degenerate
to `0`/block-price under probe occupancy (no foreign marks), so
clean-vs-immovable steering still applies and the price must match
the route leg's.

`crates/grus-eda/src/main.rs` — `DrtArgs` gains, beside
`--wave-steer` (~L844):

```rust
#[arg(
    long,
    default_value_t = grus_eda_core::drt::maze::ATTACH_BLOCK_PRICE,
    help = "Last-resort attach-entry price for --wave-steer offer \
            pricing (docs/e6-negotiation.md §3.4; sweep knob)"
)]
attach_block_price: u32,
```

The `MazeConfig` literal (~L2634) gains
`attach_block_price: args.attach_block_price`. Inert without
`--wave-steer` (the offer table is never built) — same posture as
`--res-hist-step` without history demand.

## 2. Shared steered legs (tests/drt.rs)

`shared_leg` (~L1473) hardcodes `MazeConfig { occ, ..Default }`.
Refactor without changing behavior:

```rust
fn shared_leg_cfg(
    name: &'static str,
    cfg: MazeConfig,
    cell: &'static std::sync::OnceLock<RoutedLeg>,
) -> &'static RoutedLeg { /* existing body, cfg param */ }

fn shared_leg(name, occ, cell) -> &'static RoutedLeg {
    shared_leg_cfg(name, MazeConfig { occ, ..MazeConfig::default() }, cell)
}
```

New cells + accessor:

```rust
static GCD_STEER_LEG: OnceLock<RoutedLeg> = OnceLock::new();
static PICORV32_STEER_LEG: OnceLock<RoutedLeg> = OnceLock::new();

fn steer_leg_for(name: &str) -> &'static RoutedLeg {
    let cfg = MazeConfig { wave_steer: true, ..MazeConfig::default() };
    match name {
        "gcd" => shared_leg_cfg("gcd", cfg, &GCD_STEER_LEG),
        "picorv32" => shared_leg_cfg("picorv32", cfg, &PICORV32_STEER_LEG),
        _ => panic!("no steered leg for {name}"),
    }
}
```

`shared_leg_cfg` uses `route_nests_with_progress` (as today), so
each steered leg yields `route` + `attach` census + `route_ms` —
the probe tests get the `AttachCensus` for `attach_crosstab`
free.

Call-site updates:

| test | change |
|---|---|
| `maze_census_steer` (~L3307) | take the leg from `steer_leg_for(name)` instead of a fresh `route_nets`; print the same fields from `leg.route`/`leg.route_ms`. Add the per-net `unrouted` block `maze_census` prints so OFF/ON logs diff cleanly. No asserts change (measurement print). |
| `test_unrouted_probe_gcd_steer` (~L2844) | route via `steer_leg_for("gcd")`; add `attach_crosstab_lines("gcd-steer", &rep, &leg.attach)` for parity with the unsteered legs (invariants only — `census_missing == 0`, cell sums; no literal pins, the steered decomposition is recorded in `docs/results.md`). |
| `test_unrouted_probe_picorv32_steer` (new, `tests.md` §2) | `steer_leg_for("picorv32")` + `probe_unrouted(…, leg.route, 0, true, ATTACH_BLOCK_PRICE)` + `probe_report_lines` + `assert_probe_coverage` + `attach_crosstab_lines`. `#[ignore]`d; coverage asserts only. |

Running `test_maze_census_steer_picorv32` and
`test_unrouted_probe_picorv32_steer` **in one `cargo test`
invocation** makes them share `PICORV32_STEER_LEG` — one steered
route serves census + probe + crosstab. Two separate invocations
would route twice (multi-hour each) — the runbook forbids it
(`measurement.md` §3).

## 3. Conditional sweep leg (added only if needed)

If the gcd sweep picks `B* ≠ ATTACH_BLOCK_PRICE` and picorv32
confirmation is warranted, add one `#[ignore]`d measurement test
(`test_wave_steer_sweep_picorv32`, gcd twin optional): reads
`GRUS_DRT_BLOCK_PRICE` (required — panic with a clear message when
unset; never silently skip), routes via `route_nests_with_progress`
with `MazeConfig { wave_steer: true, attach_block_price: B, .. }`,
prints the `maze_census_steer` field set, then runs
`probe_unrouted(…, wave_steer = true, attach_block_price = B)` +
crosstab. Env-driven config is confined to `#[ignore]`d
measurement legs — the pinned suite never reads it. Rationale vs a
CLI leg: keeps census + probe + crosstab + `AttachCensus` in one
route execution; the CLI cannot probe. If review prefers no env
knob, the fallback is a CLI `grus-eda drt --wave-steer
--attach-block-price B*` leg (census + route_ms only, no probe) —
decision recorded in `decision.md` §2.

## 4. What does NOT change

- Offer-table build gate, `attach_w` aggregation, relaxation
  surcharge, determinism argument — untouched; `attach_block_price`
  only replaces a constant.
- `wave_steer: false` ⇒ offers `None` ⇒ `attach_block_price` is
  dead config — pinned by a new inertness test (`tests.md` §3).
- `OccMode::Disabled` byte-identity — `GCD_OCC_OFF_DIGEST` holds
  under any `attach_block_price` (table never built).
- Goldens, probe literals, `route_digest` coverage, `IterStat`.
- No new mechanism variants: no surcharge cap, no windowing, no
  per-pin targeting — named follow-ups stay out of scope.
