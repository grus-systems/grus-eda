# model — the default-flip decision and the test-pin matrix

`overview.md` is the what; this file is the decision record and the
audit. Every claim cites code or a committed log.

## 1. Library default vs CLI-only default — decision: flip `MazeConfig::default()`

The spec leaves this open ("either is acceptable if the user-facing
default is steered and every test pin is explicit"). We flip the
**library** default. Rationale:

1. **The pre-registered rule names it.** `drt-wave-steer-bounded/
   design/decision.md` §1's default-on row reads "flip `wave_steer`
   default to `true` with `RelativeMin`; re-pin affected
   goldens/probe shares **by name** in the same commit", and its
   Files section lists `crates/grus-eda-core/src/drt/maze.rs —
   wave_steer default flip`. The gate was written for the library
   default.
2. **`MazeConfig::default()` is the shipped-posture carrier for
   every knob.** `occ`, `max_iters`, `res_hist_step`, `ripup`,
   `steer_surcharge`, `attach_block_price` all document their
   `Default` value as the shipped value and the CLI mirrors it. A
   CLI-only flip would create the codebase's only CLI/library
   divergence — `grus-eda drt` would ship a route that
   `MazeConfig::default()` does not produce.
3. **The test legs are built on `Default`.** `shared_leg`/`leg_for`
   construct `MazeConfig { occ, ..MazeConfig::default() }` — "the
   default route". Under a CLI-only flip those legs would keep
   measuring the *non-shipped* route while the golden DEFs regenerate
   under the shipped one — the suite would pin a route nothing
   ships.
4. **The spec's pin language presumes it.** "unsteered pins must
   pass `wave_steer=false` explicitly" only has work to do if the
   default becomes steered.

Cost acknowledged: every `MazeConfig::default()` / `..Default`
consumer in tests inherits the flip — the audit below is the price,
and it is bounded (one file of test code plus five library call
sites).

## 2. Digest map (authoritative — supersedes spec's loose label)

| route | gcd `route_digest` | picorv32 `route_digest` |
|---|---|---|
| OFF, `OccMode::Enabled` (`wave_steer=false`) | `0xb5e6912dae8f0634` | `0x1fd7693db8b786c4` |
| Steered `RelativeMin` (new default) | `0x9e55ce1b47630d34` | `0x8d2f2d7cd8944174` |
| `OccMode::Disabled` (steer gated off either way) | `0xb774792adf87d13e` | — |

Sources: `tests/drt.rs` const block ~L2427–2436 (OFF + Disabled),
`tests/designs/gcd/gcd.drt.closure-cost.cg.log` L92 (steered gcd),
`tests/designs/picorv32/picorv32.drt.closure-cost.cs.log` L407
(steered picorv32), `docs/results.md` 2026-12-02/03 entries.

`spec/goal.md` calls `0x9e55ce1b47630d34` an "old OFF digest" — it
is the **steered** gcd digest. The OFF gcd value is
`0xb5e6912dae8f0634`. No constant is re-pinned to the spec's
mislabeled value; this note is the record.

### Constant plan (`tests/drt.rs` ~L2409–2436)

- `GCD_ROUTE_DIGEST` → **re-pin to the steered value**
  `0x9e55ce1b47630d34`: it names "the production route", which is
  now the steered default. The long re-pin comment chain gains an
  entry: "drt-wave-steer-default: `wave_steer` ships `true` with
  `RelativeMin`; the pinned route is the steered one — the OFF
  value moved to `GCD_ROUTE_DIGEST_OFF`".
- New `GCD_ROUTE_DIGEST_OFF = 0xb5e6912dae8f0634` — the explicit
  `wave_steer:false` reproduction pin (inertness tests, the
  divergence test's OFF arm).
- `GCD_OCC_OFF_DIGEST` unchanged — `Disabled` is steer-invariant by
  the offer-table gate.

## 3. Which route each shared leg produces after the flip

`shared_leg(name, occ, cell)` builds `MazeConfig { occ, ..Default }`:

| leg | `occ` | `wave_steer` (inherited) | route |
|---|---|---|---|
| `GCD_LEG` / `leg_for("gcd")` | Enabled | **true** | steered `0x9e55…` — the shipped default |
| `PICORV32_LEG` / `leg_for("picorv32")` | Enabled | **true** | steered `0x8d2f…` — the shipped default |
| `GCD_OCC_OFF_LEG` | Disabled | true (gated off) | `0xb774…` — byte-identical, unchanged |
| `GCD_STEER_LEG` / `PICORV32_STEER_LEG` | — | — | **deleted** — config now identical to the default legs |

`steer_leg_for` becomes an alias of `leg_for` (return the same
`OnceLock` cell). Keeping separate cells would route the identical
config twice — at picorv32 scale (~19 min CS leg) that is the
load-bearing saving, and it preserves the "census+probe share one
route" invariant the ignored steer tests already rely on. The
`_steer` ignored tests stay (measurement-leg names referenced by
`docs/results.md` entries); their probe calls switch to mirroring
`leg.cfg.wave_steer`/`attach_block_price`/`steer_surcharge` like the
non-steer probe tests will.

There is **no new OFF shared leg**: the only OFF pins are fresh
gcd routes with explicit `wave_steer:false` (~3 s each — cheaper
than a OnceLock), and no test pins an OFF picorv32 route.

## 4. Test-pin matrix (`tests/drt.rs`)

"Steered" = rides `leg.cfg` (now `wave_steer:true`,
`RelativeMin`); "explicit OFF" = literal `wave_steer:false` in the
`MazeConfig`; "Disabled" = `OccMode::Disabled`.

| test | route under test | pin action |
|---|---|---|
| `test_maze_census` (gcd, non-ignored) | steered leg | `GCD_ROUTE_DIGEST` re-pinned to `0x9e55…`; unrouted census prints become the default-path record |
| `test_maze_census_picorv32` (ignored) | steered leg | no digest pin exists; accounting asserts hold; doc says default path |
| `maze_census_steer` + `test_maze_census_steer_{gcd,picorv32}` (ignored) | default leg via `steer_leg_for`→`leg_for` | unchanged asserts (prints only); "(wave_steer)" label stays accurate; doc notes steer == default |
| `test_unrouted_probe_gcd` (non-ignored) | steered leg | probe args → `leg.cfg.*`; **all literals re-pinned to steered values** (§5) |
| `test_unrouted_probe_deterministic_gcd` | steered leg | probe args → `leg.cfg.*`; determinism asserts unchanged |
| `test_unrouted_probe_gcd_steer` (ignored) | default leg | probe args → `leg.cfg.*`; coverage-only, unchanged |
| `test_unrouted_probe_picorv32` (ignored) | steered leg | probe args → `leg.cfg.*`; **all literals re-pinned to steered values** (§5) |
| `test_unrouted_probe_picorv32_steer` (ignored) | default leg | probe args → `leg.cfg.*`; unchanged |
| `test_unrouted_probe_{pin_collision,geom_disjoint,geom_obs_sealed}` (fixture arms) | fixture | **explicit OFF** cfg + probe `false` — measured classifications were taken unsteered; steer moves the neg_wave/neg_attach_stub boundary |
| `test_wave_steer_disabled_inert` | Disabled + `wave_steer:true` | unchanged — `GCD_OCC_OFF_DIGEST` both surcharges |
| `test_attach_block_price_inert_without_steer` | explicit OFF + `attach_block_price:1` | digest → `GCD_ROUTE_DIGEST_OFF` |
| `test_steer_surcharge_inert_without_steer` | explicit OFF ×2 surcharges | digest → `GCD_ROUTE_DIGEST_OFF` |
| `test_wave_steer_divergence` (ignored) | steered leg vs fresh explicit-OFF route | rework: OFF arm becomes the fresh `wave_steer:false` route (was `leg.route`); `assert_ne` still meaningful — shipped steered vs opt-out |
| `test_wave_steer_determinism` (ignored) | explicit `wave_steer:true` threads 1v8 | unchanged (now equals shipped config) |
| `test_steer_surcharge_absolute_parity_gcd` (ignored) | explicit steered, Absolute vs RelativeMin | unchanged |
| `test_res_hist_step_divergence` | steered leg (`..leg.cfg`) | **verify by run**: `ne(step=4, step=0)` must still hold under steered; `off == leg.route` holds by construction. Fallback: pin `wave_steer:false` in `route_with` if divergence dies |
| `test_displacer_ripup_divergence` | steered leg (`..leg.cfg`) | `both`/`rh0` digest asserts → `GCD_ROUTE_DIGEST` (steered) hold by construction; **`assert_ne(disp, both)` must be re-verified under steered** — fallback: explicit OFF in `route_with` |
| `test_displacer_ripup_occ_disabled` | Disabled + Displacer | unchanged — `GCD_OCC_OFF_DIGEST` |
| `test_displacer_rayon_determinism` | steered + Displacer, threads 1v8 | determinism contract holds; same divergence caveat as above (it already requires `prov_collisions > 0`) |
| `test_rayon_route_determinism` | steered leg, threads 1/8/8 | contract is config-agnostic; holds; runtime ~3×3 s |
| `test_maze_determinism` (+ picorv32 ignored) | steered leg, `route_fresh` | holds |
| `test_net_graph_rebuild_identity` | `MazeConfig{threads, ..Default}` → steered | streamed==bulk census is config-agnostic; holds |
| `test_maze_occupancy` | steered leg vs Disabled leg | `on != off` digest/census holds; `GCD_OCC_OFF_DIGEST` unchanged |
| `emit_gate` / `test_emit_selfdrc_{gcd,picorv32}` / `test_emit_roundtrip_gcd` / `test_emit_via_default_consistency` | steered leg emit | self-DRC 50-rule subset must stay clean; `area_/notch_/hole_residuals` empty; unrouted set re-pinned via regenerated `ours.reference.json` (§6) |
| `test_preemit_gcd` / `test_preemit_foreign_pin` | steered leg emit | `test_preemit_gcd` asserts **zero** pre-emit findings on the steered DEF — a hard quality gate; foreign-pin arm is a mechanism fixture, holds |
| `test_emit_fail_proof` / `test_emit_determinism` / `test_rayon_emit_serial_identity` | steered leg emit | gate-vacuity injection + byte/digest determinism contracts — config-agnostic, hold |
| `test_e2e_ours_def_deterministic_gcd` | steered leg emit vs committed DEF | golden regenerated (§6) |
| `test_e2e_ours_reference_{gcd,picorv32}` | committed `*.ours.reference.json` files | gcd regenerated; picorv32 stays the pre-flip OFF golden unless the optional leg runs — file-consistency gate stays green either way; `PINNED_LEF_RESIDUALS` re-checked on whatever golden ships |
| `test_emit_unrouted_fixture`, `test_maze_cases`, `test_route_nets_progress_hook`, `test_maze_guide_escape`, `test_maze_pin_collision` | small fixtures | **explicit OFF** — mechanism fixtures whose expectations were measured unsteered (`test_maze_guide_escape`'s occ-disabled contrast arm inherits the pinned-OFF base cfg) |

### Fixture rule (applies to every `MazeConfig::default()` site in `tests/drt.rs` outside the shared-leg builders)

Small hand-built fixtures pin `wave_steer:false` explicitly —
`MazeConfig { wave_steer: false, ..MazeConfig::default() }` —
because their expected outcomes (FailKind, probe `RootCause`,
iteration event sequences, emit records) were measured under the
unsteered algorithm and steer legitimately moves the
attach/wave death boundary. Sites: `test_maze_cases` (~L1808),
`test_route_nets_progress_hook` (~L1926), `test_maze_guide_escape`
(~L2039), `test_maze_pin_collision` (~L2330), the occ-disabled arm's
base `cfg` (~L2280 region — the `Disabled` arm is steer-invariant
either way; pin OFF for uniformity), `test_unrouted_probe_pin_collision`
(~L2935), `test_unrouted_probe_geom_disjoint` (~L2967),
`test_unrouted_probe_geom_obs_sealed` (~L2998),
`test_emit_unrouted_fixture` (~L4524). The probe calls in the three
probe fixture tests already pass `false` — they stay, now consistent
with the pinned-OFF route.

`test_net_graph_rebuild_identity` (~L3811) is the exception: it
routes the *full gcd* inputs and asserts streamed==bulk census —
config-agnostic, so it rides the steered default (and gains shipped-
default coverage for free).

## 5. Re-pinned literals — measured sources

### gcd probe (`test_unrouted_probe_gcd`) — source `tests/designs/gcd/gcd.drt.wave-steer-bounded.bg.log` (bounded `RelativeMin`, identical args to the updated call)

- `rep.nets.len()`: 80 → **70**; pins: 93 → **84**; `unguided` 0 (golden join unchanged — empty)
- `xt.cells.len()`: 3 — `{("neg_attach_stub","empty"):40, ("neg_wave","not_attempted_pre_attach"):40, ("geom_pocket","not_attempted_pre_attach"):4}`
- `refusal_skips`: `foreign_gate_off` 105→**76**, `not_in_tree` 319→**244**, `tried` 0, `immovable` 0
- `refusal_pin_skips`: `foreign_gate_off`→**40**, `not_in_tree`→**40**
- `class_counts`: `neg_attach_stub` 53→**40**, `neg_wave` 36→**40**, `geom_pocket` 4 (unchanged)
- `route_digest(&leg.route)` → `GCD_ROUTE_DIGEST` (now steered `0x9e55…`)

### picorv32 probe (`test_unrouted_probe_picorv32`, ignored) — source `tests/designs/picorv32/picorv32.drt.closure-cost.cs.log`

- `rep.nets.len()`: 2137 → **1814**; pins: 3489 → **3188**; `unguided` 67 (guide-absent io pins — steer-invariant, golden join unchanged)
- `xt.cells.len()`: 6 — `("neg_attach_stub","empty")`:1539→**1077**, `("neg_wave","not_attempted_pre_attach")`:1312→**1477**, `("neg_wave_obs_frontier","not_attempted_pre_attach")`:51, `("neg_wave_unattributed","not_attempted_pre_attach")`:48→**44**, `("geom_met3_bridge","not_attempted_pre_attach")`:466, `("geom_pocket","not_attempted_pre_attach")`:73
- `refusal_skips`: `not_in_tree` 9213→**6528**, `foreign_gate_off` 3099→**2088**, `tried` 0, `immovable` 0
- `refusal_pin_skips`: `not_in_tree` 1503→**1076**, `foreign_gate_off` 1539→**1077**
- `bridged_union_nets` (the `GuideUnion::Bridged` filter assert):
  136 → **124**; `net_counts()["geom_met3_bridge"]` stays **32**;
  class pin counts `geom_met3_bridge`=466, `geom_pocket`=73,
  `neg_wave_obs_frontier`=51 unchanged — only the negotiation
  classes move
- `class_counts`: `neg_attach_stub`→**1077**, `neg_wave`→**1477**, `geom_met3_bridge` 466, `geom_pocket` 73, `neg_wave_obs_frontier` 51, `neg_wave_unattributed`→**44**; zeros unchanged

Both logs were produced by the `_steer` ignored tests with
`wave_steer:true` + `ATTACH_BLOCK_PRICE` + `RelativeMin` — the exact
args the updated non-steer tests will pass via `leg.cfg.*`, so the
numbers transfer without a new measurement leg. The suite run still
re-executes them (gcd probe ~0.1 s; picorv32 stays `#[ignore]`d).

## 6. Library unit-test audit (`maze.rs` `#[cfg(test)]`)

- `route_one_net` calls pass `wave_steer` **positionally** — the
  fixture at ~L8138 passes literal `false` → unaffected.
- `extend_once` steer fixtures (`steer_fx`/`steer_offers`/`steer_run`,
  ~L10809+) build offers explicitly → unaffected by the `Default`
  flip.
- `route_prepared` sites using `MazeConfig::default()` /
  `..Default` (~L8509 area patches, ~L9883 attach census,
  ~L12564 + ~L12684 rip-up bad-set): inherit `wave_steer:true`.
  Their asserts are relative (BothParties vs Displacer digests) or
  mechanism-level on trivial fixtures where `RelativeMin`
  degenerates — **verify by `cargo test -p grus-eda-core --lib`**;
  pin `wave_steer:false` only where a fixture actually diverges,
  and record which.

## 7. Golden-file dependency chain

`gcd.drt.ours.routed.def` + `gcd.drt.ours.reference.json` are the
pre-flip OFF artifacts. After the flip:

- `test_e2e_ours_def_deterministic_gcd` byte-compares steered emit
  vs the committed DEF → **must regenerate** (`measurement.md` §3).
- `test_emit_roundtrip_gcd` joins the unrouted set to
  `ours_router.unrouted` in the reference json → **must regenerate**.
- `test_e2e_ours_reference_gcd` validates the regenerated json's
  taxonomy join — gcd's `PINNED_LEF_RESIDUALS` set is empty, so any
  ours-only `lef_expressible` finding on the steered emit fails the
  gate. That is a real quality signal (steer must not commit illegal
  geometry), not a pin to loosen.
- `emit_gate`/`test_emit_selfdrc_gcd` run the 50-rule subset on the
  steered DEF — same story: clean or investigate.
- picorv32 goldens: `test_e2e_ours_reference_picorv32` reads the
  committed (OFF) json — stays green unchanged; regeneration is the
  optional leg. `PINNED_LEF_RESIDUALS` picorv32 pins
  (`li.3`=19, `met1.2`=150) were measured on the OFF emit — a steered
  regen that shifts them re-pins **by name** from the new Magic run,
  never silently.

## Files

- `crates/grus-eda-core/tests/drt.rs` — leg dedup, constants,
  probe args, re-pinned literals, explicit-OFF fixture pins
- `crates/grus-eda-core/src/drt/maze.rs` — `Default` flip + doc;
  unit-test verify-by-run
- `crates/grus-eda/src/main.rs` — see `api.md`
- `tests/designs/gcd/`, `tests/designs/picorv32/` — goldens +
  extracts per `measurement.md`
