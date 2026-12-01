# api — signatures and plumbing

> **Status: landed** at checkpoint `5c65084` as specified below —
> kept as the design of record; do not re-implement. See
> `overview.md` §Resume state.

Everything lives in `crates/grus-eda-core/src/drt/maze.rs` plus one
re-export in `crates/grus-eda-core/src/drt.rs` and the CLI arm in
`crates/grus-eda/src/main.rs`. Line numbers are pre-change HEAD;
names do not move.

## 1. `RipupMode` (new, `pub`, maze.rs near `OccMode`)

```rust
/// `bad`-set construction rule (`docs/e6-negotiation.md` §2.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RipupMode {
    /// Current behavior: failed ∪ both parties of `prov` ∪ `a` of
    /// `prov_pins`. The shipped default — this ticket does not move
    /// default routing.
    BothParties,
    /// §2.4 option 2: failed ∪ committers with ≥1 recorded
    /// `probe_collisions` hit. The foreign party keeps its route.
    Displacer,
    /// `Displacer` iff `res_hist_step > 0`, else `BothParties` —
    /// the res-hist-only posture: step-0 output stays
    /// both-parties-identical, opt-in res-hist gets the displacer
    /// rule.
    ResHistOnly,
}
```

Re-export alongside `OccMode` in `crates/grus-eda-core/src/drt.rs`:

```rust
pub use maze::{
    AreaResidual, Collision, FailKind, IterStat, MazeConfig, NetRoute, OccMode,
    RipupMode, RouteDb, RouteProgress, UnroutedNet, ViaPlace, WireSeg,
};
```

so `grus_eda_core::drt::RipupMode` resolves the same way
`grus_eda_core::drt::OccMode` does. `maze::RipupMode` stays reachable
too (`pub mod maze`).

## 2. `MazeConfig` (maze.rs ~L66–91)

Add one field; `Default` pins the current behavior:

```rust
pub struct MazeConfig {
    pub occ: OccMode,
    pub max_iters: u32,
    pub threads: usize,
    pub res_hist_step: u32,
    /// `bad`-set construction rule — see `RipupMode`. Default
    /// `BothParties`: the displacer rule is opt-in until the card's
    /// ship-posture decision lands.
    pub ripup: RipupMode,
}

impl Default for MazeConfig {
    fn default() -> Self {
        Self {
            occ: OccMode::Enabled,
            max_iters: MAX_ITERS,
            threads: 0,
            res_hist_step: RES_HIST_STEP_DEFAULT,
            ripup: RipupMode::BothParties,
        }
    }
}
```

Construction sites (verified at HEAD `9319326`): `main.rs` ~L2161
is the **only** exhaustive literal — it must name the field. Every
other site is safe without an edit: `maze.rs` ~L6177/~L6543 call
`MazeConfig::default()`, and all `tests/drt.rs` literals (~L1476,
~L2261, ~L3006, ~L3201, ~L3239) use struct-update syntax
(`..MazeConfig::default()` / `..leg.cfg` / `..cfg`). `MazeConfig`
derives `Copy`, so `..leg.cfg` compiles as-is.

## 3. Effective mode (route_prepared, once before the loop)

```rust
let displacer = match cfg.ripup {
    RipupMode::BothParties => false,
    RipupMode::Displacer => true,
    RipupMode::ResHistOnly => cfg.res_hist_step > 0,
};
```

`ResHistOnly` resolves on `cfg.res_hist_step` (the configured value),
not `res_hist.enabled()` — same truth today, but the resolution stays
a pure config function unit-testable without a `ResHist`.

## 4. `record_hits` / `probe_collisions` — return `bool`

`record_hits` (maze.rs ~L1541) signature gains a return:

```rust
fn record_hits(
    layer: LayerId,
    hits: &[Hit],
    own: NetId,
    own_rect: RectDbu,
    out: &mut BTreeSet<Collision>,
    out_pins: &mut BTreeSet<Collision>,
    rctx: &mut ResCtx<'_>,
) -> bool   // true iff ≥1 foreign Net/Pin hit was seen
```

Body: `let mut saw = false;` before the `for h in hits` loop; inside
the existing foreign-match arm (`Occupant::Net(m) |
Occupant::Pin(m) if m != own.0 => m`) set `saw = true;` immediately
after the match binds `m` (before the `Net`/`_` split — `Pin` hits
count too). Return `saw` after the loop. Demand accumulation
(`rctx.demand.extend`) is untouched and still runs per foreign hit.

`probe_collisions` (maze.rs ~L1818) signature gains a return:

```rust
fn probe_collisions(
    occ: &Occupancy,
    vias: &ViaTable,
    cover: &PinCover,
    probes: &[EdgeProbe],
    own: NetId,
    out: &mut BTreeSet<Collision>,
    out_pins: &mut BTreeSet<Collision>,
    hits: &mut Vec<Hit>,
    res: &ResHist,
    demand: &mut BTreeSet<ResKey>,
) -> bool   // true iff `own` recorded ≥1 hit across all probes
```

