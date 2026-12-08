# Phase A — attribution protocol

Phase A is **measurement only**. No estimator output may change: every
instrument is an ephemeral env-gated patch to `activity.rs`, reverted
before the run is recorded, exactly like the `GRUS_CYCLIC_PROFILE`
instrumentation `perf-activity-cyclic` used (docs/results.md
2026-12-03). Nothing Phase A produces is committed except the numbers
in `docs/results.md` and the verdict in `decision.md`.

## 1. Per-sweep delta/dirty characterization

### 1.1 What is already known (do not re-derive)

From the `perf-activity-cyclic` profile (docs/results.md 2026-12-03,
debug, this machine):

- picorv32 `in_set=6538` live every sweep (4,973 comb / 1,565 seq),
  512 sweeps, `evals_total=3,347,456`.
- Changes per sweep: 1,048 → ~5,980 plateau by sweep ~50 → 5,922 at the
  cap (= `cyclic_unconverged`).
- `dirty_next/live` ≈ 0.93 over the last 100 sweeps.
- `max_rel_dd` 1.0 → 9.5e-3, `mean_rel_dd` 9.9e-2 → 1.6e-3 — iterate
  drift ~4 orders above the `1e-9` change-test floor, decaying too
  slowly for a safe early bound.
- Comb-topo levels: 23 levels, widths 38–973 (median ~116); 62 unique
  comb expr shapes.
- gcd control: `in_set=232` (197 comb / 35 seq), converges in 34
  sweeps, `cyclic_unconverged=0`.
- A 20,000-sweep experiment (pre-compiled-evaluators code, same map)
  totalled `1.9727e-2 W` — *higher* than the 512-sweep `1.6898e-2 W`
  and further above OpenSTA `1.4396e-2 W`: iterates rise with sweep
  count, so the overshoot is a fixed-point property of the iterated
  map, not cap truncation.

Phase A must **extend** this to per-candidate resolution and the
OpenSTA-output comparison; it does not re-run the profile for its own
sake.

### 1.2 Ephemeral instrumentation spec

One patch to `crates/grus-eda-core/src/activity.rs`, gated on
`GRUS_CYCLIC_DUMP=<path>` (a new env var; the existing
`GRUS_CYCLIC_PROFILE` counters stay as they are). When unset, behavior
and output are bit-identical — the patch is reverted anyway, but the
gate keeps accidental leakage impossible. The patch also adds
`GRUS_CYCLIC_MAX_SWEEPS`, `GRUS_CYCLIC_ORDER`, `GRUS_CYCLIC_DAMP`, and
`GRUS_CYCLIC_INIT` overrides used by the legs in `options.md`; all
default to the shipped values (512 / `topo-then-netid` / `1.0` /
`{0,0}` grounded reset).

Inside `cyclic_fixed_point`, after `order` is built and before the
sweep loop:

- **Topo level** for comb candidates: longest-path depth in the
  comb→comb subgraph restricted to `in_set` (level 0 = no in-set comb
  deps). Computed in one pass over `order` (already topo-sorted).
  Seq copies and comb stragglers get `topo_level = u32::MAX`.
- **SCC census**: build the directed graph `n → dep` over `in_set`
  candidates (comb `input_nets` filtered to `in_set`, seq `data_net`),
  run Tarjan, and record `scc_id`, `scc_size`, `scc_comb`, `scc_seq`
  per candidate. Comb→comb edges are acyclic; cycles exist only through
  seq copies, so non-trivial SCCs are exactly the sequential feedback
  loops with comb logic between flops.
- **Per-candidate accumulators** (indexed by net id, allocated only
  under the env gate): `first_change_sweep`, `last_change_sweep`,
  `change_count`, `sum_abs_dp`, `sum_abs_dd`, `max_abs_dp`,
  `max_abs_dd`, `dp_sign_changes`, `dd_sign_changes`, `still_moving`
  (changed on the final sweep), `final_dp`, `final_dd`. `dp`/`dd` are
  the per-eval deltas `prob_one_new − prob_one_old` and
  `d_new − d_old` in density units (`eff_toggles/window_s`), captured
  inside the `changed` branch — i.e. only when the change test fired.
  Sign-change counters classify monotone vs oscillating trajectories.
