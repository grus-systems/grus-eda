# sta-scale-bench — overview

Measure `grus-eda sta` wall time + peak RSS on latch-heavy netlists at
increasing size, name where the wall goes, state the scaling law, and
extrapolate (labelled) to the ~100k-cell target.

This is a **measurement task**, not a correctness task: no OpenSTA golden
is required. The deliverable is an honest scale bound for roadmap planning.

## Recon findings (verified in code, 2026-11-30)

### There is no latch-borrowing iteration to measure

The spec suspects "the timing graph's latch-borrowing iteration". Reading
`crates/grus-eda-core/src/sta/analysis.rs`:

- `eval_sta` (~line 3360) is **one levelized walk** over
  `LevelizedGraph` levels. Latch `D -> Q` borrow arcs are ordinary
  combinational `graph.edges` handled inline in the same pass: the borrow
  window reads the enable's already-propagated arrival, computes
  `cap = open + pulse - unc - setup`, and merges a late-only arrival
  (~lines 3420–3583). No fixpoint, no re-convergence.
- `run_sta_partitioned` (~line 4537) re-runs `eval_sta` **once per
  exception signature class**. A plain clock+IO-delay SDC has zero
  exceptions → exactly 1 eval run. The phase report's `x{count}` field on
  `sta.eval.walk` exposes this directly.