Body: `let mut hit = false;` before `for p in probes`; each of the
four `record_hits` call sites becomes `hit |= record_hits(...)` —
including the per-rect loop inside `EdgeProbe::ViaFp` (OR accumulates
across rects). Return `hit` after the loop.

Callers that ignore the value compile unchanged (`bool` is not
`#[must_use]`): the three `record_hits` unit-test call sites
(~L8759, ~L8770, ~L8854) and the `probe_collisions` call in
`test_provisional_attach_records_collision` (~L8057) stay as
statements. Doc comments on both functions gain one line: the return
reports whether the call recorded ≥1 foreign `Net`/`Pin` hit — the
commit-loop displacer signal (`docs/e6-negotiation.md` §2.4).

## 5. Commit-loop insertion (route_prepared ~L5250, ~L5398)

Per-iteration state, next to `prov`/`prov_pins` (~L5250–5251):

```rust
// Committers that recorded ≥1 foreign hit this soft iteration —
// the §2.4 displacer set. Consumed only when `displacer` is true;
// collected unconditionally under `OccMode::Enabled` so the A/B
// surface sees identical probe work in both modes.
let mut displacers: BTreeSet<NetId> = BTreeSet::new();
```

At the existing `probe_collisions` call (~L5398–5411), capture the
return:

```rust
if cfg.occ == OccMode::Enabled {
    if probe_collisions(
        &occ,
        vias,
        &topos[i].cover,
        &probes,
        join.nets[i].0,
        &mut prov,
        &mut prov_pins,
        &mut hits,
        &res_hist,
        &mut res_demand,
    ) {
        displacers.insert(join.nets[i].0);
    }
}
```

`displacers` is declared inside the `while` body next to `prov` —
reset every iteration like `prov`/`prov_pins`/`res_demand`.

## 6. `bad` construction (~L5464–5483)

Replace the comment + both-parties loops with the mode branch from
`model.md` §5. `failed`, `res_hist.apply`, `iter_stats.push`, and the
rip-up tail (`unmark`/`routes[i] = None`/`hist[i] += 1`) are
unchanged. Under `displacer`, `next` gets `failed` indices plus
`net_idx[d]` for `d in displacers`; otherwise the existing `prov`
both-party + `prov_pins.a` loops run verbatim.

## 7. CLI (`crates/grus-eda/src/main.rs`)

`DrtArgs` (~L689–763) gains a `ValueEnum` beside `OccArg`:

```rust
#[derive(clap::ValueEnum, Clone, Copy, Debug)]
enum RipupArg {
    /// Current behavior: failed ∪ both parties of `prov` ∪ `a` of
    /// `prov_pins` (the shipped default).
    BothParties,
    /// §2.4 option 2: re-queue only committers that recorded a hit.
    Displacer,
    /// Displacer iff --res-hist-step > 0, else both-parties.
    ResHist,
}
```

Field on `DrtArgs` after `res_hist_step`:

```rust
#[arg(
    long,
    value_enum,
    default_value_t = RipupArg::BothParties,
    help = "Rip-up bad-set rule — `displacer` re-queues only nets whose \
            commit probes recorded a foreign hit (docs/e6-negotiation.md \
            §2.4); `res-hist` applies it only when --res-hist-step > 0"
)]
ripup: RipupArg,
```

Mapping beside the existing `occ` match (~L2132):

```rust
let ripup = match args.ripup {
    RipupArg::BothParties => grus_eda_core::drt::RipupMode::BothParties,
    RipupArg::Displacer => grus_eda_core::drt::RipupMode::Displacer,
    RipupArg::ResHist => grus_eda_core::drt::RipupMode::ResHistOnly,
};
```

and `MazeConfig { occ, max_iters, threads, res_hist_step,
ripup }` at ~L2161.

`cli_drt_parses` (~L2763) gains `--ripup-mode displacer` to the argv
and `assert!(matches!(args.ripup, RipupArg::Displacer))`; the
default leg asserts `BothParties` (add `--ripup-mode` absent →
`BothParties` via `default_value_t`). No other CLI surface moves —
`route_digest`, `RouteDb`, `IterStat`, census lines are unchanged.

## 8. What does not change

- `Collision` shape and `prov`/`prov_pins` contents — only `bad`
  *consumption* differs.
- `iter_stats` fields, `route_digest` coverage, `RouteDb` — the mode
  is visible through `iter_stats`/`nets`/`unrouted` as usual.
- `record_hits`' demand path, `edge_cost`, `hit_verdict`, attach/
  closure probes, `route_one_net` — the search side is untouched.
- Hard-iteration semantics (serial interleave, foreign hits block).
- `MAX_ITERS`, `RES_HIST_*` constants, `OccMode`, `probe.rs` —
  `probe.rs` calls `probe_collisions`? No: it builds its own
  `ResHist`/`OccMode` for the attach-pool and does not call
  `probe_collisions`/`record_hits` (verified — only maze.rs call
  sites exist).

## Files

- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/src/drt.rs`
- `crates/grus-eda/src/main.rs`
- `crates/grus-eda-core/tests/drt.rs` (pins — see `tests.md`)
