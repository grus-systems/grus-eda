# measurement — captures, joins, and cmp-clean protocol

Every number lands in `docs/results.md` and
`design/run-record.md`. Nothing is hand-derived: counts come
from the emitted JSON/logs/DEFs, joins from the census
scripts' self-checks.

## 1. Artifact bootstrap (probes.md fixes provenance)

Before any leg: ours DEF + emit log copied from the sibling
worktree after sha verification; oroute DEF verified on disk;
placed/guide/reference JSONs/TLEF/LEF verified present.
Fallback = `generate_drt_ours.sh picorv32` detached (~12 min)
then sha check — mismatch is a route-drift stop.

## 2. Script legs (`route_quality_census.py`, `floor_spotcheck.py`)

Per script, per input set:

- `route_quality_census.py --ours-def … --oroute-def …
  --placed-def … --guide … --tlef … --lef … --ours-log …
  --ours-ref-json … --oroute-ref-json … --drc-ref-json …
  --design picorv32 --out census.run<N>.json --md census.run<N>.md`
  — legs C1–C7 + detour table. Run ×2 (`run1`/`run2`).
- Trajectory DEFs: each `iter<N>.run<R>.def` gets a census pass
  (`--single-def` mode — per-DEF C1/C4 tables without the
  ours/oroute join) → `census.iter<N>.run<R>.json`.
- `floor_spotcheck.py --sample s4|default --pw <leg>.log
  [--nw-log picorv32.drt.neg-wave-postb1.s4.log] --placed-def …
  --guide … --tlef … --lef … --ours-def … --oroute-def …
  --out spot.run<N>.json --md spot.run<N>.md`
  — run ×2 per frame (`--nw-log` required for `s4`, ignored for
  `default`).
- gcd control: `route_quality_census.py` on the committed gcd
  pair once (no ×2 needed — determinism is proven on picorv32;
  gcd is a parser-exercise control).

### cmp-clean protocol

- Both scripts emit deterministic JSON (`sort_keys`) + markdown
  with no wall-clock fields → `cmp` run1 vs run2 must be
  byte-identical for `.json` and `.md`.
- Trajectory DEF pairs: `cmp iter<N>.run1.def iter<N>.run2.def`
  must be identical (the tool permits determinism — acceptance
  requires the check); logs `cmp` after stripping
  `elapsed=`/`route_ms` progress lines if any (record the
  filter).
- Test-leg logs (`PQ|`/`PQW|`/`PW|`/`CQ|`/`IS|` dumps): single
  run per posture — the `OnceLock` route is one execution;
  dump output is a pure function of `leg.route`/`leg.attach`/
  the probe report → deterministic by construction.
  Cross-validation instead:
  (a) `route_digest` — s4 leg must equal the pinned
  `PICORV32_S4_ROUTE_DIGEST`; default leg has no pinned const —
  first run records it, then a `PICORV32_ROUTE_DIGEST` const is
  pinned (pin-after-measure) and the recorded
  `0x8d2f2d7cd8944174` is a soft cross-check only (legs.md
  §route_digest anchors), (b) the s4 dump's per-pin wall
  reads must reproduce the committed `NW|` `pinwall`/
  `pocketwall`/`class` columns on sampled pins, (c) `IS|`
  aggregates must reproduce `iter_progress`/`iter_prov` from
  the committed cli_lines (attempted/prov columns).
- Where a surface genuinely cannot be deterministic, record
  why and compare the deterministic subset — "where the tool
  permits" per acceptance.

## 3. Test legs (legs.md §L3b/L4)

Commands (release leg per the `test_unrouted_probe_*` doc
comments; `--exact` is **required** —
`test_quality_scoping_census_picorv32` is a substring-prefix of
`_s4`, so a bare filter would run both legs concurrently → two
OnceLock routes → OOM, the jpeg footgun):

```sh
cargo test --release -p grus-eda-core --test drt \
  test_quality_scoping_census_picorv32 -- \
  --ignored --exact --nocapture \
  > runs/drt-quality-scoping/census.default.log

cargo test --release -p grus-eda-core --test drt \
  test_quality_scoping_census_picorv32_s4 -- \
  --ignored --exact --nocapture \
  > runs/drt-quality-scoping/census.s4.log
```

Recorded per leg: wall time (route_ms + probe + total), peak
RSS (`/usr/bin/time -l`), `route_digest`, DEF sha if emitted.

