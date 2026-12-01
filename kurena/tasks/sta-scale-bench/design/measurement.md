# sta-scale-bench — measurement protocol

Copy of the perf-profile protocol (`kurena/tasks/perf-profile/
measure.sh` + `design/measurement.md`), scoped to the latchscale family.
The committed driver lives at `kurena/tasks/sta-scale-bench/measure.sh`
— keep it runnable end-to-end so results.md numbers trace to a script.

**Landed + revision-2 fix**: the first run's raw logs were committed at
the repo root by accident — `measure.sh`'s default `OUT` was a bare
`sta-scale-<ts>.log` in the cwd. Revision 2 moves both logs into
`tests/designs/latchscale/` (fixture-dir evidence, matching the
`*.openroad.txt`/`dcalc_*.txt` precedent) and changes the default `OUT`
to `tests/designs/latchscale/sta-scale-<ts>.log` so future logs land
next to the committed evidence instead of at root. See
`review-fixes.md` F1.

## Environment

- Binary: `target/release/grus-eda` (release, like every benchmarks
  number; say so). Build once, reuse for all reps.
- PDK (host): `$PDK_ROOT/sky130A/libs.ref/sky130_fd_sc_hd/` with
  `lib/sky130_fd_sc_hd__tt_025C_1v80.lib`,
  `techlef/sky130_fd_sc_hd__nom.tlef`, `lef/sky130_fd_sc_hd.lef`.
  `$PDK_ROOT` default `~/.ciel`; record the resolved absolute paths in
  the results entry.
- Machine: M4 Mac mini (same as `docs/benchmarks.md`). Record
  `sysctl -n machdep.cpu.brand_string hw.memsize` + macOS version in
  the entry; note any concurrent load (other kurena worktrees, builds).
- Warm-cache caveat: the Liberty `.grus.cache` file sits next to the
  `.lib` in the PDK dir — rep 1 is warm, not cold. If a cold number is
  wanted, move the cache aside once and say so (AGENTS rule 10). For a
  scale bench the lib parse is a constant offset anyway; wall-vs-size
  is what matters. Label "warm cache" in the table.

## Command (zero-wire leg — required for every size)

```
GRUS_PHASE_TIMING=1 /usr/bin/time -l \
  target/release/grus-eda sta \
  --lib    $PDK/lib/sky130_fd_sc_hd__tt_025C_1v80.lib \
  --tlef   $PDK/techlef/sky130_fd_sc_hd__nom.tlef \
  --lef    $PDK/lef/sky130_fd_sc_hd.lef \
  --def    tests/designs/latchscale/latchscale_<size>.def \
  --sdc    tests/designs/latchscale/latchscale.sdc
```

- No `--parasitics`, no `--spef` → zero-wire (wire_delays empty).
- No `--paths` (default 0): path tracing is extra cost outside the
  bench scope; don't pay it.
- `/usr/bin/time -l` stderr tail gives `real`, `maximum resident set
  size` (peak RSS, bytes on macOS). `GRUS_PHASE_TIMING` report also goes
  to stderr — the script must separate the two streams or capture the
  phase table from stderr alongside `time` output (perf-profile's
  script already solved this; copy its approach).
- Record the sta stdout line too: `endpoints=`, `violated=`, `skipped=`,
  elapsed — skipped-endpoint reasons matter for honesty (mass
  `NoPath`/unreached would shrink the effective endpoint count; the
  counts file records what was *attempted* vs what the run reports).

## Reps

- s1–s3: `REPS=5`, report median + min/max; rep 1 noted separately if it
  diverges (cold page cache).
- s4 (~50k): `REPS=3` minimum; if a single run exceeds ~10 min, `REPS=1`
  with the reason stated (still record wall + RSS honestly).
- If reps are bimodal (>2× spread), don't average silently — report both
  clusters and name the likely cause (contention, swap).

## Phase split

From the `GRUS_PHASE_TIMING` stderr report, per size record:

- `sta.load.{liberty,lef,def,sdc}` — should be ~flat vs size except
  `def`/`sdc` parse.
- `sta.prepare.{loads,pi_models,wire_delays,graph,levels,ports,launch,
  clock.*}` — `graph`+`levels` are the build_graph/Kahn candidates.
- `sta.eval.{seeds,walk,endpoints[,endpoints.pulse]}` — expected
  dominant; `walk x1` count is the borrowing-iteration evidence.
- `sta.assemble`, `sta.report.json`(if emitted), `sta.partition.*`
  (absent — 1 class).
- **Untimed residue** = wall − Σphases (= wall − `elapsed=` − load
  phases; `elapsed=` covers the non-load phases, verified on the
  landed log to within a few ms). Landed outcome (revision-2
  corrected figures):
  5–35 ms per rep, roughly flat vs size — ~2–10% of wall on s1's
  sub-second runs, ≤2.5% on s2, <1.5% on s3/s4. Constant absolute
  residue across a 76× cell range ⇒ fixed startup/teardown +
  contention descheduling, not a scaling term; the
  `instrumentation.md` 5%-of-wall tripwire is exceeded only in
  relative terms on s1 and resolves the same way (no size-dependent
  untimed work). No further instrumentation was needed.

## Optional legs (run only if cheap; name the skip otherwise)

- **SPEF leg**: needs OpenROAD `estimate_parasitics` per size inside the
  container on a placed DEF, then `sta --spef`. For s4 this is likely
  minutes-to-hours of container work for marginal info — default plan:
  run on s1 only (proves the parasitic path is exercised on latch
  topology), skip s2–s4 with the reason recorded. Acceptance marks it
  optional.
- **`sample` profile**: one `sample <pid>` (macOS) during the s4 run —
  collapsed stack kept in the results entry as hotspot evidence, same
  as perf-profile did for aes/jpeq.
- **dfxtp control** (optional, strengthens attribution): one extra DEF
  = s4 topology with latches swapped to `dfxtp_1` (same cell count,
  zero borrow arcs). If generation makes this trivial, run it; it
  isolates "latch-ness" from "size" in the scaling fit. Not required —
  skip without guilt if it complicates the generator.

## results.md entry skeleton

Follow the existing dated-entry format in `docs/results.md`:

- Date, machine, binary (`release`), warm-cache label, `REPS`.
- Table: size | cells | latches | nets | endpoints | wall median
  (min–max) | peak RSS | eval.walk ms | prepare.graph ms | untimed %.
- Phase table for s4 (or all sizes if compact).
- Borrowing-iteration evidence paragraph (see `analysis.md`).
- Scaling-law statement + 100k extrapolation labelled *extrapolation*.
- "What was run / not run": probe outcome, SPEF leg status, control leg
  status, any skips with reasons. Failed/divergent runs stay in the log.
