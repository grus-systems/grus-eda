# drt-res-hist — overview

Revision 3 — post-card implementation plan.

The card decided all three open questions; `decision.md` is now the
record, not a question list:

1. **Ship posture = option B, disabled-by-default.** `res_hist_step`
   defaults to `0` — the shipped route is bit-identical to the
   pre-res-hist baseline; `--res-hist-step N` stays opt-in and the
   K2 pick `RES_HIST_STEP = 4` stays discoverable.
2. **The gcd `iter_prov` tail rise is accepted** as the
   `docs/e6-negotiation.md` §2.4 escalation trigger; the displacer
   rip-up is named follow-up scope in `docs/results.md`, not
   implemented here.
3. **Named residuals accepted**: picorv32 golden/probe literals stay
   deferred; picorv32 sweep legs recorded infeasible. Review mediums:
   the picorv32-infeasible medium is resolved *by* posture B; the
   split-pitch quantum medium is fixed in this ticket if trivial —
   it is (`model.md` §2) — else named as follow-up.

## New constraint: dev moved after the branch was cut

`dev` gained `drt-attach-probes` (v0.16.2, merge `013c6cd`) while this
ticket was in flight. `goal.md` always intended res-hist to land
*after* attach-probes ("the probe set it reads demand from is larger
then"); that ordering is now a merge requirement, not a scheduling
note. The branch merges `dev` **before** the posture work so that:

- the step-0 re-capture proves inertness against the tree that will
  actually ship (attach-probes + res-hist at step 0), not a stale
  base — dev's pinned digest/literals/goldens are the baseline;
- `probe_collisions`' new `EdgeProbe::Rect` arm (attach/closure fill
  probes) feeds `demand(h)` — spec §2.2 says *every* foreign `Hit`;
- `kurena approve`'s branch→dev merge comes out clean.

`merge.md` is the conflict inventory and resolution rules.

## Remaining work

1. Merge `dev` into `kurena/drt-res-hist`; resolve per `merge.md`.
   `cargo check` + core lib tests as smoke before continuing.
2. Per-axis `ResHist` quantum (`model.md` §2) — contained change in
   `ResHist::new`/`cells` plus doc text; the defer-with-naming escape
   applies only if it grows beyond that.
3. Posture-B flip (`api.md` §1): a `RES_HIST_STEP_DEFAULT = 0` const
   feeds `MazeConfig::default()` and `--res-hist-step`;
   `RES_HIST_STEP = 4` stays the documented K2 pick for opt-in.
4. Step-0 re-capture on the merged tree (`tests.md` §5,
   `measurement.md` §7): the gcd Enabled digest, probe literals, and
   routed DEF must reproduce dev's pinned values — proven by run,
   not assumed.
5. Docs addenda (`docs.md`): `results.md` posture paragraph +
   re-capture numbers + §2.4 follow-up naming + residuals;
   `e6-drt.md` default-off wording; `status.md` merged header.
6. Verify trio (`steps.md`, "Step 6 — Verify trio") and re-card.

## Key decisions

1. **Resource = occupancy cell, not overlap tuple.** `ResKey
   { layer: u8, x_axis: bool, line_idx: u32, seg: i32 }` selects one
   `lines_x`/`lines_y` slot plus an along-line bucket.
   `shape_cells` is `ResHist::cells`; it emits exactly the cells
   `Occupancy::rasterize` projects a committed rect onto. Committed
   rects only — never the un-endcapped `exempt_obs` paint.
2. **Posture B is the ship decision.** The mechanism stays, opt-in:
   default `res_hist_step = 0` makes `enabled()`/`pricing()` false so
   the route is bit-identical to the pre-change baseline at ~zero
   cost (one `ResHist::new` quantum pass per `route_nets`). The gcd
   step-4 gains (unrouted 80 → 57 on the pre-attach-probes base)
   remain recorded sweep evidence for the opt-in path.
3. **Per-axis quantum replaces merged-grid min.** The review medium:
   merged `tracks_x ++ tracks_y` consecutive diffs on split-pitch
   layers (sky130 li1 pitches 460/340) can quantize far below either
   axis pitch (~60 DBU), multiplying `seg` buckets and `ResKey` count
   — a plausible contributor to the picorv32 `commit=` 7.7×. Per-axis
   min diff is the trivial fix; it only moves opt-in (step > 0)
   routes, never the shipped step-0 output.
4. **§2.4 displacer rip-up is follow-up scope** — named in
   `docs/results.md`; not implemented here.
5. **`fcache` stays** — the implemented write-side fallback;
   picorv32 effect still unmeasured (legs infeasible).
6. **Probe path stays inert** — `drt::probe` passes
   `&ResHist::default()`.

## Files

Superset of paths the implementation may touch; the merge itself
brings dev's files without editing them.

- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/src/drt/probe.rs`
- `crates/grus-eda-core/tests/drt.rs`
- `crates/grus-eda/src/main.rs`
- `Cargo.toml`
- `Cargo.lock`
- `crates/grus-eda/Cargo.toml`
- `docs/results.md`
- `docs/e6-drt.md`
- `docs/status.md`
- `tests/designs/gcd/gcd.drt.ours.reference.json`
- `tests/designs/gcd/gcd.drt.ours.routed.def`
- `tests/designs/picorv32/picorv32.drt.ours.reference.json`
- `kurena/tasks/drt-res-hist/design/`
