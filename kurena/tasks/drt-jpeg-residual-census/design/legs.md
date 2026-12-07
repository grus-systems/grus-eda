# legs — `tests/drt.rs` plumbing and test spec

All changes are **test-side** in
`crates/grus-eda-core/tests/drt.rs` (~+250 lines). No `src/`
change is planned; §gaps records what would force one.

## Leg cells and accessors

Two new `OnceLock<RoutedLeg>` statics beside the existing six
(`drt.rs` ~1469):

```rust
static JPEG_DEFAULT_I2_LEG: std::sync::OnceLock<RoutedLeg> = ...;
static JPEG_S4_I2_LEG:     std::sync::OnceLock<RoutedLeg> = ...;
```

Two dedicated accessors calling `shared_leg_cfg` — **do not**
extend `leg_for`/`s4_leg_for` match arms: their cfg literals
cannot express the jpeg `--max-iters 2` cap, and a `"jpeg"` arm
there would silently route uncapped.

```rust
fn jpeg_default_i2_leg() -> &'static RoutedLeg {
    shared_leg_cfg(
        "jpeg",
        MazeConfig { max_iters: 2, ..MazeConfig::default() },
        &JPEG_DEFAULT_I2_LEG,
    )
}
fn jpeg_s4_i2_leg() -> &'static RoutedLeg {
    shared_leg_cfg(
        "jpeg",
        MazeConfig {
            max_iters: 2,
            res_hist_step: 4,
            ripup: RipupMode::Displacer,
            ..MazeConfig::default()
        },
        &JPEG_S4_I2_LEG,
    )
}
```

`max_iters: 2` is a literal bound to the CLI `--max-iters 2`
cap — the leg names carry `i2` for the same reason `s4_leg_for`
carries a literal `4`. Everything else stays
`MazeConfig::default()` (occ `Enabled`, wave_steer on,
`attach_block_price`/`steer_surcharge` shipped values,
`BothParties` / `res_hist_step 0` on the default leg) —
byte-identical to the two CLI argvs in measurement.md.

`load("jpeg")` resolves `tests/designs/jpeg/jpeg.placed.def`
(gitignored, present — sha256 `290ff163…` verified identical to
the main checkout's copy the CLI legs used) + tracked
`jpeg.guide` + the shared sky130 techlef/lef. No golden join:
jpeg has **no** `jpeg.drt.ours.reference.json` /
`jpeg.drt.reference.json`, so `rep.unguided` is printed
(count + names) and literal-pinned post-measure — the
`unguided` golden-join block used by gcd/picorv32 legs is
omitted with a comment saying why.

## Tests

```rust
#[test] #[ignore]
fn test_unrouted_probe_jpeg()      // default-i2 leg, OPTIONAL run
#[test] #[ignore]
fn test_unrouted_probe_jpeg_s4()   // s4-i2 leg, REQUIRED run
```

Both carry doc comments in sibling style: posture argv, the
`--max-iters 2` cap, the ~4 h/~37 min+probe release-leg budget,
the exact run command, and the **substring-filter warning**
(bare `test_unrouted_probe_jpeg` matches both tests — see
measurement.md §commands).

### Shared probe driver (new helper)

```rust
const JPEG_PROBE_THREADS: usize = 4;
const JPEG_PROBE_CHUNKS:   usize = 8;
```

`probe_unrouted` takes `threads` — siblings pass `0` (rayon
default = 10). jpeg passes `JPEG_PROBE_THREADS` on **both** the
canary and bulk chunks: per-worker transient is one net's
graph+topo+adj+wave (~0.5–1.5 GB at clk scale), and 10
concurrent giants on a 16 GB host is the named OOM risk.
Probe output is thread-count invariant (ordered
`par_iter().collect()`, per-net independence), so the census
is unaffected — record the deviation + rationale in the test
comment and results.md.

**Chunked probe** (`fn jpeg_probe_chunks` + merge, ~60 lines):

1. Partition `leg.route.unrouted` into `JPEG_PROBE_CHUNKS`
   chunks. Chunk 0 is a **canary**: the 8 nets with the most
   `u.failed` pins (ties → lowest original index) ∪ the first
   64 unrouted nets, deduplicated, emitted in original order —
   it front-loads the giant-net probe cost + RSS measurement
   into the first ~15–30 min, before the bulk chunks commit
   the remaining ~4–12K nets. Chunks 1..N split the remainder
   into contiguous blocks.
2. Per chunk: build `RouteDb { unrouted: chunk.clone(),
   stub_outside_cover: r.stub_outside_cover.clone(),
   blocker_ext: r.blocker_ext.clone(), ..Default::default() }`
   (`RouteDb` is `Clone + Default`; `probe_unrouted` reads only
   `unrouted` + `stub_outside_cover`, and `attach_residual_
   census`'s ext-owner join needs `blocker_ext` carried
   through), call `probe_unrouted(..., JPEG_PROBE_THREADS, ...)`,
   print one summary line per chunk:
   `jpeg-s4-i2: chunk i/N nets=… pins=… probe_ms=… <class>=v …`
   (all 13 `RootCause` classes, zeros kept — the partial
   evidence that survives a later process death).
3. Merge chunk `ProbeReport`s: concat `nets`, sort by each
   net's position in `leg.route.unrouted` (chunk 0's stratified
   membership breaks positional order — the sort restores it),
   `unguided` from any chunk (identical), `elapsed` = sum.
   `assert_probe_coverage(&merged, db, &leg.route)` then
   **proves** the merge: positional `pn.net == u.net` /
   `pp.pin == pin` / `real_kind` zip plus the class-sum
   invariant — a chunk-boundary bug cannot pass silently.
