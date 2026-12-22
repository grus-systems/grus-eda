# placement-tree-accuracy — tests & goldens

## New tests (all `#[ignore]`d measurement emitters — not verify-lane)

| test | location | purpose |
|---|---|---|
| `placement_tree_probe_dump` | `sta/analysis/tests.rs` | per-net per-ctor `{wl_dbu, w_pf, c_pf, est_ms}` → `runs/placement-tree-probe/estimate.<d>.jsonl` |
| `placement_tree_probe_emit` | `sta/analysis/tests.rs` | per-ctor SPEFs at fitted constants → `runs/placement-tree-probe/<d>.<ctor>.placement.spef` |
| `placement_tree_probe_cts_runtime` | `cts/mod.rs` tests | `run_cts_with_tree` wall time + `measure_root` call count per kind on gcd + picorv32 → `cts.<d>.json` |

`#[ignore]` + doc-comment invocation, matching the jpeg-STA-test
precedent. They are measurement instruments, not correctness gates —
but they must **fail loudly** on missing inputs (AGENTS.md §2): no
`eprintln!("Skipping")` + green. Missing picorv32 placed/routed
inputs → panic with the `docs/e3-sta.md` §6 regeneration pointer.

Migration prerequisite: the dump/emit tests use
`estimate_placement_parasitics_kind` + `PlacementCapModel` — they
land **after** the kind plumbing (steps.md ordering).

## Existing tests touched by the plumbing refactor (bit-exact gate)

The `with_tree`/`with_tree_model` closure API is deleted; call sites
migrate to `estimate_placement_parasitics_kind`:

- `sta/analysis/tests.rs::test_placement_vs_spef_sta_agree`
  (aes/ibex/jpeg, PD builder + `NEUTRAL`) → `Pd` + `NEUTRAL`.
  Semantics identical — stays green unmodified otherwise.
- `sta/analysis/tests.rs::measure_{gcd,picorv32}_estimators_
  against_routed_truth` (print-only `#[test]`s, verify lane) —
  migrate ctor iteration to kinds; they become the committed
  before/after evidence harness.
- `sta/parasitics.rs` unit tests using `_with_tree_model`
  (`test_placement_wire_cap_scale`, `test_placement_coupling_density`,
  `test_placement_parasitics_deterministic`, caps-golden tests) —
  migrate to kind API; `Pd` + same models ⇒ bit-identical.
- `cts/tree.rs` internals: `measure_root`/`balance_clock_trees`/
  `repair_clock_levels`/`run_cts_impl` gain the kind + probe params;
  `pub fn run_cts` passes `SHIPPED`/`None`. All `cts/mod.rs` test
  callers of `estimate_placement_parasitics` (lines ~979, 1614,
  1770, 2158, 2482) keep calling the shipped wrapper — no test
  edits needed pre-switch.

**Gate**: after plumbing, `cargo test --workspace --profile verify`
green with zero golden diffs (`git status` clean on `tests/designs/`).
This proves the refactor is bit-exact before any measurement.

## Unaffected by design (verify, don't assume)

- `test_pd_edge_multiset_vs_placement_spef`,
  `test_pd_vs_spef_parasitics_agree`, `test_pd_length_vs_placement_spef`
  — test the PD *constructor* against OpenROAD's placement SPEF;
  `pdr.rs` untouched ⇒ stay green regardless of shipped kind.
- E1 congestion: `rsmt::build_rsmt_points` congestion call sites,
  `pdr` module, guide parasitics — no edits (spec non-goal).
- `test_placement_vs_spef_sta_agree` — pins `Pd` + `NEUTRAL`
  explicitly via the kind API, so a `SHIPPED` flip does not touch
  it; the PD≡OpenROAD-placement-SPEF equivalence evidence survives
  the switch.

## Conditional blast radius — ONLY if the switch ships

The shipped path feeds `Rc::Placement` STA comparisons and CTS.
Every failure below is either a justified re-pin (numbers in the
shard) or a blocker — no silent tolerance widening.