## 4. Trajectory legs (legs.md §L3c)

Per `N ∈ {1,2,4}` × `R ∈ {1,2}`: the `grus-eda drt` argv in
legs.md, `--no-self-drc`, outputs under
`tests/designs/picorv32/runs/drt-quality-scoping/`. Record per
leg: `guided=`/`routed=`/`unrouted=`/`iterations=`/`route_ms=`
from the log, `wirelength_um ours=` + `via.* ours=` lines,
DEF sha256, wall time. `cmp` DEF pairs per §cmp-clean.

## 5. Joins (the correctness anchors)

- **Common routed set**: nets with `has_geom` in both DEFs —
  census asserts expected 4,930 and lists any divergence
  (ours-routed net missing from oroute DEF, oroute-only nets
  counted separately).
- **Violating sets**: ours 119 == `openroad.antenna_per_net`;
  oroute 19 == `drc.reference.antenna_per_net` — hard anchors.
- **Unrouted set**: ours DEF nets without geometry ∩ guided ==
  committed `ours_router.unrouted` (1,814) — hard anchor.
- **Wirelength/via totals**: ours DEF-parse vs committed
  `def_metrics` (`total_wirelength_um=159383.66`,
  `vias_per_cut_layer`→{mcon,via,via2,via3,via4}=29,674);
  oroute vs `variants.baseline` committed aggregates
  (320,162.155 µm / 60,028 vias) — hard anchors (±0.01 µm /
  exact counts). The emit log's `wirelength_um ours=159381.276`
  is router-internal accounting — context only (legs.md C2).
- **Commit census**: `CQ|` per-net `attempt_iters` must be
  consistent with `iter_stats` attempted counts (script
  cross-check: nets attempted on iter k ⊆ attempted_k); unrouted
  nets' `last_attempt_iter` ≤ `iterations`.
- **Spot-check frame**: s4 sampled pins' `PW|` wall reads must
  equal the committed `NW|` columns for those pins — hard
  anchor per sample.
- **Trajectory**: always-routed set = nets with `has_geom` in
  all of {iter1, iter2, iter4, committed-8} DEFs; per-posture
  unrouted counts reported (they grow as N shrinks — expected,
  not an error).

## 6. Runtimes (record all)

- Script legs: wall per invocation (expected seconds–minutes).
- Test legs: `route_ms` + probe wall time + total wall + peak
  RSS (`/usr/bin/time -l`) per posture.
- Trajectory: wall per leg (expected ~2–8 min each at
  `--max-iters` 1/2/4, ×2 runs).
- Total detached compute budget: ~1.5–2 h (dominated by the s4
  leg ~52 min total — the committed postb1 log records
  `finished in 3136.17s` — + default leg ~16–20 min +
  trajectory ~45 min + script legs).

## 7. Docs updates

- `docs/results.md` — dated entry: date, design, ours vs
  OpenROAD numbers per axis (C1–C7 tables, detour distribution,
  rip-up census, spot-check tally), runtimes, verdict, Phase-B
  outcome.
- `docs/e6-drt.md` — scoping outcome section (which doc section
  is named at implementation; the stage doc's residual
  discussion is the landing surface).
- `docs/status.md` — E6 row + numbered item 1 + Last-updated
  prepend.
- `design/run-record.md` — commands, wall times, sha256s,
  verify arms, sampled-pin list, verdict, Phase-B decision,
  deviations.

## 8. Not measured here

- No `generate_ref.sh`/`generate_drt_ref.sh`/`check_drt_ours.sh`
  golden regeneration in Phase A (Phase B only, if a fix ships).
- No OpenROAD container legs — every input is committed or
  host-side (unlike `drt-antenna-attrib`, docker is not needed).
- No `crates/` routing change; no version bump in Phase A.
- No hand-written counts: every table cell traces to a
  JSON/log/DEF/test output.

## Files

- `docs/results.md` — dated scoping entry
- `docs/e6-drt.md` — outcome section
- `docs/status.md` — E6 row + item 1 + Last-updated
- `kurena/tasks/drt-router-quality-scoping/design/run-record.md` —
  run record (created during implementation)
- `tests/designs/*/runs/drt-quality-scoping/` — gitignored raw
  artifacts
- `tests/designs/route_quality_census.py`,
  `tests/designs/floor_spotcheck.py` — table generators
- `crates/grus-eda-core/tests/drt.rs` — dump tests (test-side)
