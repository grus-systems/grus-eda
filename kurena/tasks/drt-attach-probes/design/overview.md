# drt-attach-probes — overview

Spec of record: `docs/e6-negotiation.md` §1.3 (the gap) and §3.1
(probe coverage), rev 4. Prerequisite correctness fix for negotiated
attach; stands alone and lands first.

## Problem

`probe_collisions` replays `EdgeProbe`s built only from
`run.used_edges` — tree wires, strict via edges, relaxed-via legs.
The attach/closure paints commit as `Net(own)` marks but emit no
probes:

- `PaintSrc::ProjStub` legs (`try_pin_paint` ~L3268/3281 →
  `hlines`/`vlines`)
- `PaintSrc::Access` via footprints + upper stubs (~L3348–3364 →
  `vplaced`/`hlines`/`vlines`)
- `close_self_spacing`/`close_voids` fills → `NetRoute.fills`

In soft iterations `try_pin_paint`'s hard check scans the
iteration-start snapshot, so two nets can paint the same attach
corridor against the same stale occupancy, both commit, and the
overlap is never recorded — a silent emit-time spacing violation.
Consistent with the nonzero self-DRC findings on the scale
baselines (picorv32 `findings_total=3`).

## Mechanism decision

Extend the existing probe pipeline — no new scan machinery:

1. `EdgeProbe::Rect { l: u8, r: RectDbu }` replayed via
   `occ.scan_rect` + `exempt_obs` + `record_hits` — mirrors
   `fill_admitted`'s scan sequence exactly; covers closure fills.
2. A `stub_probe` helper resolves the node→point single-axis leg
   into `EdgeProbe::Stub` — the same geometry `scan_stub` scans and
   `edge_probe`'s relaxed-via arm already inlines (third copy →
   one source).
3. An `attach_probes` helper builds attach/closure probes once,
   after the `'outer` loop reaches `ClosureResult::Done`, from the
   surviving `elem[pi]` entries and accepted `fills` — alongside
   the existing `run.used_edges` loop in `route_one_net`.

Rejected alternatives:

- **Probes inside `try_pin_paint`.** A `ClosureResult::Reject`
  retry must leave zero probes for the rejected candidate —
  provisionally-painted metal is removed by `remove_paint` and its
  `elem` slot cleared, so only post-`Done` survivors may emit.
  Building inside the paint pass would leak phantom `prov`
  collisions (and, once `drt-res-hist` lands, phantom records).
- **Scanning `route.wires`/`fills` post-merge.** Merged `WireSeg`s
  lose the per-source attribution needed for `exempt_obs` paint
  rects and via-footprint layering; `elem`/`fills` carry exactly
  the committed shapes with their scan parameters.
- **New collision class / separate sink.** Attach paint is the same
  movable metal as tree paint — overlaps record into the same
  `prov`/`prov_pins` `BTreeSet`s and re-queue identically. No new
  disposition needed.

## Honesty contract

- Every committed non-edge paint class emits probes: `ProjStub`
  legs, `Access` via footprints + upper stubs, accepted
  `close_self_spacing`/`close_voids` fills.
- A `ClosureResult::Reject` retry leaves zero probes for the
  rejected candidate — prove-it-red test in `tests.md`.
- `prov_collisions` counts include attach/closure hits; the
  per-iteration delta vs baseline is recorded for gcd and picorv32.
- Routed output moves are measured, not assumed; self-DRC findings
  must not increase; goldens regenerate via the committed scripts.
- `patch_net_min_area` stays out of scope (serial against live
  `occ`, emits `WireSeg`s — no snapshot collisions).

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `EdgeProbe` variant,
  `stub_probe`/`attach_probes` helpers, `probe_collisions` replay,
  unit pins in `mod tests`.
- `crates/grus-eda-core/tests/drt.rs` — `GCD_ROUTE_DIGEST` re-pin,
  census/golden pins that move.
- `tests/designs/gcd.drt.ours.routed.def`,
  `tests/designs/gcd.drt.ours.reference.json`,
  `tests/designs/picorv32.drt.ours.reference.json` — regenerated
  via the committed scripts.
- `docs/e6-drt.md` — §7 probe paragraph.
- `docs/results.md` — dated entry.
- `docs/status.md` — E6 row only if a named number moves.
- `Cargo.toml` — `workspace.package` patch bump (0.16.1 → 0.16.2).
