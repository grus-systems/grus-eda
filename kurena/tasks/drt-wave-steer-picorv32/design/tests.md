# tests — test-side changes

All changes in `crates/grus-eda-core/tests/drt.rs` plus the unit
pins in `crates/grus-eda-core/src/drt/maze.rs`'s test module.
Nothing here pins steered literals — steered output is
configuration-dependent; measurements are recorded in
`docs/results.md`, not asserted.

## 1. Shared-leg refactor (api.md §2)

- `shared_leg` → `shared_leg_cfg(name, cfg, cell)`; `shared_leg`
  delegates with `MazeConfig { occ, ..Default }` — zero behavior
  change for `GCD_LEG`/`GCD_OCC_OFF_LEG`/`PICORV32_LEG`.
- New `GCD_STEER_LEG`/`PICORV32_STEER_LEG` `OnceLock`s +
  `steer_leg_for(name)` (`wave_steer: true`, otherwise default —
  `threads: 0` = rayon default, same as today).
- `maze_census_steer` reads `steer_leg_for(name)`; printed fields
  unchanged (`guided/routed/unrouted/ms/digest`, `iter_progress`,
  `iter_prov`) plus the per-net `unrouted` block for OFF/ON diff.
- `test_unrouted_probe_gcd_steer` routes via `steer_leg_for("gcd")`
  and gains `attach_crosstab_lines` (invariants only).
- New `test_unrouted_probe_picorv32_steer` — `#[ignore]`d;
  `steer_leg_for("picorv32")` → `probe_unrouted(…, 0, true,
  ATTACH_BLOCK_PRICE)` → `probe_report_lines("picorv32-steer", …)`
  → `assert_probe_coverage` → `attach_crosstab_lines`. Doc comment
  names it a measurement leg (runtime bound like the census).

Doc comments on `test_maze_census_steer_picorv32` /
`test_unrouted_probe_picorv32_steer` must state the **one-process
rule**: run both filters in a single `cargo test` invocation so
the `OnceLock` shares one route; separate invocations route twice.

## 2. Inertness / plumbing pins

- `test_attach_block_price_inert_without_steer` (tests/drt.rs,
  gcd leg — cheap since `GCD_LEG` is shared):
  `MazeConfig { wave_steer: false, attach_block_price: 1, .. }`
  must reproduce `GCD_ROUTE_DIGEST` — the knob is dead config
  unless steering builds the offer table.
- `test_attach_offer_block_price_passthrough` (maze.rs unit): an
  inadmissible `(pi, v)` returns the *configured* price, not the
  const — extend `test_attach_offer_scoring` or add a sibling
  calling `attach_offer(…, block_price = 7)`.
- `test_extend_once_steer_blocked_custom_price` (maze.rs unit):
  one existing `test_extend_once_steer_*` fixture re-run with a
  non-default `attach_block_price` asserting `steer_blocked`
  counts against the configured value (the `==` threshold moved
  with the param, not the const).
- All existing `attach_offer`/`extend_once`/`route_one_net`/
  `probe_unrouted` call sites gain the new trailing arg —
  `ATTACH_BLOCK_PRICE` everywhere except the pins above.

## 3. Conditional sweep leg (only if decision.md §2.2 accepts env)

`test_wave_steer_sweep_picorv32` — `#[ignore]`d; requires
`GRUS_DRT_BLOCK_PRICE` (panic with usage message when unset —
never a silent skip); routes + probes at the env price; prints
the census field set + crosstab; coverage asserts only. Gcd twin
optional (CLI legs cover the sweep; add only if probe-per-point
is wanted).

## 4. What must stay green (verify profile)

- `test_wave_steer_disabled_inert`, `test_maze_occupancy`
  (`GCD_OCC_OFF_DIGEST`), `test_unrouted_probe_gcd` literals
  (80/93; 53/36/4), `test_rayon_route_determinism`,
  `test_net_graph_rebuild_identity`, all `test_attach_offer_*` /
  `test_extend_once_steer_*` fixture pins (updated signatures,
  same assertions at `ATTACH_BLOCK_PRICE`).
- `#[ignore]`d picorv32 literals in `test_unrouted_probe_picorv32`
  are re-verified by Leg OFF — no re-pinning (values must match;
  a mismatch is a bug, not a re-pin).
