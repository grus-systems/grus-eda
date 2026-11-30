# drt-attach-probes: probe coverage for attach and closure paints

Design spec: `docs/e6-negotiation.md` §1.3 and §3.1 (rev 4). This is
the prerequisite correctness fix for negotiated attach — it stands
alone and lands first.

Committed metal that is not a graph edge currently escapes the
provisional-collision scan: `probe_collisions` replays `EdgeProbe`s
built only from `run.used_edges` (tree wires, via edges, relaxed
vias). The attach/closure paints — `PaintSrc::ProjStub` legs,
`PaintSrc::Access` via footprints + stubs, and `close_self_spacing`
fills — merge into `NetRoute.wires`/`fills` and commit as `Net(own)`
marks, but emit no probes. In soft iterations `try_pin_paint`'s hard
check scans the iteration-start snapshot, so two nets can paint the
same attach corridor against the same stale occupancy, both commit,
and the overlap is never recorded — a silent emit-time spacing
violation, consistent with the nonzero self-DRC findings on the
scale baselines.

## Required changes

1. `EdgeProbe::Rect { l: u8, r: RectDbu }` — replayed via
   `occ.scan_rect` + `exempt_obs`, for arbitrary committed rects
   (closure fills).
2. Probes for attach elements: `ProjStub` legs map onto
   `EdgeProbe::Stub`; `Access` via footprints + upper stubs map onto
   `EdgeProbe::ViaFp`/`Stub` — the same geometry `try_pin_paint`
   already computes for its hard check.
3. Probes for accepted `close_self_spacing`/closure fills via the
   new `Rect` variant.
4. **Emission point**: attach/closure probes are built after the
   `try_pin_paint`/`close_self_spacing` `'outer` loop reaches
   `ClosureResult::Done`, from the surviving `elem[pi]` entries and
   accepted fills — alongside the existing `run.used_edges` probe
   loop. Never inside `try_pin_paint`: a provisionally-painted
   candidate rejected by `ClosureResult::Reject` must leave no
   probe behind.
5. Post-loop `patch_net_min_area` is out of scope (serial against
   live `occ`, emits `WireSeg`s — no snapshot collisions).

## Expected behavior change

Recording attach/closure collisions grows `prov`/`prov_pins` and the
`bad` set on congested designs — routed output is expected to move
(goldens regenerate via the committed scripts per AGENTS.md §2).
Self-DRC findings must not increase; the silent-overlap class
should shrink.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `EdgeProbe`, probe
  construction, `probe_collisions` replay
- `crates/grus-eda-core/tests/drt.rs` — pins
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`

Out of scope: any cost-model, rip-up, or iteration-structure change;
the res_hist store (`drt-res-hist`); provisional attach itself
(`drt-provisional-attach`); `patch_net_min_area`.
