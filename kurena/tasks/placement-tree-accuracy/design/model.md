# placement-tree-accuracy — model & plumbing

## Constructor kinds

New `pub(crate)` enum in `sta/parasitics.rs` (name bikesheddable, but
one type used by both the estimator and CTS):

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlacementTreeKind {
    /// `pdr::build_pd_tree_for_points` — the shipped constructor.
    Pd,
    /// `rsmt::build_rsmt_points` — optimal closed form for ≤3
    /// distinct points, greedy Prim-MST + L-flip above.
    RsmtGreedy,
    /// `rsmt::build_precise_rsmt_points` — exact RSMT for 4..=9
    /// distinct points (`EXACT_MAX_DEGREE`), delegates to the
    /// greedy builder otherwise (which is already optimal for
    /// ≤3 points — the constructors only diverge on 4..=9).
    RsmtPrecise,
}

impl PlacementTreeKind {
    /// The constructor `estimate_placement_parasitics` ships.
    pub(crate) const SHIPPED: Self = Self::Pd; // pre-measurement
}
```

The segment builder per kind, applied to `&[Pt]` in `net_pins`
order via `pin_pos_dbu` (no driver-first reordering — identical
input across constructors is what makes the comparison fair):

| kind | builder | output |
|---|---|---|
| `Pd` | `pdr::build_pd_tree_for_points(pts).segments` | `Vec<(Pt, Pt)>` + `check_passed` |
| `RsmtGreedy` | `rsmt::build_rsmt_points(pts)` | `Vec<(Pt, Pt)>` (optimal ≤3 pts) |
| `RsmtPrecise` | `rsmt::build_precise_rsmt_points(pts)` | `Vec<(Pt, Pt)>` |

All three take the same `&[Pt]` produced by `net_pin_pts`
(`design.net_pins(net)` order — deduplicated inside the builders;
verify dedup parity: PD dedups via its own path, RSMT via
`dedup_points`; if the two differ on duplicate-pin nets the
measurement must note it; the dump emitter records segment count so
the comparison is auditable). `build_net_tree` gates on
`net_driver`, so driverless nets contribute segments to the
density field but produce no `NetRcTree` — they carry WL but no
cap entry (measurement.md population notes).

`PdTree.check_passed` stays meaningful only for `Pd`: today it feeds
`NetParasitics.pd_check_failed_nets` (a public counter, currently 0
on all measured designs). Under RSMT kinds the counter stays 0 —
the field is PD-constructor-specific; keep it (API stability) and
amend its doc comment to say so.

## Estimator refactor

`estimate_placement_parasitics` keeps its signature
(`(design, tech, rc: WireRc) -> NetParasitics`) and becomes:

```rust
pub fn estimate_placement_parasitics(
    design: &DesignDb, tech: &TechDb, rc: WireRc,
) -> NetParasitics {
    estimate_placement_parasitics_kind(
        design, tech, rc,
        PlacementTreeKind::SHIPPED, PlacementCapModel::CALIBRATED,
    )
}
```

New `pub(crate)` engine (replaces the `#[cfg(test)]`
`estimate_placement_parasitics_with_tree[_model]` closures — those
are migrated to kind calls and deleted; all existing call sites pass
one of the three known builders):

```rust
pub(crate) fn estimate_placement_parasitics_kind(
    design: &DesignDb, tech: &TechDb, rc: WireRc,
    kind: PlacementTreeKind, model: PlacementCapModel,
) -> NetParasitics
```

(Same return type as today — `estimate_placement_parasitics` is
infallible; `WireRc` is passed by value, matching the existing
signature.)

Internals of today's function are unchanged except:

- Pass 1 (rayon work items): dispatch on `kind` —
  - `Pd` → existing `placement_net_work_pd` + the
    `AtomicUsize` `check_passed` counter, so `SHIPPED = Pd`
    reproduces today's `pd_check_failed_nets` bit-for-bit.
  - `RsmtGreedy` / `RsmtPrecise` → `placement_net_work` with the
    corresponding rsmt fn; promote `placement_net_work` from
    `#[cfg(test)]` to `pub(crate)` non-test (the kind engine is
    compiled in production for the switch path).
- Pass 2 (edge pricing): unchanged — `PlacementDensity` built over
  **the same segments the chosen constructor emitted** (density is
  per-constructor by construction; coupling `κ·(len/2)·ρ̂` therefore
  differs across kinds, which is exactly what the per-ctor
  recalibration absorbs).
- Determinism: unchanged — rayon `par_iter` + `collect` preserves
  `design.nets()` order; segment order within a net follows each
  builder's own deterministic order. RSMT builders are already used
  in the deterministic congestion path, so no new nondeterminism is
  introduced. Byte-determinism gate: emit `pd`-kind SPEF twice on
  gcd and diff sha256 (same check placement-rc-model ran).

`PlacementCapModel` stays `pub(crate)` with pub fields
(`wire_cap_scale`, `coupling_kappa`) — the fallback W/C extraction
constructs `{1.0, 0.0}` / `{0.0, 1.0}` directly, and `emit` prices
candidates at fitted constants.

## W/C linearity (the measurement enabler)

Per net, the cap decomposes linearly: `cap_net(α,κ) =
α·W_net + κ·C_net` where `W_net = c_pf_per_um·Σ len_um` and
`C_net = Σ (len_um/2)·(ρ̂_u + ρ̂_v)`. W/C are extracted either via
the `NetRcTree` breakdown fields (preferred) or two estimator runs
at `{1,0}`/`{0,1}` (fallback — see measurement.md) — either way the
entire (α, κ) sweep then runs in Python over precomputed per-net
statistics, no Rust rerun per candidate. Association-order float
differences are ~1 ulp; acceptable for a sweep since final fitted
constants are re-emitted through real SPEF files, which is what
STA consumes.

