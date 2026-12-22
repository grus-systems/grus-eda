# placement-tree-accuracy — design overview

Measure whether switching the placement-parasitics tree constructor
(PD → RSMT greedy/precise) closes the residual per-net cap-ratio
spread that `placement-rc-model` explicitly froze: per-net spread
correlates 0.67 with the wire-length ratio, and PD trees run ~1.44×
longer than routed wire (`docs/results/2026-12.md`
`placement-rc-model`, picorv32 STA residual median 261 ps attributed
to PD-length error). Ship the switch **plus mandatory (α, κ)
recalibration** only if the measurement convicts; otherwise document
the negative result. E1 congestion tree choice and ranking are
untouched; this is a measurement-first ticket with a conditional
production change.

## Evidence

- `estimate_placement_parasitics`
  (`crates/grus-eda-core/src/sta/parasitics.rs:430`) builds every
  net's tree with `pdr::build_pd_tree_for_points` and prices edges
  under `PlacementCapModel::CALIBRATED = {α=1.4, κ=3e-5}` — constants
  fitted **on PD-tree lengths**, so any topology change invalidates
  them (spec: recalibration is mandatory, not optional).
- All three constructors already exist and are callable on the same
  `&[Pt]` pin-point input:
  - `pdr::build_pd_tree_for_points(pts)` → `PdTree { segments,
    check_passed }` (shipped path; input is `net_pins` order).
  - `rsmt::build_rsmt_points(pts)` → optimal closed form for ≤3
    distinct points, greedy Prim-MST + L-flip above (`pub`).
  - `rsmt::build_precise_rsmt_points(pts)` → exact RSMT for 4..=9
    distinct points (`EXACT_MAX_DEGREE`), delegates to the greedy
    builder otherwise — already a degree-dependent hybrid (`pub`).
- `estimate_placement_parasitics_with_tree[_model]`
  (`parasitics.rs:448,472`, `#[cfg(test)]`) already parameterizes the
  estimator over a segment-builder closure **and** the cap model —
  the measurement comparison surface exists today.
- The cap model is **linear in (α, κ) per net**:
  `total_wire_cap_pf = α·W_net + κ·C_net` where
  `W_net = c_pf_per_um·Σ_edges len_um` and
  `C_net = Σ_edges (len_um/2)·(ρ̂_u + ρ̂_v)`. Per-net W/C are
  separable at accumulation time (or via two `{1,0}`/`{0,1}`
  estimator runs) — the entire (α, κ) sweep then runs in Python
  over precomputed per-net statistics, no Rust rerun per candidate.
- Routed ground truth pairings (verified against the committed
  generators):
  - gcd: `gcd.routed.def` (committed) ↔ `gcd.rcx.spef`
    (committed) — same `generate_ref.sh` session
    (`write_def` then `extract_parasitics`).
  - picorv32: `picorv32.routed.def` ↔ `picorv32.rcx.spef`
    (gitignored, regenerate via `generate_ref.sh`).
  - jpeg: sibling-worktree surfaces
    `../<wt>/tests/designs/jpeg/runs/guide-accuracy-probe/upstream/
    jpeg/{ours,ref}/jpeg.drt.{ours,ref}.def` ↔
    `surfaces/jpeg/{ours,ref}/routed/routed.parasitics.spef`
    (`surface.tcl` reads the DEF then `extract_parasitics` —
    confirmed pairing).
- Routed SPEF carries **no wire length** (`*D_NET` is cap-only, no
  `*L` fields) — routed wirelength must come from the routed DEF's
  `+ ROUTED` path geometry. `tests/designs/jpeg/emit_flow_probe.py`
  already has the proven sky130 parser (`_parse_path_taper`,
  TAPER-aware, per-net `length_dbu`, skips `RECT` shapes, asserts
  Manhattan) — reuse by import, do not copy.
- `*.routed.spef` files are OpenROAD's *placement estimate*, not
  routed extraction (placement-rc-model correction) — routed truth
  is `*.rcx.spef` / the jpeg `routed.parasitics.spef` surfaces.
- CTS hot path: `measure_root` (`cts/tree.rs:441`) calls
  `estimate_placement_parasitics` per balance/repair trial; exact
  RSMT cost grows steeply with degree (`EXACT_MAX_DEGREE` exists for
  this reason) — runtime must be measured per constructor inside a
  real CTS run, not extrapolated.

## Key design drivers

1. **Measurement needs no production change for Q1–Q3.** A
   `#[cfg(test)]` emitter produces per-net estimate-side statistics
   and per-constructor SPEFs; the Python probe joins against routed
   DEF/SPEF and drives the release binary's `sta --spef` for Q3.
   Only Q4's in-CTS per-constructor timing needs a small
   behavior-preserving refactor (constructor-kind plumbing).
