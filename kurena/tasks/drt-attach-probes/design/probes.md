# Probes — mechanism detail

All changes in `crates/grus-eda-core/src/drt/maze.rs`. Line numbers
are this worktree's HEAD (~L6660 total).

## 1. `EdgeProbe::Rect`

```rust
/// `scan_rect` + `exempt_obs(paint)` then `record(l)` — an
/// arbitrary committed rect (closure fill).
Rect { l: u8, r: RectDbu },
```

Replay arm in `probe_collisions` (~L1347), placed after `Stub`:

```rust
EdgeProbe::Rect { l, r } => {
    hits.clear();
    occ.scan_rect(l, &r, hits);
    exempt_obs(cover, &r, hits, 0);
    record_hits(LayerId(l), hits, own, out, out_pins);
}
```

This is `fill_admitted`'s (~L3755) occupancy sequence verbatim —
`rect_allowed` is a mask question probes never re-ask (the fill
already passed it at commit), and `exempt_obs` keeps the own-pin
OBS exemption parity even though `record_hits` ignores `Obs`
hits today.

`EdgeProbe` derives grow `Debug, PartialEq` (test assertions);
`Clone, Copy` stay. Enum size is unchanged — `Rect` (u8 +
`RectDbu` = 20 B padded) is smaller than `Stub`.

## 2. `stub_probe` — one geometry source

The node→point single-axis stub resolution currently exists twice:
`scan_stub` (~L1146, scans) and inlined in `edge_probe`'s
relaxed-via arm (~L1299–1324, emits probes). Attach stubs need a
third copy — factor it:

```rust
/// The probe-side twin of `scan_stub`: resolves the single-axis
/// leg a node→point connection paints — nothing when the node sits
/// on the point — into `EdgeProbe::Stub`. Shared by relaxed-via
/// legs and attach stubs so the geometry has one source.
fn stub_probe(
    g: &NetGraph,
    tracks: &[LayerTracks],
    occ: &Occupancy,
    n: u32,
    l: u8,
    x: i32,
    y: i32,
    out: &mut Vec<EdgeProbe>,
)
```

Body = the `edge_probe` relax arm's inner branch verbatim:
`(nx, ny) = node_xy(g, tracks, n)`; `node = &g.nodes[n]`;
`w2 = occ.halfw[l]`; `nx == x && ny != y` → `Axis::Y` stub
(`ti: node.ix`, `c/d: ny.min(y)/ny.max(y)`, `paint:
RectDbu(nx-w2, min, nx+w2, max)`); `nx != x && ny == y` →
`Axis::X` stub (`ti: node.iy`, mirrored paint); else nothing.

`edge_probe`'s relax arm then calls `stub_probe` for
`(rv.a, rv.lower, rv.x, rv.y)` and `(rv.b, rv.lower+1, rv.x,
rv.y)` — output byte-identical (same order, same fields), pinned
by the existing determinism/digest gates.

## 3. `attach_probes` — post-loop construction

