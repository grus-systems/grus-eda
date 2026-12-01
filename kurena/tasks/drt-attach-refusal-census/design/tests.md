# tests — pins, prove-it-red, regression surface (rev 2: as-built + delta)

Rev-2 status: **all pins below landed in wip `189d6f8`** and the
prove-it-red flips were performed and recorded in the
`docs/results.md` entry. The only new test work is §4b — pinning
the picorv32 census literals that rev-1 left unpinned. Design-time
line numbers drift; anchors are function/test names.

As-built layout note: the crosstab assertions live **inside**
`test_unrouted_probe_gcd` / `test_unrouted_probe_picorv32` (rev-1
sketched a separate `test_attach_census_gcd`) — the shared leg
already routes once, so the census join is free. `attach_crosstab_
lines(name, rep, census)` is the shared print+invariant helper
(`tests/drt.rs` ~L2718): prints `cells`, `refusal_skips`,
`refusal_pin_skips`, `census_missing`; asserts `census_missing ==
0`, cells sum to the `u.failed` pin total, and every joined record
has `hard == true`.

## 1. `try_pin_paint`-level pins — LANDED (`maze.rs` mod tests)

`fx_paint` takes `census: &mut AttachAttemptCensus`; assertions read
`census[&PinId(0)]` via `fx_tally`:

- `test_try_pin_paint_census_attached` (~L7811) — `Attached`,
  `consumed_* == 0`.
- `test_try_pin_paint_census_empty_immovable` (~L7845) —
  `Refused(Empty)`, `skips.immovable == 1`, §4 invariant.
- `test_try_pin_paint_census_gate_off` (~L7880) — hard/`Disabled`
  gate-off vs soft-iter provisional attach.
- `test_try_pin_paint_census_tried` (~L7938) — `skips.tried` bucket
  + cross-call consume accounting.

## 2. `route_one_net`-level pins — LANDED

- `test_route_one_net_census_not_attempted` (~L7975).
- `test_route_one_net_census_reject_exhausted` (~L8032).
- `test_route_one_net_census_mixed_stays_empty` (~L8088) — the
  `immovable == 0` conjunct pin (prove-it-red target).
- `test_route_one_net_census_last_wins` (~L8131).

## 3. `route_prepared` + integration pins — LANDED

- `test_route_prepared_attach_census` (`maze.rs` ~L8175) — coverage,
  `Attached{Strict}`, `iter == 1`, `hard == false`,
  `prov_enabled == true` on the square fixture. (Rev-1's optional
  multi-attempt fold pin was not built — the merge is a plain
  `BTreeMap::insert` and last-wins is covered by the integration
  literals; noted here per rev-1's "note the choice" clause.)
- `test_unrouted_probe_gcd` — crosstab literals pinned:
  `cells.len() == 3`, `neg_attach_stub×empty = 53`,
  `neg_wave×not_attempted_pre_attach = 36`,
  `geom_pocket×not_attempted_pre_attach = 4`,
  `refusal_skips` `foreign_gate_off = 105` / `not_in_tree = 319` /
  `tried = 0` / `immovable = 0`.
- `test_unrouted_probe_picorv32` — join + invariants only (§4b
  adds the literals).
- `test_maze_determinism` — `leg.attach == route_fresh(leg).1`.
- `test_rayon_route_determinism` — threads 1/8/repeat-8
  `AttachCensus` equality.

## 4b. NEW — picorv32 census literal pins (the only remaining test work)

In `test_unrouted_probe_picorv32`, change the bare
`attach_crosstab_lines("picorv32", &rep, &leg.attach);` to bind the
tab (`let xt = …`) and add asserts using the values recorded in the
2026-12-01 `docs/results.md` entry (transcribed from the completed
5,227.63 s leg — **do not re-run the leg**; these literals are a
regression pin for future routing changes, not a re-measurement):

```rust
assert_eq!(xt.cells.len(), 6, "{:?}", xt.cells);
assert_eq!(xt.cells[&("neg_attach_stub", "empty")], 1539);
assert_eq!(xt.cells[&("neg_wave", "not_attempted_pre_attach")], 1312);
assert_eq!(
    xt.cells[&("neg_wave_obs_frontier", "not_attempted_pre_attach")],
    51
);
assert_eq!(
    xt.cells[&("neg_wave_unattributed", "not_attempted_pre_attach")],
    48
);
assert_eq!(
    xt.cells[&("geom_met3_bridge", "not_attempted_pre_attach")],
    466
);
assert_eq!(xt.cells[&("geom_pocket", "not_attempted_pre_attach")], 73);
assert_eq!(
    xt.refusal_skips[&("neg_attach_stub", "not_in_tree")],
    9213
);
assert_eq!(
    xt.refusal_skips[&("neg_attach_stub", "foreign_gate_off")],
    3099
);
assert_eq!(
    xt.refusal_pin_skips[&("neg_attach_stub", "not_in_tree")],
    1503
);
assert_eq!(
    xt.refusal_pin_skips[&("neg_attach_stub", "foreign_gate_off")],
    1539
);
assert_eq!(xt.refusal_skips[&("neg_attach_stub", "tried")], 0);
assert_eq!(xt.refusal_skips[&("neg_attach_stub", "immovable")], 0);
```

Consistency check before committing: the six cell values sum to
3,489 = the pinned `u.failed` total (already asserted in the same
test); `cells.len() == 6` matches the entry's cross-tab rows.
If any literal disagrees with what the implementer can derive
from the entry, the entry wins — fix the literal, not the entry,
and say so in the commit message. The test is `#[ignore]`d, so a
wrong literal cannot break `cargo test --workspace --profile
verify`; it surfaces only on the next deliberate picorv32 run.

Commit: `test: Pin picorv32 attach-census literals from the
recorded leg` — explicit path `crates/grus-eda-core/tests/drt.rs`.

## 5. Prove-it-red — DONE (recorded, no re-run needed)

Per the entry's "What ran": dropping the `immovable == 0`
conjunct turned `test_route_one_net_census_mixed_stays_empty` red;
dropping the `foreign_gate_off` increment turned
`test_try_pin_paint_census_gate_off` red; both reverted. Re-do
only if Phase B of `steps.md` forces a census-logic code change.

## 6. Regression surface — verify, don't re-derive

Must stay green unchanged (all confirmed green at planning-time
`cargo test -p grus-eda-core --profile verify`; workspace gate is
Phase B):

- `GCD_ROUTE_DIGEST`, `GCD_OCC_OFF_DIGEST`,
  `test_rayon_route_determinism`, `test_maze_determinism`,
  `test_maze_occupancy`, `test_res_hist_step_divergence`, e2e DEF
  determinism, `test_unrouted_probe_gcd`, `test_maze_census`.
- picorv32 ignored-leg literals: unchanged; §4b adds census pins.
- Goldens: committed state already reflects the run (DEF
  byte-identical; json `route_ms`-only diff) — no re-run.
