# tests — pin changes for the default flip

Test surface for `drt-wave-steer-default`. The rule: **every
digest/census/probe pin names the route it expects** — steered
(default), explicit OFF (`wave_steer:false`), or Disabled. Values
are re-pinned only from measured sources (`model.md` §5 cites the
committed log per literal); the suite run then re-verifies them.

## 1. Shared legs (`tests/drt.rs` ~L1464–1579)

- `shared_leg`/`shared_leg_cfg` unchanged — they inherit the flipped
  `MazeConfig::default()`, so `GCD_LEG`/`PICORV32_LEG` become the
  steered legs automatically. `leg.cfg.wave_steer == true`,
  `leg.cfg.steer_surcharge == RelativeMin`.
- `GCD_OCC_OFF_LEG` unchanged — `OccMode::Disabled` gates the offer
  table off; `GCD_OCC_OFF_DIGEST` holds.
- `steer_leg_for` (~L1550) → **delegate to `leg_for`**: the explicit
  `wave_steer:true` config is now identical to `MazeConfig::default()`,
  so `GCD_STEER_LEG`/`PICORV32_STEER_LEG` `OnceLock`s are deleted and
  the function returns the default leg's cell. Rationale: identical
  configs must share one route execution — at picorv32 scale a second
  ~19 min route is pure waste, and the "census+probe share one
  `OnceLock`" invariant the ignored steer tests document stays true
  by construction. Doc comment updated: "steered" is now the default;
  the `_steer` test names are kept for `docs/results.md` lineage.
- `route_fresh` unchanged (uses `leg.cfg` — now steered).

## 2. Digest constants (~L2409–2436)

- `GCD_ROUTE_DIGEST` re-pinned `0xb5e6912dae8f0634` →
  `0x9e55ce1b47630d34` (steered = shipped route). Comment chain
  gains the drt-wave-steer-default entry.
- New `GCD_ROUTE_DIGEST_OFF = 0xb5e6912dae8f0634` — explicit-OFF pin
  for the inertness/divergence tests.
- `GCD_OCC_OFF_DIGEST` unchanged.

## 3. Probe call sites — mirror `leg.cfg`

`probe_unrouted` already takes `wave_steer`, `attach_block_price`,
`steer_surcharge`; every shared-leg call site switches from literals
to the leg's config so the probe always mirrors the route leg's
algorithm:

| call site | before | after |
|---|---|---|
| `test_unrouted_probe_gcd` (~L2817) | `false, ATTACH_BLOCK_PRICE, SteerSurcharge::default()` | `leg.cfg.wave_steer, leg.cfg.attach_block_price, leg.cfg.steer_surcharge` |
| `test_unrouted_probe_deterministic_gcd` (~L2907) | same literals | same mirror |
| `test_unrouted_probe_picorv32` (~L3056) | same literals | same mirror |
| `test_unrouted_probe_gcd_steer` (~L2883) | `true, ATTACH_BLOCK_PRICE, leg.cfg.steer_surcharge` | `leg.cfg.wave_steer` in place of `true` (now true via default) |
| `test_unrouted_probe_picorv32_steer` (~L3164) | same | same |
| fixture probe tests (~L2948/2978/3023) | `false` literals | unchanged — route cfg pinned OFF (§4), so `false` stays the mirror |

## 4. Explicit-OFF fixture pins

Every small-fixture `MazeConfig::default()` becomes
`MazeConfig { wave_steer: false, ..MazeConfig::default() }` — the
fixture's expected outcome was measured unsteered and steer moves
the attach/wave death boundary:

- `test_maze_cases` (~L1808)
- `test_route_nets_progress_hook` (~L1926)
- `test_maze_guide_escape` (~L2039)
- `test_maze_pin_collision` (~L2330)
- `test_unrouted_probe_pin_collision` (~L2935)
- `test_unrouted_probe_geom_disjoint` (~L2967)
- `test_unrouted_probe_geom_obs_sealed` (~L2998)
- `test_emit_unrouted_fixture` (~L4524)

Exception — `test_net_graph_rebuild_identity` (~L3811) routes full
gcd inputs and asserts config-agnostic streamed==bulk equality: it
rides the steered default deliberately (shipped-config coverage).

## 5. Re-pinned route-level literals

- `maze_census` gcd digest assert → `GCD_ROUTE_DIGEST` (steered).
- `test_unrouted_probe_gcd` literals → steered values (`model.md`
  §5: nets 70, pins 84, cells 40/40/4, skips 76/244, classes
  40/40/4) — source `gcd.drt.wave-steer-bounded.bg.log`.
- `test_unrouted_probe_picorv32` literals → steered values
  (`model.md` §5: nets 1814, pins 3188, cells 1077/1477/51/44/466/73,
  skips 6528/2088, pin-skips 1076/1077, bridged 124) — source
  `picorv32.drt.closure-cost.cs.log`. `#[ignore]`d — no suite cost.
- `test_displacer_ripup_divergence`: `both`/`rh0` asserts stay on
  `GCD_ROUTE_DIGEST` (now steered — correct by construction since
  `leg.cfg` *is* BothParties+steered); `assert_ne(disp, both)` is a
  **verify-by-run** item — if Displacer converges to the steered
  route, pin `wave_steer:false` inside `route_with` instead.
- `test_res_hist_step_divergence`: `ne(step4, step0)` verify-by-run
  under steered; same OFF fallback.
- `test_wave_steer_divergence` (ignored): OFF arm changes from
  `leg.route` (now steered) to a fresh `wave_steer:false` route —
  the prove-it-red comparison becomes shipped-steered vs opt-out.

## 6. CLI parse test (`main.rs` `cli_drt_parses` ~L3495)

Add a `wave_steer`/`no_wave_steer` block mirroring the `self_drc`
block: bare argv → both false; `--wave-steer` alone →
`(true,false)`; `--no-wave-steer` alone → `(false,true)`;
`--no-wave-steer --wave-steer` → `(true,false)`;
`--wave-steer --no-wave-steer` → `(false,true)` (last wins).

## 7. Library unit tests (`maze.rs` `#[cfg(test)]`)

- Positional `wave_steer` args (`route_one_net` ~L8138 passes
  `false`; `extend_once` steer fixtures build offers directly):
  unaffected.
- `route_prepared` + `MazeConfig::default()` sites (~L8509, ~L9883,
  ~L12564, ~L12684): inherit steered — verify via
  `cargo test -p grus-eda-core --lib`; pin `wave_steer:false` only
  on actual divergence (record which in the commit message).

## 8. What must NOT change

- `wave_steer=false` reproduction: `GCD_ROUTE_DIGEST_OFF` and the
  picorv32 OFF digest `0x1fd7693db8b786c4` remain reproducible —
  inertness pins + the opt-out byte-identity leg prove it.
- `GCD_OCC_OFF_DIGEST`: Disabled is steer-invariant.
- Determinism/rayon contracts: `test_rayon_route_determinism`,
  `test_displacer_rayon_determinism`, `test_maze_determinism`,
  `test_wave_steer_determinism` (ignored), probe determinism.
- Probe format/classes/crosstab semantics — only the route leg's
  default selection changed.
- `#[ignore]` status of measurement legs — no promotion without a
  measured reason (suite runtime bound).

## Files

- `crates/grus-eda-core/tests/drt.rs` — all of the above
- `crates/grus-eda/src/main.rs` — `cli_drt_parses` block
- `crates/grus-eda-core/src/drt/maze.rs` — unit-test verify-by-run
