# place-pernet-diag — Test plan

Three layers: a synthetic per-net value test, an engine identity test, and a
CLI byte-identical/schema test. All are deterministic and PDK-free except the
CLI test, which uses the committed sky130/gcd fixtures like neighboring tests.

## 1. `wirelength.rs` — per-net values on a synthetic design

Add `test_per_net_hpwl_um_reports_net_values` in the existing `#[cfg(test)]`
module, reusing the `test_synthetic_wa_wirelength_and_gradient` fixture style
(`TechDb`/`DesignDb`/`StringInterner` built by hand). Build a minimal design
with **four cells, four pins, three nets**:

- `design_db.dbu_per_micron = 1024` (and `tech_db.dbu_per_micron = 1024`) so
  the chosen pin offsets are exactly representable in `f32`:
  `256 dbu = 0.25 um`, `512 dbu = 0.5 um`.
- One `MacroDef` (`MacroClass::Core`, `Orient::N` cells, `PlacementStatus::Placed`).
- Cells `c0..c3`, each with exactly one pin; `cell_pin_offsets = [0,1,2,3,4]`,
  `cell_pin_ids = [p0,p1,p2,p3]`.
- Every pin uses `pin_offset_x_dbu = 256`, `pin_offset_y_dbu = 512`, so
  `WaWirelengthPrecomp` yields `(pin_dx_um, pin_dy_um) = (0.25, 0.5)` for all
  pins (cells are `Placed` at DBU origin, so `pin_pos_dbu - cell_pos = offset`).
- Nets:
  - `net0`: pins `p0,p1,p2` on `c0,c1,c2` → pin_count 3.
  - `net1`: pin `p3` on `c3` → pin_count 1, hpwl 0.
  - `net2`: empty → pin_count 0, hpwl 0.
- `net_pin_offsets = [0, 3, 4, 4]`, `net_pin_ids = [p0, p1, p2, p3]`,
  `net_names = [net0, net1, net2]`; `pin_nets` consistent (`p0..p2 → net0`,
  `p3 → net1`).
- Positions under test:
  `cell_x_um = [10.0, 50.0, 100.0, 0.0]`,
  `cell_y_um = [20.0, 80.0, 30.0, 0.0]`.

Expected hand-computed value for `net0`:

- pin x: `10.25, 50.25, 100.25` → `dx = 90.0`
- pin y: `20.5, 80.5, 30.5` → `dy = 60.0`
- `hpwl_um = 150.0` exactly (all values are dyadic, so `f32`/`f64` is exact).

Assertions:

```rust
let precomp = WaWirelengthPrecomp::new(&design_db, &tech_db);
let per_net = compute_per_net_hpwl_um(&design_db, &precomp, &cell_x_um, &cell_y_um);
assert_eq!(per_net.len(), 3);
assert_eq!(per_net[0].net_id, 0);
assert_eq!(per_net[0].pin_count, 3);
assert_eq!(per_net[0].hpwl_um, 150.0);
assert_eq!(per_net[1].pin_count, 1);
assert_eq!(per_net[1].hpwl_um, 0.0);
assert_eq!(per_net[2].pin_count, 0);
assert_eq!(per_net[2].hpwl_um, 0.0);
assert_eq!(
    per_net.iter().map(|n| n.hpwl_um).sum::<f64>(),
    compute_hpwl_um(&design_db, &precomp, &cell_x_um, &cell_y_um),
);
```

This is the "verifiable per-net values" leg: the expected `150.0` is derived
by hand from the fixture coordinates, not from the implementation.

## 2. `nesterov.rs` — diagnostic emission + solver identity

Add `test_run_nesterov_placement_with_diag_matches_undagged` using the
existing `synthetic_design()` fixture (40 cells / 10 nets). Use a short config
so the test stays fast while still exercising both boundaries:

```rust
let config = NesterovConfig {
    target_density: 0.6,
    max_iters: 3,
    stop_overflow: -1.0, // never early-exit; exercises the post-loop path
    ..NesterovConfig::default()
};
```

Run both entry points on the same `design_db`/`tech_db` and assert:

- `res.cell_x_um == res_diag.cell_x_um` and `res.cell_y_um ==
  res_diag.cell_y_um` (exact `Vec<f32>` equality — the diagnostic pass must
  not perturb the solver).
- `iterations`, `converged`, `initial_overflow`, `final_overflow`,
  `initial_hpwl_um`, `final_hpwl_um` are all equal.
- `diag.cg_initial_place.len() == design_db.num_nets()` and
  `diag.global_placement.len() == design_db.num_nets()`.
- For every `PerNetHpwl`, `pin_count == design_db.net_pins(NetId(net_id)).len()`.
- `diag.global_placement` equals a fresh
  `compute_per_net_hpwl_um(&design_db, &WaWirelengthPrecomp::new(&design_db, &tech_db),
  &res.cell_x_um, &res.cell_y_um)` call — proving the post-GP boundary is the
  returned solution.
- `diag.global_placement.iter().map(|n| n.hpwl_um).sum::<f64>() ==
  res.final_hpwl_um` (same operand order as `compute_hpwl_um`; zeros for
  ≤1-pin nets do not change the sum).
- `diag.cg_initial_place` and `diag.global_placement` have identical
  `net_id`/`pin_count` sequences (same nets, two boundaries).

Do **not** assert `cg_initial_place` total equals `initial_hpwl_um`; they are
deliberately different boundaries (pre- vs. post-perturbation).

## 3. `crates/grus-eda/src/tests.rs` — CLI byte-identical + schema

Add `cli_place_diag_json` next to the other CLI e2e tests. Fixture paths
follow `cli_end_to_end_gcd_flow_and_validation` (`sky130_hd()` +
`tests/designs/gcd/gcd.floorplan.def`).

Steps:

1. Run `place` without the flag → `out_plain.def`.
2. Run `place` with `--diag-json <tmp>.json` → `out_diag.def`.
3. `assert_eq!(std::fs::read(out_plain), std::fs::read(out_diag))` — the DEF
   bytes must be identical.
4. Parse the JSON with `serde_json::from_slice::<serde_json::Value>` and
   assert:
   - `schema_version == 1`, `wirelength_unit == "um"`, `design == "gcd"`.
   - `phases.cg_initial_place.net_count == phases.global_placement.net_count`
     and `nets.len() == net_count` for both.
   - `phases.global_placement.total_hpwl_um` is finite and approximately
     equals `solver.final_hpwl_um` (`(a - b).abs() < 1e-6`).
   - `phases.cg_initial_place.total_hpwl_um` is finite.
   - Every `nets[]` entry has `net_id`, `name` (non-empty string),
     `pin_count`, `hpwl_um`; `net_id`s are contiguous from 0.
   - `solver.iterations > 0`, `solver.final_overflow` and
     `solver.final_hpwl_um` are finite. Do not hard-require
     `solver.converged == true` — non-convergence only warns on stderr and
     still writes the DEF, so the test should not couple to that outcome.
5. Remove temp files.

Also extend the existing parser smoke (`cli_parsers_reject_out_of_range_and_nan`
or a nearby parse test) with a `place ... --diag-json /tmp/x.json` argv that
must parse `Ok`.

## What is not tested here

- No picorv32 per-net values are asserted — that analysis is the follow-up
  ticket. The picorv32 leg in `steps.md` is byte-identical verification only.
- No golden DEF regeneration: the flag must not change outputs, so no
  `*.reference.json` or committed DEF changes are expected.
