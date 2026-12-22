# placement-tree-accuracy — measurement design

Answers pre-registered questions Q1–Q4 with numbers, then applies the
decision gate. All measurement artifacts land in gitignored
`tests/designs/<design>/runs/placement-tree-probe/`; only the shard
entry and (conditionally) production changes are committed.

## Ground-truth pairings

| case | estimate side | routed side | routed WL side | routed cap side |
|---|---|---|---|---|
| gcd | our estimator (any kind) | — | `gcd.routed.def` `+ ROUTED` paths | `gcd.rcx.spef` `*D_NET` caps |
| picorv32 | same | — | `picorv32.routed.def` | `picorv32.rcx.spef` |
| jpeg-ours | same | — | sibling `jpeg.drt.ours.def` | sibling `surfaces/jpeg/ours/routed/routed.parasitics.spef` |
| jpeg-ref | same | — | sibling `jpeg.drt.ref.def` | sibling `surfaces/jpeg/ref/routed/routed.parasitics.spef` |

Routed WL = Σ Manhattan length of `+ ROUTED` path segments in the
routed DEF, parsed by `emit_flow_probe._parse_path_taper` (TAPER-
aware, `RECT` shapes skipped with count, per-net DBU→µm via DEF
`UNITS`/`DIEAREA`, `drt.nets_entries`/`def_units` helpers). Import it
— do not copy. Routed cap = `emit_placement_rc_probe.spef_cap_map` /
`parse_spef` per-pin caps summed per `*D_NET` (bus-bit names
normalized the same way the prior probe did — reuse its
`canonical_net_name`/`unescape` helpers).

Name canonicalization: our side emits `unescape_spef_name`-resolved
net names (same as `write_spef`); routed DEF side uses
`unescape_guide_name(def_token)`; SPEF side uses the prior probe's
unescape. **Harness validation gate**: joined-net counts must equal
placement-rc-model's committed counts — gcd 269, picorv32 6744,
jpeg 46568 (per `cap_ratio` join population: estimate-side nets with
a tree ∩ routed `*D_NET`). Mismatch ⇒ stop and diagnose before any
table is trusted.

Population notes:

- Estimate side: every net with ≥2 distinct pin points gets segments
  (including driverless nets — they carry WL but no `*D_NET` cap, so
  they appear in the WL join but not the cap join; counts reported).
- Routed side: nets with `+ ROUTED` geometry / `*D_NET` entry.
- Nets where routed WL = 0 or estimate WL = 0: excluded from ratio
  tables, counted.

## Harness

### Rust emitters (`sta/analysis/tests.rs`, `#[ignore]`d, release profile)

1. `placement_tree_probe_dump` — per design (env/arg-selected or all
   three), writes
   `runs/placement-tree-probe/estimate.<design>.jsonl`, one line per
   net:
   ```json
   {"name": "...", "pins": 4, "driverless": false,
    "ctors": {"pd":      {"wl_dbu": 12345, "w_pf": 4.5e-3, "c_pf": 1.2e-4, "est_ms": 0.012},
              "rsmt-greedy": {...}, "rsmt-precise": {...}}}
   ```
   - `wl_dbu`: Σ Manhattan length of that ctor's segments (direct
     segment walk — independent of the cap path; covers driverless
     nets too, which get segments but no `NetRcTree`).
   - `w_pf`, `c_pf`: the per-net α-free and κ-free cap components —
     `w_pf = c_pf_per_um·Σ len_um` (isolated wire),
     `c_pf = Σ (len_um/2)·(ρ̂_u + ρ̂_v)` (density coupling), so that
     `cap_net(α,κ) = α·w_pf + κ·c_pf` exactly.
   - `est_ms`: wall time of the estimator call for that ctor.

   **W/C extraction detail**: `build_net_tree` accumulates
   `total_cap += α·(c·len) + κ·((len/2)(ρu+ρv))` per edge
   (parasitics.rs:601-620) — the α-free and κ-free parts are
   separable in the same loop. Two options:
   (a) **preferred**: add two `pub f32` fields to `NetRcTree`
   (e.g. `wire_cap_coeff_pf`, `coupling_cap_coeff_pf`) accumulated
   beside `total_cap` in `build_net_tree`; `total_wire_cap_pf =
   α·wire + κ·coupling` stays the shipped semantic. Additive;
   other `NetRcTree` constructors (SPEF, guide) init them to the
   analogous decomposition or 0 with a doc note. Dump becomes one
   estimator run per ctor.
   (b) fallback, zero struct change: two estimator runs per ctor —
   `{α=1, κ=0}` ⇒ per-net `total_wire_cap_pf` = W;
   `{α=0, κ=1}` ⇒ = C (density still builds; wire term zeroed).
   Doubles dump runtime, ~1 ulp association differences vs (a) —
   irrelevant since `emit` re-prices through real SPEFs.
   Decide at implementation; (a) is recommended.

   Density coupling note: `C_net` depends on `PlacementDensity`,
   which is built from the *same ctor's* segments — correct per the
   shipped model definition (see model.md rejected alternative).

