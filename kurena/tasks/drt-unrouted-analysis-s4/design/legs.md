# legs — s4 probe test design

All anchors are `tests/drt.rs` symbols on this HEAD; line numbers
drift, names do not.

## 1. Leg infrastructure

Two new `OnceLock` cells beside `GCD_LEG`/`PICORV32_LEG`
(`tests/drt.rs` ~1464-1466):

```rust
static GCD_S4_LEG: std::sync::OnceLock<RoutedLeg> = std::sync::OnceLock::new();
static PICORV32_S4_LEG: std::sync::OnceLock<RoutedLeg> = std::sync::OnceLock::new();
```

One helper beside `steer_leg_for` (~1551):

```rust
/// The s4+displacer shared legs (`drt-unrouted-analysis-s4`):
/// `--res-hist-step 4 --ripup-mode displacer`, the quality-frontier
/// posture from `docs/results.md` 2026-12-04. `res_hist_step` is a
/// literal — the leg name says s4 and must not silently track
/// `RES_HIST_STEP` if the K2 pick is ever re-measured.
fn s4_leg_for(name: &str) -> &'static RoutedLeg {
    let cell = match name {
        "gcd" => &GCD_S4_LEG,
        "picorv32" => &PICORV32_S4_LEG,
        _ => panic!("no s4 leg for {name}"),
    };
    shared_leg_cfg(
        name,
        MazeConfig {
            res_hist_step: 4,
            ripup: RipupMode::Displacer,
            ..MazeConfig::default()
        },
        cell,
    )
}
```

`MazeConfig::default()` here IS the shipped default the existing
legs carry (`occ = Enabled`, `wave_steer = true`,
`attach_block_price = ATTACH_BLOCK_PRICE`,
`steer_surcharge = RelativeMin`, `max_iters = MAX_ITERS`,
`threads = 0`) — identical to `leg.cfg` on the default legs, so
the spec's `..leg.cfg` spelling is preserved semantically. The
probe call then reads `leg.cfg.wave_steer` /
`attach_block_price` / `steer_surcharge` exactly like the existing
probe tests — those three are the only route-config values the
probe consumes (`probe.rs` ~438-471).

`shared_leg_cfg` routes via `route_nests_with_progress(..,
LOADED_OPTS, .., &cfg, None)` — `LOADED_OPTS` (`spare_above: 1`,
pin-halo escape) matches the CLI leg's `GraphOpts` and the probe's
`opts` argument. The returned `AttachCensus` lands in
`leg.attach` for `attach_crosstab_lines`.

## 2. Test bodies

Placed after `test_unrouted_probe_picorv32_steer` (~line 3209),
before `test_maze_occupancy`. Both `#[ignore]`d; doc comments name
the run command and the measured anchors, matching house style.

```rust
#[test]
#[ignore]
fn test_unrouted_probe_gcd_s4() { /* §3 */ }

#[test]
#[ignore]
fn test_unrouted_probe_picorv32_s4() { /* §3 */ }
```

Shared body shape (per test, `name` = `"gcd-s4"` /
`"picorv32-s4"`):

```rust
let leg = s4_leg_for("gcd");           // or "picorv32"
println!("{name}-s4: route_ms={}", leg.route_ms);   // census timing for results.md
let rep = probe_unrouted(
    &leg.db, &leg.tech, &leg.tracks, &leg.join,
    LOADED_OPTS, &leg.vias, &leg.route, 0,
    leg.cfg.wave_steer, leg.cfg.attach_block_price,
    leg.cfg.steer_surcharge,
);
probe_report_lines("gcd-s4", &rep, &leg.db);
assert_probe_coverage(&rep, &leg.db, &leg.route);
let xt = attach_crosstab_lines("gcd-s4", &rep, &leg.attach);
// output-invariant + literal pins — §4
```

## 3. Assert groups (what gets pinned, and when)

**Known pre-measurement** (assert in the first committed version):

- `leg.route.unrouted.len()` — 53 (gcd) / 1,452 (picorv32);
  the spec's output-invariant counts, already measured by the
  CLI legs in `docs/results.md`.
- `rep.unguided.len()` — 0 (gcd) / 67 (picorv32, join-derived,
  posture-free) plus the golden `ours_router.unguided`
  name-equality join copied from `test_unrouted_probe_picorv32`
  (~3168-3177).
- Everything `assert_probe_coverage` and `attach_crosstab_lines`
  already assert (positional mirror, class sum, residual buckets,
  `census_missing`, cells sum, `hard` flags) — structural, no
  literals needed.

**Measured post-run** (literal pins transcribed from the green
measure run — the pin-after-measure pattern):

- `route_digest(&leg.route)` → new consts
  `GCD_S4_ROUTE_DIGEST` / `PICORV32_S4_ROUTE_DIGEST` beside
  `GCD_ROUTE_DIGEST` (~2437).