```rust
/// Resolves commit-time probes for the attach elements and
/// closure fills that survived the `'outer` loop — called once,
/// after `ClosureResult::Done`, so a `Reject`-ed candidate's paint
/// (removed by `remove_paint`, its `elem` slot cleared) can never
/// leak a probe.
#[allow(clippy::too_many_arguments)]
fn attach_probes(
    db: &DesignDb,
    tech: &TechDb,
    g: &NetGraph,
    topo: &NetTopo,
    tracks: &[LayerTracks],
    occ: &Occupancy,
    elem: &[Option<AttachElem>],
    fills: &[(LayerId, RectDbu)],
    out: &mut Vec<EdgeProbe>,
)
```

Body, in emission order (deterministic; `probe_collisions` output
is `BTreeSet`-deduped so order is cosmetic but stays stable for
`net_outcome_bytes`):

```rust
for (pi, e) in elem.iter().enumerate() {
    match *e {
        Some(AttachElem::Proj(si, v)) => {
            let pin = g.pin_nodes[pi].0;
            let (x, y) = node_xy(g, tracks, v);
            // `si` indexes the same `pin_shapes` vec `try_pin_paint`
            // enumerated — the function is pure over immutable db.
            let &(lid, r) = &pin_shapes(db, tech, pin)[si];
            let (cx, cy) = (x.clamp(r.xl, r.xh), y.clamp(r.yl, r.yh));
            stub_probe(g, tracks, occ, v, lid.0, cx, cy, out);
        }
        Some(AttachElem::Access(ai)) => {
            let av = &topo.access[pi][ai];
            // Paint order in `try_pin_paint`: via plate, then the
            // upper stub on `lower + 1` from node `av.b`.
            out.push(EdgeProbe::ViaFp { k: av.lower, x: av.x, y: av.y });
            stub_probe(g, tracks, occ, av.b, av.lower + 1, av.x, av.y, out);
        }
        _ => {}
    }
}
for &(lid, r) in fills {
    out.push(EdgeProbe::Rect { l: lid.0, r });
}
```

Call site — `route_one_net` ~L3106, after the `run.used_edges`
loop, before `NetOutcome::Routed` construction (`fills` is moved
into `NetRoute` at ~L3123, so probes must be built before it):

```rust
let mut probes = Vec::new();
for &eidx in &run.used_edges {
    edge_probe(g, tracks, &adj.relax, occ, eidx, &mut probes);
}
attach_probes(db, tech, g, topo, tracks, occ, &elem, &fills, &mut probes);
```

## 4. Per-class geometry mapping

| Committed paint | `elem`/`fills` source | Probe(s) |
|---|---|---|
| ProjStub leg | `AttachElem::Proj(si, v)` | `stub_probe(v, shape.layer, clamp(node→rect))` → 0 or 1 `Stub` |
| Access via plate | `AttachElem::Access(ai)` → `topo.access[pi][ai]` | `ViaFp { k: av.lower, x: av.x, y: av.y }` |
| Access upper stub | same | `stub_probe(av.b, av.lower+1, av.x, av.y)` → 0 or 1 `Stub` |
| Notch/void fill | `fills` entry | `Rect { l, r }` |
| Strict attach | `AttachElem::Strict` | none — tree edge probes already cover the wire; pin metal is premark, not router paint |
| Pin shapes | — | none — `Pin`/`ObsPin` occupants, never committed by this net |

`Access` vias ride the existing `ViaFp` replay arm unchanged —
`pair.default` candidate rects, `scan_rect` per routing layer. The
arm calls no `exempt_obs`, but `record_hits` never records `Obs`/
`ObsPin` hits anyway, so own-pin-cover plates record identically
to tree vias.

Edge cases, all matching what actually commits:

- `Proj` with `x == cx && y == cy` (node inside both rect ranges):
  `try_pin_paint` paints nothing yet returns `Proj` — `stub_probe`
  emits nothing. Consistent.
- `Access` with `av.b` sitting on `(av.x, av.y)`: no stub leg —
  `ViaFp` only. `AccessVia`'s "`b` shares the position's line by
  construction" invariant (~L1608) keeps `stub_probe`'s
  single-axis resolution total.
- `elem[pi] == None`: unreachable for connected pins at probe time
  (a pin with no legal paint lands in `stub_blocked` → early
  `Failed` return ~L3031, before probes exist); the `match`'s
  `_` arm covers unconnected pins uniformly.
- `stub_blocked` non-empty → `NetOutcome::Failed` → zero probes —
  correct: nothing committed.

## 5. What does not change

- `NetOutcome::Routed(NetRoute, Vec<EdgeProbe>,
  ClosureResiduals)` signature — probes stay a plain `Vec`;
  `probe.rs` (~L449) and the serial arm (~L4516, `_probes`)
  unaffected. Only the parallel commit arm (~L4610) replays, and
  it picks the new probes up automatically.
- `prov`/`prov_pins` sinks, `bad`-set construction, rip-up,
  iteration structure, cost model — untouched.
- `net_outcome_bytes` — `vec_bytes(&probes)` counts
  `size_of::<EdgeProbe>() × len`; enum size unchanged.
- `route_digest` — covers `RouteDb` only; moves only if routed
  output moves (expected — re-pin `GCD_ROUTE_DIGEST`).
- `patch_net_min_area` — post-loop, serial, live `occ`: no probes.

## 6. Doc comments to update

- `EdgeProbe` enum doc (~L1217): mention `Rect` covers closure
  fills; attach stubs ride `Stub`, access vias ride `ViaFp`.
- `NetOutcome::Routed` doc (~L1949–1967): probes now cover
  attach/closure paint, not only `used_edges`.
- `IterStat::prov_collisions` doc (~L217): semantics unchanged
  (recorded provisional collisions) — attach/closure hits now
  included; worth one clause.
- `docs/e6-drt.md` §7 (~L847–851): the `EdgeProbe` paragraph —
  extend "each used edge's scan parameters" to name attach
  elements and fills.
