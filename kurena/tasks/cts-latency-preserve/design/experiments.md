# cts-latency-preserve — Experiment plan

Two phases. Phase A is a host-only instrumentation dump that answers
the separability half of spec question 2 offline. Phase B is the
factorial + scan measurement on the committed probe harnesses that
answers questions 1, 3 and 4 with stdev/slope/lat_min/inserted-count
surfaces per configuration.

## Ground rules (both phases)

- **Harnesses are run as committed, unmodified.** Phases used:
  `artifacts`, `ours`, `ref`, `analyze`, `geometry` (variance probe
  only), `compare`. **`census` is never run** — it writes the committed
  `cts_{,variance_}probe_census.json` historical records, which the
  acceptance forbids touching. `artifacts` hash-pins every input; a
  non-`ok` verdict is a hard block — never regenerate inputs.
- **Ref legs are generated once per probe, then reused.** TritonCTS is
  deterministic on the pinned inputs; `runs/<probe>/<d>/ref/<d>.cts.def`
  persists across `ours`/`analyze`/`compare` runs and every variant's
  analyze re-scores the identical ref DEFs — a built-in control: ref
  numbers drifting between variant runs means the surface broke, stop
  and investigate.
- **Docker/Colima is required** for `ref` + `analyze`
  (`analyze`/`ref` re-exec inside
  `ghcr.io/librelane/librelane:3.0.16`):
  `mise exec docker-cli@latest colima@latest lima@latest -- colima start --memory 12 --cpu 8`
  when not running. Phase A and the `ours`/`geometry`/`compare` phases
  are host-side.
- **Variant mechanism = const edits in `tree.rs`.** The probe `ours`
  phase runs `cargo build --release -p grus-eda` then `grus-eda cts`
  with zero flag overrides; `LEAF_UPGRADE_TAU_NS` /
  `TRUNK_UPGRADE_TAU_NS` are the only knobs the factorial needs. All
  edits are scratch — the final diff contains only the adopted rule or
  nothing.
- **Setup (once)**: `artifacts` + `ref` per probe:

  ```
  bash tests/designs/jpeg/cts_probe.sh artifacts ref
  bash tests/designs/jpeg/cts_variance_probe.sh artifacts ref
  ```

- **Per variant** (order fixed; `geometry` sits between `analyze` and
  `compare` on the variance probe because it consumes the staged
  analysis TSVs):

  ```
  bash tests/designs/jpeg/cts_probe.sh ours analyze compare
  bash tests/designs/jpeg/cts_variance_probe.sh ours analyze geometry compare
  ```

  The second probe's `ours` rebuild is a cached no-op and re-runs CTS
  on identical inputs — keep it: each probe's `analyze` reads only its
  own `runs/` tree, and running the committed phases verbatim is worth
  more than saving ~4 s of CTS time.
- **Before numbers**: the committed census JSONs are the v0.18.26-era
  baseline; the v0.18.27 "after" numbers survive only in
  `docs/results/2026-12.md` (the `runs/` legs are gitignored and absent
  in this worktree). Leg **V0** below re-measures v0.18.27 fresh and
  must reproduce the recorded numbers exactly (deterministic engine,
  identical inputs): jpeg stdev 13.352 ps / slope 0.17276 ps/µm /
  lat_min 1.010002 / lat_max 1.077096 / inserted 628; picorv32 stdev
  8.755 ps / slope 0.13734 / lat_min 0.750003 / lat_max 0.785336 /
  inserted 236. A mismatch is a finding — stop and diagnose before
  spending variants.
- **Record everything**: every variant's numbers — including legs that
  fail or look uninteresting — go into the results-shard entry
  (AGENTS §2: failed/divergent runs stay in the log with root cause).

## Phase A — construction-time group-feature dump

Purpose: per-group decision features for every committed design, so
threshold/gate separability (spec Q2) is computed offline and each
Phase-B leg's predicted construction mix is known *before* it runs.

### Why one dump covers all variants