- **Per-sweep line** appended to the dump file, one per sweep:
  `sweep, evaluated, changed, failed_new, dirty_next, max_rel_dp,
  mean_rel_dp, max_rel_dd, mean_rel_dd, p50_rel_dd, p90_rel_dd,
  p99_rel_dd, sum_abs_dp, sum_abs_dd, wall_ms`. `dirty_next` = size of
  the union of `dependents[c]` over changed `c`, intersected with
  `in_set` — the worklist estimate (over-approximation is fine; it is
  a characterization, not a scheduler). `rel_dd` =
  `|dd| / max(|d_new|, 1.0)` matching the change-test normalization.
- **Final-sweep changed set**: the net ids whose `changed` fired on the
  last sweep (the `cyclic_unconverged` population), written as a
  separate section so it can be joined to the census.

At function end (after the labeling pass), write two artifacts next to
the per-sweep log:

- `*.candidates.tsv` — one row per `in_set` candidate: `net, kind
  (comb|seq), topo_level, scc_id, scc_size, scc_comb, scc_seq,
  change_count, first_change_sweep, last_change_sweep, max_abs_dp,
  max_abs_dd, dp_sign_changes, dd_sign_changes, still_moving,
  final_dp, final_dd`.
- `*.unconverged.txt` — the final-sweep changed net ids, one per line.