- Total failed pins (`rep.nets.iter().map(|n| n.pins.len()).sum()`),
  bridged-union net count, `net_counts()["geom_met3_bridge"]`.
- All 13 `class_counts()` entries — every class literal-pinned
  including zeros (the `test_unrouted_probe_picorv32` shape,
  ~3152-3165).
- Crosstab: `xt.cells.len()` + every `(cause, outcome)` cell;
  `refusal_skips` and `refusal_pin_skips` sums per token that is
  nonzero (zero-token asserts optional — house style pins the
  informative ones plus `tried`/`immovable == 0` where they held
  on the default leg; measure first).
- DEF content digest — §5.

## 4. DEF emit + xxh3 pin (output-invariant)

After the probe asserts, in each s4 test:

```rust
let (db, _emit) = emit_leg(leg);
let out = tmp_def("gcd-s4");           // / "picorv32-s4"
write_routed_def(&db, &leg.tech, &placed_def("gcd"), &out, 0)
    .expect("write s4 DEF");
let bytes = std::fs::read(&out).expect("read s4 DEF");
println!("gcd-s4: def={} bytes={} xxh3={:#x}",
         out.display(), bytes.len(), xxh3_64(&bytes));
assert_eq!(xxh3_64(&bytes), GCD_S4_DEF_XXH3);
```

- `emit_leg` clones `leg.db` and `apply_routes` the s4
  `RouteDb` — identical call shape to `emit_gate` (~4117-4150).
- `placed_def(name)` = `{name}.placed.def` — the same template
  the CLI s4 legs used (`--def` input), so emitted bytes should
  equal the CLI `--out-def` bytes.
- `xxh3_64` needs `use xxhash_rust::xxh3::xxh3_64;` —
  `xxhash-rust` is already a `[dependencies]` entry of
  `grus-eda-core`, so the test target sees it with no manifest
  change (no `Cargo.toml` edit, no version bump — test+docs only).
- New consts `GCD_S4_DEF_XXH3` / `PICORV32_S4_DEF_XXH3` beside the
  digest consts, values measured on run 1.
- The spec-named **sha256** is a one-time external check: after
  the measure run prints the temp path, `shasum -a 256 <path>`
  must equal `3804c7bf…` (picorv32) / `facb82e3…` (gcd); the
  result is recorded in `docs/results.md` and appended as a line
  to the committed `.log`. The xxh3 pin then guards byte-identity
  permanently inside the suite.

Emit cost: `apply_routes` + a ~6 MB write on picorv32 — seconds;
well inside the ignored-leg budget.

## 5. Measurement & `.log` protocol

Order (see `steps.md` for the full sequence):

1. `cargo test --release -p grus-eda-core --test drt --no-run`
   — build once; both legs share the binary.
2. **gcd first** (foreground, ~10 s):
   `cargo test --release -p grus-eda-core --test drt
   test_unrouted_probe_gcd_s4 -- --ignored --nocapture`
   → harvest every §3/§4 quantity; this also smoke-tests the
   `hard == true` crosstab assert under displacer before the
   expensive leg.
3. **picorv32 detached** (~21 min): same command with
   `test_unrouted_probe_picorv32_s4`, stdout+stderr teed to a
   scratch path (`/tmp/probe_picorv32_s4_measure.log`) — the
   committed `.log` is reserved for the green run (`runs/` is
   NOT used — the log is a committed extract, not a run
   artifact). Launch immediately after the build so it overlaps
   gcd pinning and doc drafting. Poll the log file; the probe
   table appears only after the ~17 min route + ~3 min probe
   complete.
4. Transcribe literals into both tests; `shasum -a 256` the
   printed DEF paths; append the sha lines to the `.log`s.
5. **Green-proof re-runs**: gcd again (seconds) teeing to
   `tests/designs/gcd/gcd.drt.unrouted-analysis.s4.log`,
   picorv32 again (~21 min, detached) teeing to
   `tests/designs/picorv32/picorv32.drt.unrouted-analysis.s4.log`
   — the committed extracts are the green runs' output.

If run-2 values differ from run-1: stop, do not re-baseline —
route/probe determinism is pinned elsewhere, so a divergence is
a finding to root-cause (named residual in `docs/results.md`).

## 6. Invariants recap (acceptance mapping)

- Route path untouched: probe is post-pass; `route_digest` +
  unrouted-count + DEF-xxh3 pins prove the s4 route is the same
  one the CLI legs measured.
- `cargo test --workspace --profile verify` + clippy: both new
  tests are `#[ignore]`d → not in the verify suite; everything
  else must stay green (no src changes expected).
- No new dependencies, no `Cargo.toml`/version change.
