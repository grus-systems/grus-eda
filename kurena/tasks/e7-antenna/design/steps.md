# e7-antenna — Steps

Ordered implementation. Each step ≈ one commit; version bump rides
with the first functional change (workspace `0.x` → patch).

## Step 0 — Design review gate

This doc set is the plan. Before code: sanity-check `algorithm.md`
against the pinned source once more (it was written from
`/tmp/AC_pinned.cc` @ `3193955f` + `Poly_pinned.cc`; if the file is
gone, re-fetch at that commit — do not substitute master).

## Step 1 — LEF antenna retention (commit 1)

- `tech_db.rs`: `AntennaPwl`, `AntennaRule`, `AntennaValue`,
  `AntennaLayer`, `PinAntenna`; `RoutingLayer.thickness_dbu` +
  `antenna`; `CutLayer.antenna`; `MacroPin.antenna`.
- `readers/lef.rs`: `THICKNESS` in `parse_layer`; the classic
  `ANTENNA*` statement set in layer scope; pin-level antenna
  statements in `parse_pin`; unmodeled-keyword counter surfaced
  through the existing skip-report path.
- Tests: `tests.md` §parser (1–5).
- **Done when**: sky130 tlef+lef parse retains all 17 layer
  statements + ~1764 pin values; counters zero on sky130; serde
  round-trip clean.

## Step 2 — Stack derivation + geometry assembly (commit 2)

- `drc/antenna.rs` (new module, `pub mod antenna` in `drc.rs`):
  full-stack derivation + validation (`model.md` §stack);
  per-net rect collection — `net_geoms[n].wire_rects` +
  `expand_via` output + pin-rect subtraction (`rect_minus`) →
  per-layer component nodes; closed-touch probes via
  `iter_overlapping`/`for_each_pair_within(1)`.
- iterm enumeration: cells (Placed|Fixed|Cover) × `cell_pins` →
  `pin_macro_pins` → `MacroPin` (rects, dir, antenna) →
  `pin_nets`; transform via the same orient+translate as
  `geom.rs::assemble`.
- Tests: `tests.md` §algorithm 6–8 partial (geometry half).
- **Done when**: synthetic fixtures produce expected node sets;
  pin subtraction verified.

## Step 3 — DSU walk + gate_info + ratios (commit 3)

- Literal walk simulation (`algorithm.md` §2): `pin_polys` desc by
  routing level, pop/union order, node `low_adj` unions, per-layer
  gate attachment.
- `calculateAreas` incl. the `operator+=` first-node quirk;
  `calculatePAR`/`ViaPar`/`CAR`; `checkPAR/PSR/CAR/CSR` +
  `getPwlFactor`; counting + `AntennaReport` types (`model.md`).
- Tests: `tests.md` §algorithm 9–15.
- **Done when**: all unit fixtures pass incl. mutation-sensitive
  ones.

## Step 4 — CLI + JSON surface (commit 4, with version bump)

- `main.rs` `Commands::Drc`: after `run_all`, call
  `antenna::check(&design_db, &tech_db)` through a `match` — `Ok`
  flows to the antenna section as before; `Err` emits
  `eprintln!("warning: antenna check unavailable: {e:#}")`, keeps
  the reason for the report, and continues with `antenna = None`.
  Never `?` — a refusal must not abort the 50-rule report
  (`model.md` §CLI surface).
- `print_antenna`/`antenna_json` take the `Option`: text prints
  `antenna <design>: unavailable — <reason>` on `None`;
  `DrcJsonReport` gains `antenna: Option<…>` (`null` on refusal)
  plus `antenna_error: Option<String>`
  (`skip_serializing_if = "Option::is_none"`, absent on success).
  `DrcRuntime.antenna` still records measured elapsed ms. Exit
  code unchanged.
- `drt` self_drc path: **leave unchanged** (antenna stays a `drc`
  surface; note in docs).
- **Done when**: `grus-eda drc --tlef … --lef … --def
  picorv32.routed.def` prints counts; `--json` schema additive;
  a refusing LEF still yields the full 50-rule report with
  `"antenna": null` (tests.md §24).

## Step 5 — Reference joins + honest docs (commit 5)

- Integration tests `tests.md` §16–19 against committed DEFs +
  reference JSONs (loud-fail on missing DEFs).
- Run all four local surfaces; record every number in
  `docs/results.md` incl. failures + root causes.
- `docs/e7-drc.md` antenna section (semantics source, coverage,
  residuals, gate posture); `docs/status.md` E7 row;
  `docs/roadmap.md` item.
- Decide gate posture: exact picorv32 join → correctness-gate
  claim; any unexplained divergence → report-only, delta named.
- **Done when**: acceptance checklist fully addressed; clippy
  `-D warnings` + `cargo test --workspace --profile verify` green.

## Step 6 — Optional stretch (separate commit, only if time)

- Regenerate `picorv32.drt.ours.routed.def` via
  `generate_drt_ours.sh` (~46 min) and join vs the committed
  115/184 surface — the richest fidelity evidence. If skipped,
  `docs/results.md` says so explicitly.

## Revision 2 — review feedback (2026-12-01)

The landed v0.17.2 implementation was reviewed; two fixes in one
commit (patch bump → `0.17.3`):

1. **`docs/results.md` histogram correction** — the 2026-12-01
   entry's "met1 ×10, met2 ×5, met3 ×4" is wrong; the committed
   `antenna_per_net` joins to **met1 ×11, met2 ×4, met3 ×4** (19
   layer entries over 19 nets, one per net). Correct in place.
2. **Non-fatal antenna boundary** — `antenna::check(...)?` in
   `Commands::Drc` aborts the whole `drc` command on any refusal
   (unmodeled LEF `ANTENNA*` data, invalid derived stack), so the
   established 50-rule report/JSON cannot be produced on such
   inputs. Replace with the degrade-to-unavailable contract in
   Step 4 / `model.md` §CLI surface; add the tests.md §24 CLI
   test; touch `docs/e7-drc.md` (failure posture), `docs/results.md`
   (correction + the non-fatal run record), and `docs/status.md` /
   `docs/roadmap.md` only where the posture wording changes.

Everything else in this doc set stands — checker semantics, LEF
retention, reference joins, and gate posture are unchanged.

## Watch-items

- **Node order**: our component order replaces gtl polygon-set
  order; only observable via the first-node `gate_info` quirk —
  census (§23) before claiming exactness.
- **`getViaBoxes` vs `expand_via`**: LEF `VIA` rects and DEF
  generated vias both expand to cut+metal rects; multi-cut arrays
  merge in the polygon set identically. Verify on a generated-via
  fixture (geom.rs already pins the arithmetic).
- **Unplaced cells**: excluded (same filter as `assemble`); OpenDB
  would still see them — unreachable post-route, note only.
- **`ratio_margin`**: reference runs use the default (0); keep the
  parameter internal, don't expose a flag.
- **Determinism**: sort all report output (net/pin/layer); never
  iterate hash maps into output.