`run_cts` builds bottom-up: level-0 groups partition sink-pin positions,
level-k groups partition child-buffer *input-pin* positions — all
pre-legalization seed coordinates. `pick_buffer`'s macro choice does
not feed back into grouping, seeding, or any later construction
decision (legalization, §2.8 balancing, and §2.9 repair all run after
the whole tree exists). The only macro-dependent construction input
is the input-pin offset of `clkbuf_*` cells. LEF `PIN A` centres do
differ across the family (clkbuf_1 ≈ (1.11, 1.17), clkbuf_2/4 ≈
(0.60, ~1.04), clkbuf_8/16 ≈ (0.2425, ~1.03) µm), but the committed
designs' cap rule only ever admits `clkbuf_8` (weak side) and
`clkbuf_16` (strong side) — the recorded buffer mixes contain no
`clkbuf_2`/`clkbuf_4`/`clkbuf_1` tree buffers — and those two differ
only in A-pin y by 0.025 µm = 25 dbu (x identical). So within the
variant space the per-group feature set is identical across every
threshold variant; what changes is only which groups clear the gate.
If a scan leg ever produces a `clkbuf_2`/`clkbuf_4` pick, the dump no
longer covers it — check `tree_buffers` in each leg's report and treat
any weaker-strength pick as a stop-and-diagnose event.

### Instrumentation (temporary — removed before commit)

Two `eprintln!` additions in `crates/grus-eda-core/src/cts/tree.rs`,
kept for the whole experiment phase (probe `ours` legs capture stderr
per design under `runs/<probe>/ours/<d>/`, so every variant also
leaves a construction record):

1. In `run_cts`'s level loop, inside the `else` (non-top) branch
   immediately before the `pick_buffer` call:
   `eprintln!("CTS_GROUP level={} seq={} root={}", level, ctr, root_name)`
   — `level`/`ctr`/`root_name` are already in scope.
2. In `pick_buffer`, after `picked` is resolved (it already holds
   `members`, `c_est`, `half_perim_um`, `tau_wire_ns`, `picked`):
   compute the member-centroid mean and max Manhattan branch distance
   in µm — the centroid uses the identical
   `(Σ as i64 / n as i64) as i32` expression `group_wire_tau_ns`
   uses — then
   `eprintln!("CTS_FEAT n={} tau_ps={} mean_d_um={} max_d_um={} halfperim_um={} c_est_pf={} pick={}", ...)`.

Top-level groups take `root_macro` unconditionally and emit no
`CTS_GROUP`/`CTS_FEAT` pair — they are `clkbuf_16` in every
configuration and carry no decision information.

### Runs (host-only, release build)

```
cargo build --release -p grus-eda
TLEF=$PDK_ROOT/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef   # PDK_ROOT default ~/.ciel
LEF=$PDK_ROOT/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
LIB=$PDK_ROOT/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib

for spec in "jpeg tests/designs/jpeg/jpeg.placed.def tests/designs/jpeg/jpeg.sdc" \
            "picorv32 tests/designs/picorv32/picorv32.placed.def tests/designs/picorv32/picorv32.sdc" \
            "gcd tests/designs/gcd/gcd.placed.def tests/designs/gcd/gcd.cts.sdc"; do ...; done
```

— one `grus-eda cts --tlef … --lef … --lib … --def <placed> --sdc <sdc>
--def-out /tmp/cts-lp/<d>.def --report /tmp/cts-lp/<d>.json` per row,
stderr to `/tmp/cts-lp/<d>.groups.txt`. The jpeg/picorv32 SDCs are the
plain committed ones the probes pin; gcd uses `gcd.cts.sdc` (the only
committed gcd SDC — same input the previous calibration used).

### Offline analysis (throwaway python3, not committed)

Parse `CTS_GROUP`/`CTS_FEAT` pairs into a table keyed by
(design, level, seq). Produce, recorded verbatim in the results entry:

