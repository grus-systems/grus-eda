# drt-wave-steer-default — overview

Spec of record: `kurena/tasks/drt-wave-steer-default/spec/{goal,acceptance}.md`.

`drt-wave-steer` (§3.4 attach-cost-aware wave steering) shipped
opt-in; `drt-wave-steer-bounded` replaced the unbounded surcharge
with `SteerSurcharge::RelativeMin` (route-identical, wave flood
gone) but measured `route_ms` 5.10× same-session OFF — over the
standing ≤1.5× gate — so `wave_steer` stayed `false`. The named
residual was iter-8 `closure` (`try_pin_paint`). `drt-closure-cost`
fixed that cost center with an output-invariant `LayerPieces`
frontier: steered `route_ms` 4,180,557 → 1,140,737 ms with digests
bit-identical, and the same-session CS/CO ratio landed at **1.092×
≤ 1.5×** — every row of the pre-registered default-on rule
(`drt-wave-steer-bounded/design/decision.md` §1) is now green. The
jpeg JS/JO legs (`--max-iters 2`) add scale evidence: `route_ms`
1.103×, unrouted −7.7 %.

This ticket flips the posture: `grus-eda drt` with no steer flags
routes the **steered `RelativeMin`** variant, and an opt-out flag
reproduces the pre-flip OFF route byte-identically. It is a
**default-selection** ticket, not a mechanism change: the wave,
offer table, surcharge normalization, occupancy modes, and
iteration structure are untouched. The only behavioral delta is
which `MazeConfig.wave_steer` value the shipped defaults carry.

## What flips

- `MazeConfig::default().wave_steer`: `false` → `true`
  (`steer_surcharge` already defaults to `RelativeMin`).
- CLI: `--no-wave-steer` added as the opt-out; `--wave-steer`
  stays as the explicit-on override partner (last-one-wins, the
  `self_drc`/`no_self_drc` clap idiom).
- `grus-eda drt` with no steer flags ⇒ steered route; with
  `--no-wave-steer` ⇒ the pre-flip OFF route, digest-identical.

## Digest map (corrected — spec labels one value loosely)

| route | gcd | picorv32 |
|---|---|---|
| OFF / unsteered (`wave_steer=false`) | `0xb5e6912dae8f0634` | `0x1fd7693db8b786c4` |
| Steered `RelativeMin` (new default) | `0x9e55ce1b47630d34` | `0x8d2f2d7cd8944174` |
| `OccMode::Disabled` (either steer setting — gated off) | `0xb774792adf87d13e` | — |

`spec/goal.md` lists `0x9e55ce1b47630d34` among "the old OFF
digests"; that value is the **steered** gcd digest — the OFF gcd
digest is `0xb5e6912dae8f0634`. The opt-out must reproduce
`0xb5e6912dae8f0634`/`0x1fd7693db8b786c4`; `model.md` §2 records
the correction so no pin is "fixed" to the spec's mislabeled value.

## Scope

1. **CLI** (`crates/grus-eda/src/main.rs`): add `--no-wave-steer`
   with mutual `overrides_with`; resolve
   `wave_steer: args.wave_steer || !args.no_wave_steer` in the
   `MazeConfig` literal; update help text on `wave_steer`,
   `attach_block_price`, `steer_surcharge` (steering is the
   default, not an opt-in); extend `cli_drt_parses`.
2. **Library default** (`crates/grus-eda-core/src/drt/maze.rs`):
   `MazeConfig::default().wave_steer` → `true`; field doc updated.
   Decision + rationale in `model.md` §1.
3. **Test pins** (`crates/grus-eda-core/tests/drt.rs` +
   `maze.rs` unit tests): audit every digest/census/probe pin —
   default-path pins take the steered values (recorded in committed
   leg logs, re-verified by running), unsteered pins pass
   `wave_steer:false` explicitly. Full matrix in `tests.md`.
4. **Goldens**: `gcd.drt.ours.routed.def` and
   `gcd.drt.ours.reference.json` regenerate under the steered
   default (`measurement.md` §3 — ordering is load-bearing: the
   opt-out byte-identity check runs against the *pre-flip* golden
   first). picorv32 golden regeneration is the optional leg.
5. **Docs**: `docs/status.md` posture → default-on with evidence
   pointers; `docs/e6-drt.md` / `docs/e6-negotiation.md` steer
   sections match shipped behavior; dated `docs/results.md` entry
   records the flip and the JS/JO + CS/CO numbers; the jpeg
   `--max-iters 2` limitation stays named.