| surface | files/tests | disposition |
|---|---|---|
| Placement STA vs OpenSTA | `test_{gcd,picorv32,aes,ibex}_placement_rc_matches_opensta` (`*_PLACEMENT` Tol consts, analysis/tests.rs:200-280); `JPEG_PLACEMENT`/`PICORV32_PLACEMENT` consts too | re-pin each Tol to the new measured residual, same commit; shard records old→new per design. If a design's residual *grows*, that's evidence against the switch — revisit the gate, don't paper over |
| Cap goldens | `tests/designs/gcd/gcd.placement.ours.spef` (committed), `tests/designs/gcd/gcd.placement.model.caps.txt`, `tests/designs/picorv32/picorv32.placement.model.caps.txt` | regenerate via `tests/designs/generate_placement_ours_spef.sh <design>` — it drives `sta --parasitics placement` (the shipped path), so post-flip it emits the new constructor + constants automatically; **no script change needed**. caps.txt comes from the same run's `guide_caps.py` extract |
| CTS goldens | `tests/designs/{gcd,picorv32}/*.cts.ours.def` + `.report.json` (committed) | regenerate via `generate_cts_ours.sh <design>` **only if** the new caps move CTS decisions; `test_{gcd,picorv32}_cts_def_deterministic` goes red otherwise — that red IS the signal. Same-commit regen justified by before/after shard numbers |
| CTS STA/e2e | `test_cts_propagated_sta_{gcd,picorv32}`, `test_{gcd,picorv32}_cts_e2e`, `test_cts_delay_breakdown_matches_sta*` | re-measure; tolerances re-pinned only with named residual + shard entry (AGENTS.md lesson 5: integer quantities — small diffs are bugs, find root cause first) |
| Power/irdrop audit | `power.rs`, `tests/irdrop.rs` callers of placement parasitics (check at implementation — `main.rs:1519/2534/2703` are the CLI entry points) | run verify lane; expected unaffected (caps feed STA delays, not DC solve) but verify, don't assume |
| CLI | `grus-eda/src/main.rs` 3 `estimate_placement_parasitics` call sites | no signature change; automatically pick up `SHIPPED` |

## Golden regeneration protocol (switch branch)

1. Land plumbing + emitters + probe + measurement shard entry
   (negative-or-positive tables) — reviewable on its own.
2. Flip `SHIPPED` + `CALIBRATED`; run the full verify lane and
   collect every red.
3. For each red: classify (a) golden content change → regenerate
   via the committed script, (b) tolerance → re-pin with measured
   values, (c) real regression → STOP, the gate criteria failed;
   document and revert the flip.
4. Regenerated goldens + re-pinned tols + `Cargo.toml` patch bump
   in the **same commit** as the flip (AGENTS.md §5 versioning).
5. Byte-determinism: emit `gcd.placement.ours.spef` twice via the
   generator → identical sha256; `test_placement_parasitics_
   deterministic` + `test_{gcd,picorv32}_cts_def_deterministic`
   green.

## Fail-proof (AGENTS.md lesson 7)

- Plumbing: temporarily flip `SHIPPED` to `RsmtGreedy` without
  touching goldens → caps-golden tests must go red; restore.
- Probe: run `join` before `calibrate` → emit test must fail on
  missing `calibration.json` (loud, not skip); run `sta` with a
  deliberately wrong SPEF → nonzero deltas printed (sanity that the
  diff isn't vacuous).
- W/C extraction: on a small fixture, verify `αW+κC` reconstruction
  vs a direct `{α,κ}` run agrees to ~1e-9 relative.

## Verify lanes

- Measurement phase: `cargo test --workspace --profile verify`
  (plumbing bit-exact gate) + clippy `-D warnings`.
- Switch phase: same lanes **plus** the `#[ignore]`d emitters and
  `measure_*` tests run explicitly; jpeg `#[ignore]`d OpenSTA
  tests stay ignored (OpenSTA #582, unchanged).
- The probe script itself: `python3 -m py_compile` + a `--help`
  smoke run; it imports the two existing probe modules — a syntax
  check catches import breakage.
