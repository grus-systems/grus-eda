# api — `SteerSurcharge`, plumbing, and call sites

Signatures and plumbing for the relative-min attach surcharge
(`model.md` is the semantics spec). All paths repo-relative.

## Core enum and config

`crates/grus-eda-core/src/drt/maze.rs`:

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SteerSurcharge {
    /// Shipped unbounded semantics: raw `attach_w` (m_r = 0).
    Absolute,
    /// Per-round min offer subtracted before charging (bounded).
    #[default]
    RelativeMin,
}
```

`MazeConfig` gains:

```rust
pub steer_surcharge: SteerSurcharge,   // default RelativeMin
```

Dead config unless `wave_steer == true` (offer-table gate
unchanged). `wave_steer` stays `false` by default; `Absolute` is
reachable only by explicit config/CLI for reproduction.

## Helper (private, pure, unit-testable)

```rust
fn attach_surcharge_table(
    topo: &NetTopo,
    connected: &[bool],
    offers: &[Vec<u32>],          // attach_offers: [pin][attach idx]
    n_nodes: usize,
    mode: SteerSurcharge,
) -> (Vec<u32>, u32)             // (attach_w, base)
```

Semantics (`model.md` §3–4):

- `raw[v]` = min offer over unconnected attachable member pins whose
  `topo.attach[pi]` contains `v`; `u32::MAX` sentinel for non-targets.
- `base` = min raw offer over the same target set (`0` if none).
- `Absolute` → `(raw_w with MAX→0, 0)` — identical to today's inline
  build.
- `RelativeMin` → targets store `raw.saturating_sub(base)`
  (non-target `0` unaffected), returns `(w, base)`.

`extend_once` replaces its inline `attach_w` build with one call to
this helper per round and keeps `(attach_w, attach_base)` for the
found-node census: `paid = attach_w[v].saturating_add(attach_base)`,
`blocked = paid == attach_block_price` — raw values identical to the
unbounded build for the same winner.

## Parameter threading

`steer_surcharge: SteerSurcharge` is inserted **immediately after
`attach_block_price`** everywhere the pair already appears:

| function | file | change |
|---|---|---|
| `extend_once` | `maze.rs` | new param → `attach_surcharge_table` |
| `route_one_net` | `maze.rs` | new param → forwards to `extend_once` |
| `route_prepared` hard arm | `maze.rs` | passes `cfg.steer_surcharge` |
| `route_prepared` soft/parallel arm | `maze.rs` | passes `cfg.steer_surcharge` |
| `probe_unrouted` | `probe.rs` | new param → forwards to mirrored route leg |
| `probe_net` | `probe.rs` | new param → forwards to mirrored route leg |

`attach_offer`, `attach_offers` construction/gate, `NetAdj`,
`NetTopo`, edge costs, `RoutePhases` fields, `IterStat`, and the
commit/rip-up loop are unchanged.

## Observability (GRUS_DRT_TIMING only)

`SlowNet` gains `pops: u64` populated from the attempt's
`RoutePhases.pq_pops` (both hard serial and parallel arms already
have `ph`/`ao.phases`); `drt: hard top` prints `pops={}` alongside
`elapsed_ms`/`nodes`/`edges`/`pins`. No route-affecting change.

## CLI

`crates/grus-eda/src/main.rs`, following the `RipupArg` pattern:

```rust
#[derive(Clone, Copy, Debug, Default, clap::ValueEnum)]
enum SteerSurchargeArg { Absolute, #[default] #[value(name = "relative-min")] RelativeMin }
```

- `DrtArgs.steer_surcharge: SteerSurchargeArg` behind
  `--steer-surcharge <absolute|relative-min>` (default `relative-min`).
- `MazeConfig` literal gains
  `steer_surcharge: args.steer_surcharge.into()` (impl `From`).
- `--wave-steer` alone now selects the **bounded** steered mode;
  `--wave-steer --steer-surcharge absolute` reproduces the shipped
  unbounded logs.

## Call-site updates

- `maze.rs` unit tests: every `extend_once`/`route_one_net` call
  gains the param (fixture steer tests pass `RelativeMin`; an
  `Absolute` parity case is added — `tests.md`).
- `tests/drt.rs`: `shared_leg_cfg`/`route_fresh`/probe call sites
  gain the param; `steer_leg_for` keeps `wave_steer:true` and relies
  on the `RelativeMin` default (bounded is the shipped steered mode);
  unsteered legs pass `SteerSurcharge::default()` (dead config).

## Explicit non-changes

- `wave_steer=false` and `OccMode::Disabled` byte-identity — digest
  pins `0xb5e6912dae8f0634` / `0xb774792adf87d13e` must hold; the
  helper is unreachable without the offer table.
- No default flip: `wave_steer` remains `false` until `decision.md`
  records measured posture.
- No golden/probe re-pin while defaults hold (inertness pins prove
  it each run).
- No new public cost constants; `ATTACH_BLOCK_PRICE` unchanged.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — enum, `MazeConfig` field,
  `attach_surcharge_table`, `extend_once`/`route_one_net`/
  `route_prepared` threading, `SlowNet.pops`, unit pins
- `crates/grus-eda-core/src/drt/probe.rs` — `probe_unrouted`/
  `probe_net` param + forward
- `crates/grus-eda/src/main.rs` — `SteerSurchargeArg`,
  `--steer-surcharge`, `MazeConfig` literal, `From` impl
- `crates/grus-eda-core/tests/drt.rs` — leg/probe call sites,
  inertness + parity pins
- `Cargo.toml`, `Cargo.lock` — workspace `patch` bump (same commit
  as the mechanism)