- Per (design, level): group count; `tau_ps` and `mean_d_um` /
  `max_d_um` / `halfperim_um` / `c_est_pf` min–p50–max.
- **Leaf separability** (spec Q2): for each candidate gate statistic
  (`tau_ps`, `mean_d_um`, `max_d_um`, `halfperim_um`) and a threshold
  grid, the predicted upgrade fraction of jpeg-L0 vs picorv32-L0
  groups, and whether either design's leaf level ends up *mixed*
  (the known-harmful mode). A separating gate exists only if some
  statistic×threshold upgrades ≈ all of one design's leaf groups and
  ≈ none of the other's — partial splits are evidence *against*, not
  for, adoption.
- **Predicted construction mix** per Phase-B leg (which groups clear
  each candidate rule), cross-checked against each leg's measured
  `tree_buffers` afterwards — a divergence means the dump model was
  wrong somewhere; investigate before trusting later legs.
- Sanity anchor: the dump's per-level tau ranges must reproduce the
  committed calibration histogram (jpeg L0 0.018–0.307 p50 0.038,
  picorv32 L0 0.021–0.084, trunk ranges as recorded) — a mismatch
  means the dump or the inputs drifted.

## Phase B — factorial + scan variants

`pick_buffer`'s gate is `tau_wire_ns > upgrade_tau_ns` per level, with
`run_cts` dispatching `level == 0 → LEAF_UPGRADE_TAU_NS`, else
`TRUNK_UPGRADE_TAU_NS`; the top level always takes `root_buf`. A
threshold of `f32::INFINITY` closes a level's gate completely
(`tau` is finite on every real group) — the "weak" side of each
factor. With **both** gates closed the candidate ladder is `buf_list`
alone, which is exactly the pre-v0.18.27 construction (the dedup is a
no-op on the default list) — leg V3 doubles as a same-session
reproduction of the committed census's before-numbers.

### Core factorial (always run)

| leg | `LEAF_UPGRADE_TAU_NS` | `TRUNK_UPGRADE_TAU_NS` | construction outcome |
|---|---|---|---|
| V0 baseline | `0.00001` (HEAD) | `0.00015` (HEAD) | all `clkbuf_16` — v0.18.27 re-measure |
| V1 leaf-only | `0.00001` | `f32::INFINITY` | leaf `clkbuf_16`, trunk cap-rule (`clkbuf_8`) |
| V2 trunk-only | `f32::INFINITY` | `0.00015` | leaf `clkbuf_8`, trunk `clkbuf_16` |
| V3 neither | `f32::INFINITY` | `f32::INFINITY` | all cap-rule — ≡ v0.18.26 construction |

These four legs answer spec Q1 and Q3 directly: `lat_min(Vx) −
lat_min(V3)` is the latency cost of each level's strong drive;
`stdev/slope(V1)` vs `stdev/slope(V2)` attributes the jpeg win to the
level that carries it. They also bound Q4: a dominating configuration
must live inside this 2×2 (or be justified by a scan leg below).

### Scan legs (conditional on Phase A)

Run only the legs Phase A says are informative; skip the rest and say
so in the results entry.

