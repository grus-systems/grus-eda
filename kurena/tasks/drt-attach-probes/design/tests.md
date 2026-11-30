# Tests — pins, prove-it-red, regression surface

## 1. Helper-level pins (`maze.rs` `mod tests`)

`attach_probes`/`stub_probe` are private fns — tests live in the
same file's `mod tests` (the `test_tree_extension_simple_path`
pattern: hand-built `NetGraph`/`NetTopo`/`NetAdj`/`Occupancy`/
`HullMask`/`ViaTable`, `route_one_net` or direct helper calls).
`EdgeProbe` gains `Debug, PartialEq` for `assert_eq!` on probe
vecs.

`test_attach_stub_probe` — `stub_probe` geometry, both axes:
node→point legs emit `EdgeProbe::Stub` with the exact
`(axis, l, ti, c, d, paint)` `scan_stub` would scan; node-on-point
emits nothing.

`test_attach_probes_proj` — synthetic `elem` with
`Some(AttachElem::Proj(si, v))` over a db whose
`pin_io_rects[pin]` holds the shape rect: asserts the emitted
`Stub` matches the clamp-point leg (`cx =
x.clamp(r.xl, r.xh)`, `cy = y.clamp(r.yl, r.yh)`), including the
`x == cx && y == cy` → zero-probe case.

`test_attach_probes_access` — literal `NetTopo` (fields are
same-module visible) with `access[pi] = vec![AccessVia { x, y,
lower, b }]`: asserts `ViaFp { k: lower, x, y }` then the upper
`Stub` on `lower + 1`; `av.b` on the via point → `ViaFp` only.

`test_attach_probes_fills_and_strict` — `fills` entries → `Rect`
probes in order; `AttachElem::Strict`/`None` → nothing.

## 2 `test_route_one_net_attach_probe_reject` — prove-it-red

The acceptance's Reject arm needs a real `route_one_net` run where
`close_self_spacing` Rejects once, then reaches `Done`. Geometry
mechanism (all on toy layer `li1`, `w=140 → w2=70`, `s=140`):

- **Merged prong**: a `ProjStub` interval touching a `Tree`
  interval on the same track merges into one piece carrying
  `{Tree, ProjStub(pi)}` (`PaintLines` merge rule `a <= chi`,
  `close_self_spacing` ~L3419).
- **Facing prong**: a member pin's `pin_shapes` rect ~100 DBU past
  the merged piece's far end — `notch_axis` gives `Axis::X`
  (centerline gap 100 < s, y-overlap > 0).
- **Blocker placement**: a foreign `Occupant::Net(9)` rect covering
  the gap `[piece.xh-1, q.xl+1] × y-overlap`. It must sit **beyond
  the stub's own `scan_stub` range** — the stub's scan covers its
  span ±(w2+s)=±210, so the merged tree extension must carry the
  facing edge >210 DBU past the stub's end, or `try_pin_paint`'s
  admission scan kills the candidate before any paint exists (no
  Reject, just `stub_blocked`/next candidate). This is the one
  subtle constraint — verify with a debug print of the painted
  intervals if the first attempt lands `stub_blocked`.
- **Retry**: the pin gets a second `(si, v)` candidate (second
  `pin_io_rects` entry or second attach node) whose stub lands
  clean → `Done`.

Sketch (toy tracks `x=y=[0,1000,2000,3000]`, single layer):

- Nodes `(ix 0..3, iy 1)` on y=1000, chain edges → tree wire
  `[0,3000]`.
- Projected io pin, two rects: left rect clamps node 0's stub to
  `[−500,0]` (touches tree at 0 → merged piece `[−500,3000]`);
  right rect gives the clean retry stub.
- Driver/other member pin `io_rect` at `[3100,900,3600,1100]` →
  `PinShape` piece facing the merged piece, gap 100.
- `occ.rasterize(0, &[2999,930,3101,1070], Occupant::Net(9))`
  pre-marked — inside the fill gap, outside the stub's scan.
- The foreign mark soft-prices (`hard=false`) but does not
  hard-block the wave's edges — the fixture's single path still
  commits; if the wave detours, nudge the mark or the geometry.

Assertions on `NetOutcome::Routed(route, probes, res)`:

1. `probes` contains `EdgeProbe::Stub` matching the **surviving**
   candidate's `(l, ti, c, d, paint)` — **red pre-fix** (no attach
   probes exist at all).
2. `probes` contains **no** `Stub`/`ViaFp`/`Rect` matching the
   rejected candidate's geometry — the prove-it-red property.
3. `route.wires` contains the survivor's stub `WireSeg`, not the
   rejected one's (corroborates `remove_paint` actually ran).
4. Stronger form, only if coordinate isolation is clean: a second
   foreign mark covering **only** the rejected stub's scan corridor
   (a line no survivor probe scans — e.g. a different track line,
   since `Collision` does not name its producing probe and shared
   lines make attribution impossible) → `probe_collisions` records
   nothing from it. Skip rather than contort the fixture; 1–3
   carry the acceptance item.

If the route-level fixture proves brittle after honest effort,
the fallback is *not* to drop the acceptance item — escalate to
the planner/user with what blocked it. The helper-level pins in §1
still land first so the mechanism is pinned regardless.

## 3. Regression surface (`tests/drt.rs` + goldens)

- `GCD_ROUTE_DIGEST` (~L2371): re-pin iff `route_digest` moves —
  expected iff gcd routed output moves; record old→new in
  `results.md`.
- `maze_census` asserts last-iteration `prov_collisions == 0` —
  must still hold (hard mode blocks what probes would record).
- `test_unrouted_probe_*` maze-fixture arms: instance-pin nets
  (CELL/CELLB/CELLC) exercise `Access` arcs — attach probes can
  move these small-design routes; update assertions only with
  named cause.
- `test_e2e_ours_reference_{gcd,picorv32}` +
  `test_e2e_ours_def_deterministic_gcd`: read committed goldens —
  green only after regeneration (§4).
- `PINNED_LEF_RESIDUALS` (picorv32 `li.3`=19, `met1.2`=146):
  re-pin only if Magic counts move, with justification.

## 4. Golden regeneration (committed scripts, AGENTS.md §2)

```
cargo build --release -p grus-eda
tests/designs/generate_drt_ours.sh gcd           # routed DEF + census log
tests/designs/check_drt_ours.sh gcd              # LibreLane container → *.reference.json
tests/designs/generate_drt_ours.sh picorv32      # ~2.3 h route leg, detached
tests/designs/check_drt_ours.sh picorv32
```

- `check_drt_ours.sh` needs Colima + the LibreLane image
  (`colima start --memory 12 --cpu 8` per AGENTS.md) — container
  leg, flag before running if the environment lacks it.
- picorv32's placed DEF is gitignored —
  `tests/designs/picorv32/generate_ref.sh` first if absent (the
  worktree seed should have it).
- `generate_drt_ours.sh --verify` doubles wall clock; run it on
  gcd (cheap), decide on picorv32 and record which arms ran.
- Self-DRC gate inside `generate_drt_ours.sh`: exits nonzero above
  tolerance (gcd 0, picorv32 3) — a finding *increase* fails the
  leg loudly; that is the acceptance gate, not a test edit.