`W_net` also serves Q1 directly: `W_net / c_pf_per_um = Σ len_um`
is the constructor's total tree wirelength in DBU — no separate
segment walk needed for the estimate side (still emit `wl_dbu` from
raw segments in the dump for an independent cross-check and for
driverless nets, which get segments but no cap entry).

## CTS plumbing (for Q4; bit-exact)

`measure_root` (`cts/tree.rs:432`) gains a `tree: PlacementTreeKind`
parameter and calls `estimate_placement_parasitics_kind(..., tree,
PlacementCapModel::CALIBRATED)`. CTS always uses `CALIBRATED` —
Q4 measures *runtime*, which is independent of (α,κ) (same tree
work, same edge count, same density shape); cap values under
non-PD kinds are not meaningful until recalibrated, and the shard
says so. The kind still has to be threaded because the *tree* —
not the constants — is what costs time.

Threading:

- `measure_root(db, tech, lib, sdc, cfg, tree, probe)` →
- `balance_clock_trees(..., inserted, tree, probe)` →
- `repair_clock_levels(..., inserted, tree, probe)` →
- today's `pub fn run_cts` body becomes
  `fn run_cts_impl(db, tech, lib, sdc, cfg, tree, probe)`;
  `pub fn run_cts(...)` keeps its signature and calls impl with
  `PlacementTreeKind::SHIPPED` and `probe = None`.
- `probe: Option<&AtomicUsize>` counts `measure_root` invocations —
  wall time alone conflates per-call cost × trial count, and
  different caps can change balance/repair decisions (a changed
  trial count is itself a finding). `None` in production costs one
  branch per call.
- `#[cfg(test)] pub(super) fn run_cts_with_tree(db, tech, lib,
  sdc, cfg, tree) -> Result<(CtsReport, usize)>` in `tree.rs`
  wraps `run_cts_impl` with `Some` probe and returns the report +
  `measure_root` call count — `mod tree` is private inside `cts`,
  and `pub(super)` matches the sibling fns
  (`balance_clock_trees` etc.); the test lives in `cts::tests` and
  reaches it as `super::tree::run_cts_with_tree`. Production API
  unchanged.
- `timing::phase("cts.measure_root.parasitics")` scope around the
  estimate call inside `measure_root`. Convention check:
  `timing.rs` documents "whole-pass boundaries only — never inside
  a per-iteration loop". `measure_root` is called per balance/repair
  *trial* on the calling (main) thread — the accumulator is
  thread-local and every drop lands on that thread, so the scope is
  mechanically safe; it is per-trial rather than per-pass, which
  the doc currently forbids. Resolution: amend the `timing.rs`
  module doc to carve out "per-trial scopes on the calling thread
  are permitted" (the real invariant is *no scopes inside
  `par_iter` bodies*, where drops land on worker threads the
  report never drains). Alternative if the carve-out is judged too
  cute: skip the scope and report kind-delta wall time + est_ms
  only. Add `timing.rs` to Files for the doc amendment.

Check: `balance_clock_trees`/`repair_clock_levels` are `pub(super)`
and called only from `run_cts` (tree.rs:1349,1352) — contained
diff. `measure_root` callers are all inside `tree.rs`.

## Migration of existing test call sites

`analysis/tests.rs` currently calls
`estimate_placement_parasitics_with_tree[_model]` at ~4 sites
(`test_placement_vs_spef_sta_agree` uses the PD builder +
`NEUTRAL`; the `measure_*_estimators_against_routed_truth` tests
iterate the rsmt builders — greedy+precise on gcd, precise on
picorv32). All migrate to
`estimate_placement_parasitics_kind` with the matching kind —
semantics identical (same builders, same models). The
`measure_*` tests stay print-only `#[test]`s exactly as today and
become the pre-registered before/after evidence harness.

## Rejected alternatives

- **Env var / CLI constructor switch** (`GRUS_TREE_KIND=pd|rsmt`):
  permanent measurement knob in production surface; cfg(test)
  emitters + SPEF files cover measurement without it. If a switch
  ships, `SHIPPED` const is the single point of change.
- **New tree algorithms or PD/RSMT hybrid in this ticket**: spec
  non-goal; `RsmtPrecise` is already the degree hybrid (exact
  4..=9, greedy elsewhere). A PD-below-K/RSMT-above-K hybrid is a
  *possible* ship variant the fanout-bucketed data may motivate —
  it would be a new `PlacementTreeKind` whose pass-1 picks the
  builder per net by degree, measured as its own "ctor" at the
  gate.
- **Keep closure-based `_with_tree` API alongside kind API**: two
  parameterizations of the same estimator is redundant; kind is the
  single mechanism (closures were a stepping stone).
- **Routing the density field through a fixed PD topology for all
  kinds** (isolate tree-length effect from coupling effect):
  rejected — the shipped model defines density over the emitted
  segments; per-ctor density is the honest model and recalibration
  absorbs the difference. The W/C decomposition still lets Python
  recompute couplings under any density choice if a follow-up wants
  the ablation.
- **Promoting emitters to a `grus-eda` subcommand or example**:
  heavier API commitment for measurement-only code that may become
  dead weight on a negative result; `#[ignore]`d tests + a Python
  probe match the placement-rc-model precedent.