2. **Per-constructor recentered calibration is cheap and exact.**
   The W/C decomposition turns "refit (α,κ) per constructor" into a
   Python grid search over joined per-net ratios — the same score
   (`mean |ln median| + |ln total|` over the four case-surfaces) as
   placement-rc-model.
3. **The null hypothesis is live.** If routed topology diverges from
   every Steiner-family tree (congestion detours dominate), no
   constructor wins and the correct deliverable is the documented
   negative result — same branch structure as placement-rc-model.
4. **`build_precise_rsmt_points` is already a hybrid** (exact for
   4..=9 distinct points, greedy elsewhere — which is itself
   optimal for ≤3). A PD/RSMT degree-dependent hybrid remains a
   possible ship variant if the fanout-bucketed measurement
   convicts selectively.

## Direction

- **Step A (measurement, no production change):** Rust `#[ignore]`d
  emitter tests + new `tests/designs/emit_placement_tree_probe.py`
  answer Q1–Q4 with numbers into `docs/results/2026-12.md`.
- **Step B (plumbing, bit-exact):** `PlacementTreeKind` enum +
  `estimate_placement_parasitics_kind` + `run_cts_with_tree`
  (cfg(test)) + `cts.measure_root.parasitics` phase scope — zero
  behavioral diff, enables the in-CTS runtime table and the switch.
- **Step C (decision gate):** pre-registered criteria in
  `measurement.md` §decision — convict → switch + recalibrate +
  golden regeneration; acquit → negative result, measurement-only.

## Scope decisions

- **Three constructors only**: `pd`, `rsmt-greedy`, `rsmt-precise`.
  No new tree algorithms (spec non-goal).
- **jpeg STA leg stays out** (same as placement-rc-model: jpeg's
  OpenSTA comparison is `#[ignore]`d for OpenSTA #582; cap/wirelength
  axes cover it).
- **jpeg routed surfaces: `ours` primary, `ref` secondary** — same
  convention as placement-rc-model.
- **No CLI/env-var constructor switch.** Measurement runs through
  cfg(test) emitters and SPEF files; the shipped binary keeps one
  constructor. Avoids a permanent measurement knob in production
  surface.
- **`pd_check_failed_nets` stays** (PD-constructor-specific counter;
  0 under RSMT kinds) — removing it would be an API break for no
  benefit; doc comment updated if the shipped kind changes.
- **E1 untouched**: `rsmt::build_rsmt_points` congestion use,
  `pdr` module, and all congestion ranking code are not modified.

## Doc map

- `model.md` — constructor-kind plumbing, W/C linearity, per-net
  statistics, density field per constructor, determinism, rejected
  alternatives.
- `measurement.md` — ground-truth pairings, probe harness, per-question
  metrics, calibration protocol, decision criteria, negative-result
  branch.
- `tests.md` — affected-test inventory, new tests, golden
  regeneration, re-pin policy, fail-proof, verify lanes.
- `steps.md` — ordered work sequence with gates.
- `docs.md` — documentation checklist.

## Files

Expected implementation touch set (repo-relative):

- `crates/grus-eda-core/src/sta/parasitics.rs` — kind plumbing,
  estimator dispatch, emitter tests.
- `crates/grus-eda-core/src/sta/analysis/tests.rs` — migrate
  `with_tree` call sites to the kind API; add dump/emit/CTS-runtime
  probe tests.
- `crates/grus-eda-core/src/cts/tree.rs` — `measure_root`/balance/
  repair kind parameter, `run_cts_with_tree`, phase scope.
- `crates/grus-eda-core/src/cts/mod.rs` — re-export/test wiring for
  `run_cts_with_tree` (only if needed by tests).
- `crates/grus-eda-core/src/timing.rs` — module-doc carve-out for
  the per-trial phase scope (or skip the scope; see model.md).
- `crates/grus-eda-core/src/congestion/rsmt.rs` /
  `pdr.rs` — only if the switch requires constructor surface changes
  (none expected; all needed entry points already exist).
- `tests/designs/emit_placement_tree_probe.py` — NEW measurement
  script.
- `docs/results/2026-12.md`, `docs/results.md` — measurement tables
  + decision record.
- `docs/e3-sta.md` — constructor/calibration documentation (both
  branches: negative result still updates the residual description).
- `docs/status.md` — conditional E3 note.
- Golden/test data regeneration (conditional on conviction):
  `tests/designs/gcd/gcd.placement.ours.spef`,
  `tests/designs/gcd/gcd.placement.model.caps.txt`,
  `tests/designs/picorv32/picorv32.placement.model.caps.txt`,
  `tests/designs/gcd/gcd.cts.ours.def`,
  `tests/designs/gcd/gcd.cts.ours.report.json`,
  `tests/designs/picorv32/picorv32.cts.ours.*`,
  `Cargo.toml` (patch bump, same commit as behavior change).