4. Run the standard census battery on the merged report —
   output is identical to a monolithic `probe_unrouted` call.

Rationale: monolithic `probe_unrouted` prints **nothing** until
`par_iter().collect()` returns — on a ~4 h leg a late OOM
loses all probe evidence. Chunking bounds time-to-first-
evidence, shapes peak memory (giants in chunk 0 don't coexist
with bulk-chunk giants), and turns the spec's infeasibility
clause into a concrete partial-census artifact.

### Census call sequence (s4 leg)

Order matters for death-resilience — cheap, pre-registered
evidence lands **before** the expensive phases:

1. `let leg = jpeg_s4_i2_leg();` print `route_ms`,
   `route_digest`.
2. Print the CLI-parity census block (no name prefix, matching
   CLI line shape so the extract ERE is shared): `guided=`,
   `routed=`, `unrouted=`, `projected=`, `collisions=`,
   `area_patches=`, `area_residuals=`, `iterations=`,
   `route_ms=`, `notch_fills=`, `notch_residuals=`,
   `hole_residuals=`, `iter_progress=`, `iter_prov=`,
   `unrouted_kinds`, `unrouted_blockers`, per-net
   `  unrouted <name>` lines (4,123 — extract drops them),
   `  stub_outside_cover`/`  area_residual`/`  notch_residual`/
   `  hole_residual` detail lines, `attach-census pins=…
   attached=… refused=… not_attempted=…` (fold
   `leg.attach.pins.values()` outcomes exactly as
   `maze.rs` ~9633 does), `wirelength_um ours=… delegated=-
   baseline=-` + `via.*` lines via `emit_leg`'s `EmitReport`.
   `hull_masked` is dropped (lives on `RouteGraphs`, not
   retained) — same documented gap as the aes leg.
3. **Pre-registered route asserts** (measurement.md anchor
   table — all literals transcribed from the committed CLI
   extract, so a divergence is a determinism finding, not a
   re-measurement): `unrouted.len()==4123`, FailKind fold
   `NoPath=21347`/`Unattachable=955`, `iterations==14`,
   `iter_progress`/`iter_prov` joined-string equality,
   `unrouted_blockers` histogram, attach-census four counts,
   `blocker_ext` `Some` + `windows.len()==3` +
   `fired_iter==[2,6,10]`.