6. **Version**: workspace bump in the flip commit — `0.18.0`
   (minor: the default flip is a breaking change to CLI output and
   to `MazeConfig::default()` consumers; rationale in
   `decision.md` §4).

## Non-goals

- No mechanism change: no new knobs, no iteration scoping, no
  windowed steering, no `Absolute` removal (`Absolute` remains the
  unbounded-reproduction escape via `--steer-surcharge absolute`).
- No picorv32 *required* leg: the default-path leg and golden
  regen run only if runtime allows; otherwise the pre-flip pin is
  named in `docs/results.md`.
- No `ripup`/`res_hist_step`/`occ` default changes.

## Leg inventory

| leg | shape | est. wall | produces |
|---|---|---|---|
| gcd default-path census+probe | `test_maze_census` + `test_unrouted_probe_gcd`, release, one process | seconds–minutes (steered gcd `ms=3205` in the CG log) | steered digest/census/probe extract → committed log |
| opt-out byte-identity | release `grus-eda drt --no-wave-steer` on gcd inputs, `cmp` vs pre-flip `gcd.drt.ours.routed.def` | one route (~s–min) | byte-identity proof + extract |
| gcd golden regen | `generate_drt_ours.sh gcd` then `check_drt_ours.sh gcd` (container) | route + Magic check | steered `*.ours.routed.def` + `*.ours.reference.json` |
| picorv32 default-path (optional) | `test_maze_census_picorv32` + `test_unrouted_probe_picorv32`, `--ignored`, one process | ~19 min route + ~2 min probe (CS leg measured) | steered census/probe extract; golden regen only if it also fits |

Ordering constraint (`measurement.md` §2): the opt-out
byte-identity leg **must** run before `generate_drt_ours.sh gcd`
overwrites the golden — afterwards there is no pre-flip DEF left to
compare against (the committed golden *is* the pre-flip OFF route).

## Falsifiable claims

- `--no-wave-steer` gcd output DEF is **byte-identical** to the
  committed pre-flip `gcd.drt.ours.routed.def` — a `cmp` diff is a
  stop-and-investigate, not a re-pin.
- Steered-default gcd `route_digest` == `0x9e55ce1b47630d34` and
  census == 199 routed / 70 unrouted — the recorded steered values;
  a mismatch means the flip changed more than default selection.
- `wave_steer=false` and `OccMode::Disabled` pins
  (`0xb5e6912dae8f0634`-class OFF, `0xb774792adf87d13e`) hold every
  run — the inertness tests prove it.
- Determinism/rayon contracts hold on the steered default
  (`test_rayon_route_determinism`, `test_maze_determinism`,
  `test_displacer_rayon_determinism`).

## Honesty contract

- Every re-pinned literal cites the committed leg log it was
  measured in (`tests/designs/<d>/*.log`); nothing is hand-written.
- `route_ms`/wall figures carry the contended-host caveat;
  deterministic counts (digests, census, crosstab) are exact.
- The jpeg evidence stays scoped: `--max-iters 2` measures
  early-iteration steer engagement at 43 k-net scale, not the full
  8-iteration route — named in `docs/results.md` and `status.md`.
- picorv32's committed `*.drt.ours.*` golden is the pre-flip OFF
  route unless the optional leg regenerates it; `docs/results.md`
  says which state shipped.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `MazeConfig::default()`
  flip + field doc
- `crates/grus-eda/src/main.rs` — `--no-wave-steer` flag pair,
  `MazeConfig` literal resolution, help text, `cli_drt_parses`
- `crates/grus-eda-core/tests/drt.rs` — leg dedup, digest constants,
  probe arg mirroring, re-pinned literals, explicit-OFF fixture pins
- `crates/grus-eda-core/src/drt/maze.rs` unit tests — verify-by-run;
  pin `wave_steer:false` only where a fixture diverges
- `Cargo.toml`, `Cargo.lock` — `0.18.0` bump (flip commit)
- `tests/designs/gcd/`, `tests/designs/picorv32/` — committed leg
  extracts + regenerated goldens (`runs/` stays gitignored)
- `docs/status.md`, `docs/e6-drt.md`, `docs/e6-negotiation.md`,
  `docs/results.md`
- `kurena/tasks/drt-wave-steer-default/design/` — these docs