- **Leaf tau threshold** (spec Q2 first half): pick the threshold
  maximizing design-level separation asymmetry from the dump —
  expected region ~0.08–0.12 ps, i.e. `LEAF_UPGRADE_TAU_NS` ≈
  8e-5–1.2e-4 ns (the const is in ns; picorv32 L0's 0.084 ps max sits
  just below it, inside jpeg L0's bulk). One leg with trunk unchanged.
  Predicted outcome per the dump: picorv32 leaf clean-weak, jpeg leaf
  mixed-or-mostly-weak — the leg measures both the picorv32 latency
  recovery available from leaf weakening *and* the jpeg cost of a
  non-uniform leaf level in one run.
- **Absolute-wirelength leaf gate** (spec Q2 second half): only if a
  µm statistic separates the designs' leaf groups. Scratch
  implementation (~25 lines, removed or promoted per outcome):
  `pick_buffer` gains a temporary `leaf: bool` parameter (call site
  passes `level == 0`); for leaf groups the upgrade test compares the
  winning statistic — `mean_d_um`/`max_d_um` via a small helper, or
  `half_perim_um` which `pick_buffer` already computes for `c_est` —
  against a new const threshold in µm; trunk groups keep the tau gate.
  If `half_perim_um` is the separating statistic the scratch diff is
  nearly free; prefer it on ties (decision.md tie-break).
- **Trunk tau threshold**: only if the dump shows a trunk-level
  separation the factorial misses (jpeg L1 0.245–1.080 ps overlaps
  picorv32 L1 0.288–0.579 ps — expected none; state the overlap table
  as the negative evidence if skipped).
- **Already measured — do not rerun**: the 0.05 ps uniform leaf
  threshold (mixed leaf on both designs) is in the cts-drive-strength
  iteration record — jpeg stdev 17.76 ps, picorv32 14.83 ps, both worse
  than baseline. Cite it as the measured mixed-mode penalty; it is the
  prior for why scan legs that split a leaf level are expected to lose.

### Per-leg procedure

1. Edit the const(s) in `tree.rs` (and the scratch gate for the
   wirelength leg).
2. Run the two probe pipelines per the ground-rules block.
3. Extract the metrics table below into a working note; repeat.
4. After the last leg, revert all scratch edits; the tree returns to
   HEAD (or to the adopted rule, per `decision.md`).

## Metrics extraction (per leg, per design)

From `runs/cts-probe/compare/comparison.json` and
`runs/cts-variance-probe/compare/comparison.json` plus the ours-leg
report JSONs — same field paths as the cts-drive-strength
`measurement.md`:

| metric | source |
|---|---|
| arrival stdev, spread, mean | `cts-probe` `designs.<d>.ours.arrival.stats.stdev` (+ `delta_ours_minus_ref`) |
| pin-level slope (+ pearson) | `cts-variance-probe` `designs.<d>.ours.slope_evidence.pin_level.slope_ps_per_um` |
| wcs_setup / lat_min / lat_max | analyze-leg `scalars` in either comparison (`wcs_setup`, `lat_min`, `lat_max`) |
| inserted count, buffer mix, dummy loads | ours `metrics.inserted_instances` and `*.cts.ours.report.json` `tree_buffers` / `dummy_loads` |
| variance decomposition | `variance_decomposition.between_level`, `within_leaf_share` |
| per-level arrivals (Q1 support) | `cts-variance-probe/analyze/<d>/ours/node_pins.tsv` output-pin arrivals joined to BFS levels via the emitter's `build_topology` reconstruction — per-level median and min output arrival per leg |

The results-shard experiment table has one row per (leg, design) with
stdev, slope, lat_min, lat_max, spread, wcs, inserted count, and the
buffer mix — spec Q4's "net assessment per configuration". The
per-level arrival table (Q1) reports, per leg, the median/min
output-pin arrival at each BFS level on both designs, so the +21/+25
ps can be attributed to leaf-input loading of trunk outputs vs
trunk-input loading of upper levels — the factorial `lat_min` deltas
are the primary decomposition, per-level arrivals the corroboration.

## Iteration rules

- Legs are independent: any order after V0, but run V0 first and
  verify it reproduces the recorded v0.18.27 numbers before spending
  the rest.
- A leg whose `artifacts`/`ours`/`analyze` stage fails is a recorded
  finding, not a retry-forever loop: capture the stage log, classify
  (build failure vs CTS bail vs OpenROAD failure), record, move on.
- If a scratch gate variant changes *construction* behavior beyond
  the intended gate (e.g., predicted mix ≠ measured `tree_buffers`),
  stop that leg's interpretation, fix or drop the variant, and record
  the divergence — do not tune around it silently.
- Runtime is measured, not bounded: record each phase's wall time in
  the results entry like prior probe entries do.