4. Emit DEF **before** the probe (scoped block so the cloned
   `DesignDb` drops before probe memory peaks):
   `emit_leg` → `write_routed_def(&db, &leg.tech,
   &placed_def("jpeg"), &out, 0)` → print
   `jpeg-s4-i2: def=… bytes=… xxh3=… sha256=…` →
   `assert_eq!(sha256, JPEG_S4_I2_DEF_SHA256)` where the const
   is `"9661816a836cdcd979527b430ab52f12821f7364de17147afd744e88455592d1"`
   (48,393,971 B — the committed HEAD CLI DEF; the sha is a
   *pre-registered expectation*, verified in-test, with `cmp`
   against `runs/drt-s4-posture-eval-head/jpeg.s4-i2.def` as
   the external check). DEF path:
   `$GRUS_DRT_JPEG_OUT/jpeg.s4-i2.def` else
   `tests/designs/jpeg/runs/drt-jpeg-residual-census/
   jpeg.s4-i2.def` fallback (same env-var pattern as
   `GRUS_DRT_REGRESSION_OUT`).
5. Chunked probe → merged `ProbeReport` →
   `probe_report_lines("jpeg-s4-i2", …)` +
   `assert_probe_coverage` + `attach_crosstab_lines` +
   `attach_residual_census` + the `ar.pins ==
   xt.cells[("neg_attach_stub","empty")]` assert (sibling
   invariant).
6. s4-only wave censuses (displacer posture ⇒
   `blocker_ext.is_some()`, asserted in step 3):
   `wave_blocker_census` (WB|), `wave_residual_census(…,
   expect_ext: true)` (WX|/WE|), `wave_death_census` (WD|/WI|),
   `wave_neg_census` (NW|) — same call shape as
   `test_unrouted_probe_picorv32_s4`.
7. `[commit 2]` literal-pin every measured aggregate — the
   sibling field set: `rep.nets.len()`, pin sums, `xt.cells` /
   `refusal_skips` / `refusal_pin_skips` / `offer_blk`, all
   `wb.*`/`wr.*`/`wd.*`/`nw.*` fields incl. the spec-named
   `nw.class_ripupable` / `class_window_exhausted` /
   `class_pocket_geometric` / `class_unattributed` split and
   `wr.buckets` (`pocket_clean` = `buckets[5]`), `class_counts`
   per class, bridged-union count, `route_digest` const,
   `rep.unguided.len()`. Per-pin/per-net detail lines stay
   print-only (the extract drops them; they live in the raw
   runs/ log).

### Default leg (`test_unrouted_probe_jpeg`)

Same skeleton minus wave censuses and blocker-ext asserts;
adds `assert!(leg.route.blocker_ext.is_none())` (BothParties
never fires windows — sibling invariant). DEF emit asserts
`JPEG_DEFAULT_I2_DEF_SHA256 =
"43f146a1e7038d85aa18dd35145f6869b7aa8fb27126b7e5905de36f3cd13e64"`
(31,953,147 B — the committed anchor, byte-stable since
v0.18.13 per measurement.md). Probe chunks: same helper,
same `JPEG_PROBE_THREADS`; expect ~3× the s4 net count
(12,647) at similar total pins (22,719) — affordability is a
run-time decision (decision.md §default leg), the leg itself
is unconditional code.

## §gaps — what would force a `src/` change (expect none)

Audited against jpeg's scale; all clear:

- `probe_unrouted` reads only `route_db.unrouted` +
  `stub_outside_cover` — subset `RouteDb` construction needs
  no API change (`RouteDb: Clone + Default`, fields pub).
- Per-pin census structures are `BTreeMap`/`Vec` sized by
  distinct keys / 22K pins — no blowup vs picorv32's 2.5K.
- `probe_report_lines` per-net `pins=[…]` debug lists: clk's
  ~4.4K-pin line ≈ ~200 KB single `println!` — fine; extract
  drops these lines anyway.
- `attach_crosstab`/`attach_residual_census`/`wave_*` fold
  over `rep` + `AttachCensus` (166K records — already built
  during the route) + `blocker_ext` — join cost is
  seconds-scale, not probe-scale.
- Wave-census internal asserts are invariant checks; a
  jpeg-scale violation is a *finding to name*, not something
  to patch around.
- The only real scale risk is **memory** (concurrent
  per-worker graphs) — handled test-side by
  `JPEG_PROBE_THREADS` + chunking, not by `src/` changes.