Memory is bounded: per-candidate state is ~15 `f64`/`u32` fields ×
6,538 ≈ 800 KB; the per-sweep log is 512 lines. Runtime overhead is the
extra arithmetic per eval plus one Tarjan pass — acceptable for a
measurement build (the compiled evaluators keep eval cost ~1.1 s
debug for picorv32's 512 sweeps).

### 1.3 Classification rules (pre-registered)

Each `still_moving` candidate is classified from its accumulators:

- **monotone**: `dp_sign_changes ≤ 1` and `dd_sign_changes ≤ 1` across
  all recorded deltas (a single sign is allowed because the first
  recorded delta has no predecessor).
- **oscillating**: `dp_sign_changes ≥ 2` or `dd_sign_changes ≥ 2`.
- **plateaued**: `still_moving == false` but `last_change_sweep` is
  within the last 10% of sweeps run (converged only because the cap
  stopped the clock, not because drift died).
- **decaying**: `still_moving == true` and `max_abs_dd` in the last
  10% of sweeps is < 10% of `max_abs_dd` overall (still moving but
  geometrically dying).

A candidate may match multiple labels; the census reports the joint
distribution, not a single forced class.

### 1.4 Delta/dirty questions Phase A must answer

1. Is per-sweep `changed` count still ~5,900 at the cap, or does it
   decay? (Known: ~5,922 at cap — confirm and get the shape.)
2. Is `dirty_next/live` still ~0.93, i.e. is the whole live set dirty
   every sweep, or does the dirty frontier contract? (Known ~0.93 —
   confirm per-sweep, not just last-100 mean.)
3. What is the joint distribution of the §1.3 classes
   (**monotone** / **oscillating** / **plateaued** / **decaying**) over
   the still-moving set — and is the aggregate drift a geometric
   approach to a fixed point above OpenSTA, a limit cycle, or a floor
   pinned just above the `1e-9` change-test eps? This is the key
   iteration-scheme discriminator: monotone/decaying geometric drift ⇒
   fixed-point overshoot (map or model); oscillation ⇒ iteration
   scheme; eps-floor plateau ⇒ change-test floor.
4. Do `max_rel_dd`/`mean_rel_dd` keep decaying ~4 orders above the
   `1e-9` floor, or do they flatten?
5. Which SCCs hold the still-moving candidates — one giant SCC or many
   small loops? SCC size distribution vs `scc_comb`/`scc_seq` mix.
6. Does `sum_abs_dp`/`sum_abs_dd` (total iterate mass moving per
   sweep) decay, and at what rate vs the 20k extrapolation?

## 2. Unconverged-candidate census

Join `*.unconverged.txt` + `*.candidates.tsv` to the design database in
a post-pass (a small Rust test or Python over the dumped net ids —
**not** committed; the dump already carries net ids). For each
unconverged net record:

- **identity**: driver instance name, driver pin name, LEF cell name,
  Liberty cell name (via `cell_lib_ids` → `lib.cells`), `function`
  shape bucket (the interned `function` string hash — 62 unique shapes
  known for comb).
- **topo-level**: `topo_level` from §1.2; histogram over the 23 comb
  levels plus the seq/straggler bucket.
- **layer mix** (defined here to remove ambiguity): distribution over
  (a) producer kind `comb|seq`, (b) driver cell `is_sequential`/
  `is_latch` flag, (c) comb topo-level decile, (d) SCC size bucket
  (`1, 2–8, 9–64, 65–512, 513+`). "Layer" is read as the
  producer/cell-class/topo layering of the candidate set, not a metal
  layer — activity candidates have no geometric layer.
- **downstream power reach**: for each unconverged net, does its
  resolved activity feed a `Sequential` or `Combinational` group's
  `inst_feed_total_w`? Approximate by joining the net's driver
  instance to the top-10 per-instance divergence table
  (`test_n7_power_decomposition`) and to the `components.tsv` feed.
  This answers "do the unconverged candidates explain the overshoot"
  vs "the overshoot is elsewhere".

The census is committed to `docs/results.md` as tables (counts and
shares, not 5,922 raw rows — the raw TSV stays in `/tmp`).

## 3. Iteration-semantics comparison vs OpenSTA

### 3.1 Available golden surface (GPL boundary respected)

OpenSTA is GPL — its source is never read. The comparison uses only
committed golden **outputs**:

- `tests/designs/{gcd,picorv32}/*.irdrop.inst_power.components.tsv` —
  per-instance `internal/switching/leakage/total` from the
  `set_pdnsim_inst_power` feed (the same feed `inst_feed_total_w`
  sums).
- `tests/designs/{gcd,picorv32}/*.irdrop.reference.json` —
  `power_groups` totals (Sequential/Combinational/Clock/Macro/Pad).
- `*.irdrop.inst_power.tcl` — the feed script (input, not output;
  read for convention only).
- `test_n7_power_decomposition` — the existing instrument that prints
  the group table, `inst_feed_total_w` ours-vs-OpenSTA delta,
  `activity_origin_counts`, `cyclic_unconverged`, and top-10
  per-instance `|Δtotal|` joined to `components.tsv`.

There is **no** OpenSTA per-pin activity golden for picorv32 (only the
microbench `mba`/`mbs` fixtures have activity goldens). So the
iteration-semantics comparison is necessarily at the **power-output
level**: which bounded variant of our iteration scheme moves
`inst_feed_total_w` and the group/instance decomposition toward the
OpenSTA feed.

### 3.2 Comparison protocol

For each leg in `options.md`:

1. Run `grus-eda power --json /tmp/<leg>.json` on picorv32 (debug
   build, same machine, sequential runs) with the env overrides set.
2. Extract `total_w`, `diagnostics.cyclic_unconverged`,
   `diagnostics.activity_origin_counts`, and per-group totals from the
   JSON.
3. Compute `inst_feed_total_w` ours = `report.total_w` (the feed the
   irdrop path consumes) and the delta vs the committed OpenSTA feed
   `1.439582e-2 W` (picorv32) / `1.036152e-3 W` (gcd).
4. Run `cargo test -p grus-eda-core --test irdrop
   test_n7_power_decomposition -- --nocapture` on the same build for
   the group table + top-10 instance divergence (this test recomputes
   `estimate_power` itself, so it reflects the patched code).
5. Run the same on gcd as the control.
6. Record in `docs/results.md`: leg name, env overrides, sweeps run,
   `cyclic_unconverged`, ours `inst_feed_total_w`, delta vs OpenSTA,
   wall time, and whether it moved toward or away.

### 3.3 What "toward OpenSTA" means numerically

Ours is **above** OpenSTA (`1.689834e-2 > 1.439582e-2`), so "toward"
means **decreasing** ours `inst_feed_total_w` toward `1.439582e-2`.
Define:

- `gap = ours_base − opensta = 1.689834e-2 − 1.439582e-2
  = 2.50252e-3 W` (the overshoot).
- A leg "closes share `s`" iff `(ours_base − ours_leg) / gap = s`.
  `s > 0` = toward; `s < 0` = away (worse overshoot).
- The verdict gate (`decision.md`) pre-registers `s ≥ 0.20` as
  "meaningful" — a real scheme difference, not a second-order wiggle.
  Deterministic output means any nonzero `s` is real; the threshold
  guards against shipping a behavior change for a negligible move.

## 4. Boundary conditions

- **GPL**: no OpenSTA source, no copied tables. Golden outputs and
  published descriptions only.
- **No committed code from Phase A**: the instrumentation patch is
  reverted; `git diff` on `crates/` must be clean before the verdict is
  recorded. Measurement legs that need a rebuild use the same patched
  binary.
- **Determinism**: every leg's `power --json` is run twice; the two
  outputs must `cmp`-clean before the number is trusted (the
  `perf-activity-cyclic` protocol).
- **Runtime honesty**: debug-build numbers, this machine, sequential
  runs, `GRUS_PHASE_TIMING=1` for the `power.activity.cyclic` phase
  split where relevant.