2. `placement_tree_probe_emit` — reads
   `runs/placement-tree-probe/calibration.json`
   (`{"pd": {"alpha":…, "kappa":…}, "rsmt-greedy": {…},
   "rsmt-precise": {…}}`, written by the probe's `calibrate`
   subcommand; each design's runs dir gets a copy — see "calibration
   handoff" below), runs `estimate_placement_parasitics_kind` per
   ctor at its fitted constants, writes
   `runs/placement-tree-probe/<design>.<ctor>.placement.spef` via
   `write_spef`. Also emits `pd` at shipped `CALIBRATED` so the
   `sta` phase can A/B SPEF-vs-SPEF (validates the emit path
   reproduces `--parasitics placement` semantics).

   `#[ignore]` both; doc comments give the exact
   `cargo test --release -p grus-eda-core --lib <name> -- --ignored`
   invocation. They write only under `runs/` (gitignored), create
   dirs with `create_dir_all`, and **fail loudly** if design inputs
   are missing (AGENTS.md §2 — no silent skips; missing picorv32
   inputs ⇒ test failure with the generate instructions, matching
   `load_design` behavior in cts tests).

3. `placement_tree_probe_cts_runtime` (in `cts/mod.rs` tests) —
   `#[ignore]`d; for gcd and picorv32, times `run_cts_with_tree`
   per kind (release build), writes
   `runs/placement-tree-probe/cts.<design>.json`
   `{kind: {wall_s, measure_root_calls, …}}`. jpeg excluded — its
   CTS inputs are probe-derived and heavy; note in shard.

   `measure_root` call counts: wall time alone conflates
   per-call cost × trial count, and different caps can change
   balance/repair decisions (different trial counts is itself a
   finding). `timing::phase` can't be used inside the test process
   reliably — `enabled()` is a `OnceLock` read once per process,
   so env set mid-run may already be locked false by another test.
   Instead thread an optional probe counter with the kind:
   `measure_root`/`balance_clock_trees`/`repair_clock_levels`/
   `run_cts_impl` take `probe: Option<&AtomicUsize>` (or a small
   `CtsProbe` struct if more counters are wanted); production
   `run_cts` passes `None`; `run_cts_with_tree` passes `Some` and
   returns the count with the result. ~15 lines on top of the kind
   plumbing; gives exact per-kind call counts.

### Python probe — `tests/designs/emit_placement_tree_probe.py` (NEW)

Sibling of `emit_placement_rc_probe.py`; **imports** its helpers
(`parse_spef`, `spef_cap_map`, net-name canonicalization,
`run_sta_json`, `_dist`) and `emit_flow_probe`'s DEF path parser.
Does not modify either existing script.

Subcommands:

- `join <design> [--surface ours|ref]` — reads
  `estimate.<design>.jsonl` + routed DEF/SPEF; emits
  `joined.<design>[.<surface>].jsonl` (per-net: name, fanout
  bucket, class, per-ctor wl_dbu/w_pf/c_pf, routed_wl_dbu,
  routed_cap) + prints the validation counts vs the committed
  anchors — gcd 269 and picorv32 6744 are hard gates; jpeg's
  46568 applies to whichever surface the prior probe scored
  (check `emit_placement_rc_probe.py`), the other surface's count
  is reported and cross-checked for consistency, not gated. The
  estimate side is identical for both jpeg surfaces — one
  `estimate.jpeg.jsonl`, two joins. Routed-DEF discovery for jpeg
  uses the same sibling-worktree glob convention as
  `emit_placement_rc_probe.JPEG_SURFACE_GLOB`.
- `calibrate` — per ctor, grid-search (α, κ) minimizing the
  placement-rc-model score `mean over cases |ln median ratio| +
  |ln total ratio|` on `routed_cap / (αW + κC)` over the joined
  population of all four case-surfaces. Writes `calibration.json`
  (per-ctor constants + score + grid provenance) into each design's
  runs dir for the emit test. Grid: α ∈ [0.5, 3.0] step 0.05 coarse
  → local refine ±0.1 step 0.01; κ ∈ {0, 1e-5, 2e-5, …, 1e-4} plus
  refine — the prior fit landed at (1.4, 3e-5); RSMT's shorter
  lengths will push α up and κ's role may shift; record the full
  scored grid in the shard (failed legs stay in the log per
  AGENTS.md §2).
- `report` — builds the Q1/Q2 tables from `joined.*.jsonl` +
  `calibration.json` (markdown to stdout; pasted into the shard).
- `sta <design> <ctor>` — `grus-eda sta --spef
  runs/placement-tree-probe/<design>.<ctor>.placement.spef` vs
  `--spef <routed spef>` (release binary), diffs endpoint slack via
  `run_sta_json` + `_dist` → `sta.<design>.<ctor>.json`
  (median/mean/p90 |Δslack|, same fields as placement-rc-model).
  gcd + picorv32 only.

### Q1 — wirelength ratios vs routed

Per ctor × design × fanout bucket (reuse prior probe's buckets —
check `emit_placement_rc_probe.py` for the exact edges; if it
buckets by pin count use the same): distribution of
`ctor_wl / routed_wl` — report n, median, mean, p10, p90. Plus a
design-level row. jpeg reported per surface (ours/ref). Routed WL
is DEF path length; estimate WL is tree segment length — the ratio
answers "does topology track routed length" directly. Expect PD
≈1.44 (committed fact) as the sanity anchor. Constructor caveats
to state in the shard: `RsmtPrecise` is *provably* ≤ PD on nets
with 4..=9 distinct points (exact RSMT ≤ any Steiner tree) but
only heuristic elsewhere; `RsmtGreedy` has no ≤ PD guarantee —
per-net ratios >1 are possible and are themselves data (they mark
where the heuristic loses to PD). The constructors only diverge
on 4..=9-point nets, so fanout buckets ≤3 will show
rsmt-greedy ≡ rsmt-precise — expected, not a bug.

### Q2 — cap-ratio spread, per-ctor recentered

Per ctor per design-surface: `cap_ratio = routed_cap /
(α_ctor·W + κ_ctor·C)` at that ctor's **own fitted** constants.
Spread metrics: median, p10, p90, max of cap_ratio, and `p90/median`
(the scale-free spread the prior entry quoted: jpeg p90 1.96 vs
median 0.88). Columns: each ctor @ its own fit, plus two PD
references — `pd @ shipped CALIBRATED` (production today) and
`pd @ own fit` (fair topology-only comparison). Fanout-bucketed
medians too — the 0.67 wirelength-ratio correlation says the
answer may be fanout-dependent.

### Q3 — STA slack error per ctor

Same harness/metrics as placement-rc-model's sta phase: per ctor,
`--spef <ctor SPEF>` vs routed `--spef`, endpoint slack deltas →
median/mean/p90. gcd + picorv32. Compare against the committed
baseline: picorv32 PD@CALIBRATED residual median 261 ps.

Caveat for the shard: the legacy `measure_*_estimators_
against_routed_truth` legs scored RSMT trees under the
**PD-fitted** `CALIBRATED` constants — invalid under this
ticket's premise (constants are topology-dependent). The new
per-ctor-fitted numbers supersede them; keep the migrated tests
as the before/after harness but do not compare their old output
to the new tables as if calibrated.

### Q4 — runtime

Three numbers per ctor:

1. **Estimator wall time** — `est_ms` from the dump (per-net,
   aggregated: total, mean, p50, p99 per design). Includes tree
   construction + density + edge pricing.
2. **In-CTS wall time** — `run_cts_with_tree` per kind on gcd +
   picorv32 (release), with exact `measure_root` call counts from
   the probe counter → per-trial normalized cost.
3. **Shipped-path breakdown** — `GRUS_PHASE_TIMING=1 grus-eda cts`
   on gcd (and picorv32 if runtime permits) gives
   `cts.measure_root.parasitics` total + call count under the
   shipped kind — anchors the extrapolation (phase scope per
   model.md; skipped cleanly if the timing.rs carve-out is
   rejected).

`RsmtPrecise` is the runtime risk (exact RSMT ≤ degree 9 —
EXACT_MAX_DEGREE exists because cost grows steeply). If its
estimator time is >~5× PD on high-fanout designs, that alone can
acquit it regardless of accuracy.

## Calibration handoff

`calibrate` writes `calibration.json` once (global per-ctor
constants). The emit test needs it per design — simplest: the probe
copies the same file into each `runs/placement-tree-probe/` dir it
manages, and the emit test reads its own design's copy. Document in
the script docstring; the file is regenerable, not committed.

## Decision gate (pre-registered)

Switch ships iff **all** hold:

1. **Spread**: the winning ctor's `p90/median` cap-ratio spread is
   ≥15% lower than the best PD column (`pd @ own fit`) on at least
   2 of the 3 designs (gcd, picorv32, jpeg-ours primary surface),
   and no design-surface regresses >5%.
2. **STA**: on both gcd and picorv32, the winner's median |Δslack|
   AND p90 |Δslack| improve vs `pd @ shipped CALIBRATED` (the
   production baseline — the 261 ps picorv32 number is the anchor).
3. **Runtime**: winner's estimator wall time ≤ 2× PD per-net mean,
   AND `run_cts_with_tree` wall time ≤ ~1.3× PD on both CTS designs
   (CTS trials amplify per-call cost; justify any overshoot with
   the call-count data in the shard).
4. **Fanout sanity**: if the win is concentrated in one fanout
   bucket, a degree-dependent hybrid (`Pd`/`RsmtPrecise` split at
   the bucket edge) is an allowed ship variant — it must meet the
   same criteria measured as its own "ctor" before shipping.

Otherwise → negative result: shard entry records all four tables,
the gate evaluation per criterion, and the conclusion that the
residual is not reducible by constructor choice at this modeling
level. No production change (the plumbing refactor may still land —
it is bit-exact and is the measurement infrastructure).

If convicted: `PlacementTreeKind::SHIPPED` flips to the winner (or
the hybrid variant becomes a new kind), `CALIBRATED` takes the
winner's fitted constants, goldens regenerate (tests.md), docs
update (docs.md), patch version bump in the same commit.

## Byte-determinism

- `write_spef` already normalizes `*DATE`; emit `pd`-kind SPEF twice
  on gcd → identical sha256 (same check as placement-rc-model).
- RSMT builders are deterministic (used in the deterministic
  congestion path); `par_iter`+`collect` order is stable.
- Post-switch: `test_placement_parasitics_deterministic` (existing)
  + emit `gcd.placement.ours.spef` twice via the golden generator
  → identical sha256; `test_{gcd,picorv32}_cts_def_deterministic`
  green.

## What is NOT measured / caveats to record

- jpeg STA leg (OpenSTA #582 caveat, same as prior ticket).
- jpeg CTS runtime (inputs probe-derived; gcd+picorv32 cover the
  CTS question).
- `*.routed.spef` files are OpenROAD placement estimates — routed
  truth is `*.rcx.spef`/jpeg surfaces only; never mix.
- Driverless nets: in WL join, not cap join — counts reported.
- The `{α,κ}` sweep assumes cap linearity — exact for this model;
  final constants always validated through real emitted SPEFs.
