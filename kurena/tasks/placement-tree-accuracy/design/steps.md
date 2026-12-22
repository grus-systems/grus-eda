# placement-tree-accuracy — steps

Ordered work sequence. Steps 1–3 are unconditional (measurement +
infrastructure); step 4 branches on the decision gate. Each step
ends green on the verify lanes before the next starts.

## Step 0 — prerequisites (no code)

- Confirm inputs present locally: `tests/designs/{gcd,picorv32}/`
  placed+routed DEFs and `*.rcx.spef`; jpeg sibling-worktree
  surfaces under `../<wt>/tests/designs/jpeg/runs/guide-accuracy-
  probe/` (regenerate via `guide_accuracy_probe.sh` in the
  LibreLane container if absent — same recipe as
  jpeg-guide-accuracy-probe).
- `cargo build --release -p grus-eda` — the probe's `sta` phase and
  CTS timing need the release binary.
- Read `emit_placement_rc_probe.py` + `emit_flow_probe.py` fully;
  confirm the import surface (`parse_spef`, `spef_cap_map`,
  canonicalization helpers, `run_sta_json`, `_dist`,
  `_parse_path_taper`, `nets_entries`, `def_units`).

## Step 1 — constructor-kind plumbing (bit-exact)

- `parasitics.rs`: add `PlacementTreeKind` + `SHIPPED`; add
  `estimate_placement_parasitics_kind` (pub(crate)); keep
  `estimate_placement_parasitics` as the shipped wrapper; promote
  `placement_net_work` to non-test `pub(crate)`; dispatch pass-1
  on kind (`Pd` → `placement_net_work_pd`, RSMT kinds →
  `placement_net_work` + rsmt fns).
- Migrate all `with_tree`/`with_tree_model` call sites
  (analysis/tests.rs, parasitics.rs tests) to the kind API; delete
  the closure fns.
- Per-net cap breakdown for the dump: prefer adding
  `wire_cap_coeff_pf`/`coupling_cap_coeff_pf` to `NetRcTree`
  (accumulated beside `total_cap` in `build_net_tree`) — additive,
  no behavior change; fall back to the two-run {1,0}/{0,1} trick if
  the struct change proves invasive (measurement.md W/C detail).
- `cts/tree.rs`: thread `PlacementTreeKind` +
  `probe: Option<&AtomicUsize>` through `measure_root` →
  `balance_clock_trees` → `repair_clock_levels` → `run_cts_impl`;
  `pub fn run_cts` passes `SHIPPED`/`None`; add
  `#[cfg(test)] pub(super) fn run_cts_with_tree`; add
  `timing::phase("cts.measure_root.parasitics")` scope in
  `measure_root` (+ `timing.rs` module-doc carve-out).
- **Gate**: `cargo test --workspace --profile verify` + clippy
  green; `git status` shows zero changes under `tests/designs/`
  (goldens untouched ⇒ bit-exact). Emit `pd` SPEF twice on gcd via
  a scratch run → identical sha256.

## Step 2 — measurement harness

- `sta/analysis/tests.rs`: `placement_tree_probe_dump` +
  `placement_tree_probe_emit` (`#[ignore]`d, loud on missing
  inputs, write only under `runs/`).
- `cts/mod.rs` tests: `placement_tree_probe_cts_runtime`
  (`#[ignore]`d).
- `tests/designs/emit_placement_tree_probe.py`: `join`,
  `calibrate`, `report`, `sta` subcommands importing the existing
  probe helpers (no edits to `emit_placement_rc_probe.py` /
  `emit_flow_probe.py`).
- Run order: `dump` (release) → `join` per design → `calibrate`
  (writes `calibration.json` ×4) → `emit` → `report` → `sta`
  (gcd, picorv32 × ctors) → `cts_runtime` + one
  `GRUS_PHASE_TIMING=1 grus-eda cts` shipped-path run.
- **Gate**: join-count validation matches committed anchors
  (gcd 269 / picorv32 6744 hard gates; jpeg 46568 on the surface
  the prior probe scored — measurement.md); W/C reconstruction
  sanity check passes; all four questions have numbers.

## Step 3 — results shard (unconditional deliverable)

- `docs/results/2026-12.md`: dated `placement-tree-accuracy` entry
  in the established verbose format — Q1 wirelength tables
  (per ctor × fanout bucket × design/surface), Q2 spread tables
  (per-ctor own-fit + PD@shipped + PD@own-fit columns), Q3 STA
  table, Q4 runtime table (estimator + in-CTS + phase breakdown),
  calibration grid provenance, gate evaluation per criterion,
  explicit verdict, runtime notes, what was not run.
- `docs/results.md`: month count + index bullet.
- `docs/e3-sta.md`: update the placement-parasitics section —
  either the new constructor + constants (convicted) or the
  measured negative result and the now-documented conclusion that
  topology choice does not close the residual (acquitted).
- Commit: probe script + emitter tests + plumbing + shard entry.
  If acquitted, this commit IS the ticket (measurement-only).

## Step 4a — convicted: switch + recalibrate

- Flip `PlacementTreeKind::SHIPPED` (or add the hybrid kind);
  `CALIBRATED = {winner_α, winner_κ}` with doc comments citing the
  shard entry.
- Full verify lane → classify every red per tests.md table →
  regenerate goldens via committed scripts, re-pin tols with
  measured values; all in the flip commit + `Cargo.toml` patch bump.
- `docs/status.md`: factual E3 line if the residual description
  changes; `docs/e3-sta.md` constants/constructor text.
- Re-run `measure_*_estimators_against_routed_truth` + the emitter
  tests post-switch for the shard's after-table.

## Step 4b — acquitted: negative result

- No production change beyond the (bit-exact) plumbing. Shard
  entry + `docs/e3-sta.md` negative-result paragraph already landed
  in step 3. Ticket closes measurement-only.
- Optional follow-up noted in shard (not this ticket): PD/RSMT
  degree hybrid, congestion-aware length inflation, per-net-class
  models — only if the fanout/spread tables suggest a direction.

## Cross-cutting

- E1 congestion tree/ranking: zero diffs under `congestion/` call
  sites (rsmt/pdr algorithm files untouched unless a surface
  change is forced — none expected).
- No edits to committed census JSONs; `emit_placement_rc_probe.py`
  / `emit_flow_probe.py` unmodified (imports only).
- Byte-determinism re-verified post-switch (tests.md protocol).
- Commits: step 1 (plumbing, `refactor:`), step 2+3 (probe +
  measurement, `test:`/`docs:`), step 4a flip (`feat:`/`fix:` +
  version bump) — or steps 1–3 single measurement commit if the
  pipeline prefers fewer commits; kurena guidance is ~1 commit per
  ticket so prefer: plumbing commit, then measurement+docs commit,
  then flip commit only if convicted.
