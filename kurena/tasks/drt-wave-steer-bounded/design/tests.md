# tests — pins for the bounded variant

Test surface for `drt-wave-steer-bounded`. Names are the design-time
intent; exact signatures follow `api.md`. All deterministic pins run
in the normal suite; measurement legs stay `#[ignore]` and are driven
by `measurement.md`.

## 1. Unit pins — `crates/grus-eda-core/src/drt/maze.rs`

`attach_surcharge_table` (pure helper) gets direct pins — no
`NetRun` needed:

- **mixed offers, base 0** — offers `{0, OCC_PENALTY}`-style spread:
  `RelativeMin` returns `base == 0` and `w == raw` (degenerates to
  `Absolute` when a clean target exists).
- **uniform positive offers** — every target offer `k > 0`
  (e.g. all `7` or all `ATTACH_BLOCK_PRICE`): `RelativeMin` returns
  `base == k`, every target `w == 0`, non-targets `0`; `Absolute`
  returns `base == 0`, targets `k`.
- **non-target exclusion** — a node reachable only via non-attachable
  or connected pins stays `0` and never contributes to `base`.
- **empty target set** — `base == 0`, all `w == 0`.

`extend_once` (existing `steer_fx`/`steer_offers`/`steer_run`
fixture) gains:

- **uniform-offer degeneration** — hand-built `attach_offers` where
  every unconnected attachable pin offers the same positive price:
  `RelativeMin` and `Absolute` must connect the *same* pin through
  the *same* attach node (argmin invariance), and the found-node
  census must still report `steer_blocked` for `paid ==
  attach_block_price` (raw recovery via `+ base`). This is the
  pin that proves the bound removes the *flood*, not the signal.
- Existing steer tests
  (`test_extend_once_steer_prefers_clean_attach`,
  `test_extend_once_steer_min_aggregation`,
  `test_extend_once_steer_blocked_custom_price`) pass
  `SteerSurcharge::RelativeMin` — their offer fixtures all have
  `base == 0`, so they are unchanged pins of the shipped behavior.

## 2. Integration pins — `crates/grus-eda-core/tests/drt.rs`

- **`test_wave_steer_disabled_inert`** (existing) — `OccMode::Disabled`
  + `wave_steer:true` must equal `GCD_OCC_OFF_DIGEST`
  (`0xb774792adf87d13e`); run once with `Absolute` and once with
  `RelativeMin` to prove the new knob is dead without the offer
  table.
- **`test_steer_surcharge_inert_without_steer`** (new) —
  `wave_steer:false` with `steer_surcharge` `Absolute` vs
  `RelativeMin` must both equal `GCD_ROUTE_DIGEST`
  (`0xb5e6912dae8f0634`): dead config both ways.
- **`test_wave_steer_determinism`** (existing, updated) — steered
  legs now carry the `RelativeMin` default; threads=1 vs threads=8
  must stay bit-identical (rayon contract).
- **`test_wave_steer_divergence`** (existing) — steered vs unsteered
  fixture expectation unchanged: `RelativeMin` is route-identical
  to `Absolute`, so any recorded divergence from unsteered stands.
- **`test_net_graph_rebuild_identity`** (existing) — unchanged; the
  offer table is still built once per attempt after seed/absorb.
- **`test_steer_surcharge_absolute_parity_gcd`** (new, `#[ignore]`,
  gcd-only, cheap relative to picorv32) — same-session
  `Absolute` vs `RelativeMin` steered legs must produce identical
  route digests and census; this is the executable form of the
  route-identity proof. Runs only if a measurement digest mismatches
  or for spot verification — not part of the default leg plan.

## 3. Shared legs and measurement surface

- `steer_leg_for` keeps `wave_steer:true`; with the `RelativeMin`
  default it now measures the **bounded** variant under the same
  test names (`test_maze_census_steer_{gcd,picorv32}`,
  `test_unrouted_probe_{gcd_steer,picorv32_steer}`). Doc comments are
  updated to say "bounded"; no rename (keeps leg commands stable).
- `shared_leg_cfg`/`route_fresh`/all `probe_unrouted` call sites gain
  the `steer_surcharge` argument (`RelativeMin` for steered legs,
  `SteerSurcharge::default()` for unsteered — dead config).
- Picorv32 steer census+probe must still share one process/`OnceLock`
  (separate invocations route twice); gcd may run its two steer tests
  in one process for the same reason.
- New observability asserted only in logs, not tests: `phases.pq_pops`
  per iteration (`drt: phases`) and `SlowNet.pops`
  (`drt: hard top`) under `GRUS_DRT_TIMING=1`.

## 4. What must NOT change

- `wave_steer=false` default route: `GCD_ROUTE_DIGEST` holds every
  run; goldens stay as committed while the default holds.
- `OccMode::Disabled`: `GCD_OCC_OFF_DIGEST` holds with steering on.
- Probe negotiation-share semantics: same classes/crosstab format;
  only the route leg's cost bound changes.
- No `#[ignore]`→default promotion without measured posture
  (`decision.md`).

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `attach_surcharge_table`
  pins, `extend_once` uniform-offer degeneration pin, existing steer
  test signature updates
- `crates/grus-eda-core/tests/drt.rs` — inertness/parity/determinism
  pins, shared-leg and probe call-site updates
- `crates/grus-eda-core/src/drt/probe.rs` — probe call-site updates
  (no new probe tests; mirror param only)
- `crates/grus-eda/src/main.rs` — none (CLI covered by build/clippy)