- The only fixpoint loops in the STA path:
  - `build_graph`'s clock-net usefulness pruning: `loop { for edge in
    &graph.edges { ... } }` until no change (~lines 1621–1642) —
    O(edges × passes); passes bounded by clock-net chain depth, not by
    latch count (latch enables are clock-net *consumers*, they seed
    `useful`, they don't deepen it). Inside `sta.prepare.graph`.
  - `propagate_slew`'s `topological_levels(include_seq=true)` with a
    `false` retry on cycle (~lines 1972–1975) — two Kahn passes max,
    inside `sta.prepare.clock.slew`.
- Cyclic latch `D -> Q` feedback **errors out**: `topological_levels`
  bails `combinational loop` (~line 1838). Recorded restriction in
  `docs/status.md` (E3 row: "latch `D -> Q` cycles error out (no phase
  iteration — recorded restriction)"). ⇒ **fixtures must be feed-forward
  latch pipelines/arrays; a Q→D feedback loop is a non-goal** (it fails
  loudly, not silently — but it would block the bench).

So the honest expected answer is "wall is ~linear in graph size; borrow
work is per-arc constant inside `sta.eval.walk`" — but that is a
hypothesis to *measure*, not assume. The bench exists to confirm or
falsify it, and to catch whatever actually dominates (DEF parse,
`build_graph`, endpoint collection, untimed glue).

### Phase timers already exist

`crates/grus-eda-core/src/timing.rs`: `GRUS_PHASE_TIMING=1` enables
`timing::phase(name)` scopes; `timing::print_report()` writes
`phase <name> <ms> x<count>` to stderr at command end. `sta` already has
scopes for load (`sta.load.*`), prepare (`sta.prepare.*`), eval
(`sta.eval.*`), partition (`sta.partition.*`), assemble, report.
Inventory: `kurena/tasks/perf-profile/design/phases.md`.

**Untimed gap found**: `ideal_clock_parity(&cx, &levelized)` at
`analysis.rs:2918` is a full levelized walk (every level × every incoming
arc) sitting *outside* any phase scope — on a 50k-pin design it is real
work invisible in the phase table. Fix: wrap it in
`timing::phase("sta.prepare.clock.parity")` — ~3 lines, generally useful
(per `instrumentation.md`).

### Measurement precedent to reuse verbatim

`kurena/tasks/perf-profile/measure.sh` + `design/measurement.md`:
`GRUS_PHASE_TIMING=1 /usr/bin/time -l target/release/grus-eda sta
--lib $LIB --tlef $TLEF --lef $LEF --def $DEF --sdc $SDC`
(`/usr/bin/time -l` → wall + `maximum resident set size` on macOS),
PDK at `$PDK_ROOT/sky130A/libs.ref/sky130_fd_sc_hd`
(`lib/sky130_fd_sc_hd__tt_025C_1v80.lib`, `techlef/…__nom.tlef`,
`lef/sky130_fd_sc_hd.lef`), median-of-N, warm Liberty cache labelled,
`sample` for hotspot confirmation. This task copies that protocol,
scoped to the new fixture family.

### Fixture precedents

- Hand-written DEF fixtures exist and are the right style template:
  `tests/designs/sta_edge/latch_borrow/latch_borrow.def` (38 components,
  all 8 sky130 latch shapes, grid `PLACED`, no power nets, minimal
  TRACKS) and `tests/designs/microbench/mb.def`.
- Synthesis path precedent: `tests/designs/*/generate_ref.sh` self-invoke
  `ghcr.io/librelane/librelane:3.0.16` (docker/colima on this host — no
  native yosys/openroad/sta on PATH), `librelane config.yaml --from
  Yosys.JsonHeader`, artifacts `*.synth.{v,json}` → `*.floorplan.def` →
  `*.placed.def`. >1 MB artifacts are gitignored with regeneration
  documented; `tests/designs/README.md` records provenance per design
  (hard rule).
- Post-synthesis placement can be entirely host-side:
  `grus-eda floorplan --json|--verilog` → floorplan DEF (UNPLACED),
  `grus-eda place` → legalized placed DEF (jpeg-scale ~1.5 s). That is
  the "ideal/legalized-cheap" placement the spec allows — state it.
- **Unverified risk**: no synthesized latch precedent exists in the repo
  (all latch fixtures are hand-written; `sta-latch-parasitic` also plans
  hand-written). Whether yosys `proc`→`$dlatch`→`techmap`/`abc` maps to
  real `dlxt*`/`dlxb*` sky130 cells is unproven here → probe step first
  (`fixtures.md` §Probe). Fallback: scripted DEF generator (Python
  helpers already have precedent: `tests/designs/guide_islands.py`,
  `vcd2saif.py`, `recount_unrouted.py`).

## Decisions

1. **Fixture family** `tests/designs/latchscale/`: feed-forward latch
   pipeline arrays — `W` lanes × `D` stages, each stage = one
   `dlxtp`/`dlxtn`-class latch + a small comb cone feeding the next
   stage's D. Acyclic by construction (required — see above). Single
   `clk` port, per-lane data inputs at stage 0, last-stage Qs as outputs.
   Sizes ≈1k / 4k / 16k / 50k+ cells (≥3 required; record achieved).
2. **Provenance**: primary = yosys synthesis in the pinned container →
   `*.synth.json` → `grus-eda floorplan` → `grus-eda place` (host).
   Fallback = `gen_def.py` emitting placed DEF directly. Probe decides;
   whichever lands, `tests/designs/README.md` states it honestly.
3. **Commit policy**: commit the smallest DEF + SDC + generator scripts +
   a `counts` file (cell/latch/net per size); gitignore DEFs >1 MB and
   document regeneration (existing `.gitignore` pattern).
4. **Measurement**: zero-wire `sta` on all sizes (SPEF leg optional —
   needs container `estimate_parasitics` per size; run only if cheap,
   else name the skip). `GRUS_PHASE_TIMING=1` + `/usr/bin/time -l`,
   release binary, median-of-N, RSS from `time -l`.
5. **Code changes**: only `timing::phase("sta.prepare.clock.parity")`
   around `ideal_clock_parity` unless measurement demands more
   (`instrumentation.md` has the decision rule). Version bump patch
   (0.17.1 → 0.17.2) iff that lands.
6. **Analysis**: fit wall vs {cells, latches, nets, endpoints, pins};
   state exponent honestly; borrowing-iteration evidence = phase `x`
   counts (eval runs) + structural argument (single pass, per-arc
   constant borrow work) + measured phase shares; ~100k-cell point
   labelled *extrapolation*.

## Risks

- Yosys may not map `$dlatch` to `dlxt*` (or synthesizes them away /
  converts to FFs) → probe first; DEF generator is the safety net and
  still uses real `dlxtp`/`dlxtn` cells (not "faking the ratio").
- Synthesis of ~50k cells in the container may be slow/memory-heavy →
  detached run; fallback caps at whatever is achievable, recorded.
- Feed-forward constraint means the bench does **not** exercise cyclic
  latch borrowing — that is a recorded non-goal, stated in results.md.
- Untimed glue beyond `ideal_clock_parity` may exceed 5 % on huge
  designs → coverage rule: add a scope or name the residue `other`.
- Machine contention on shared host → label machine + any concurrent
  load; median-of-N absorbs scheduling noise, bimodal reps are stated.

## Files

- `tests/designs/latchscale/` — new fixture dir (generator script[s],
  SDC, committed small DEFs, counts file, large-DEF gitignore entries)
- `tests/designs/README.md` — provenance entry (hard rule)
- `.gitignore` — large-artifact patterns
- `crates/grus-eda-core/src/sta/analysis.rs` — only the
  `sta.prepare.clock.parity` phase scope (conditional per
  `instrumentation.md`); `Cargo.toml` patch bump iff it lands
- `kurena/tasks/sta-scale-bench/measure.sh` — committed driver
  (perf-profile precedent)
- `docs/results.md` — dated measurement entry
- `docs/benchmarks.md` — scale table section
