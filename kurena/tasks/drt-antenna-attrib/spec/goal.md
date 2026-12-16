# drt-antenna-attrib: decompose the 119-vs-19 antenna exposure gap

`e7-antenna-refresh` (merged) measured the ours-side antenna
surface for the first time: on the v0.18.20 default-posture
`picorv32.drt.ours.routed.def`, OpenROAD `check_antennas`
reports **119 net / 236 pin** violations and our `drc::antenna`
joins it **exactly** (119/119 per-net) — the checker is correct.
But OpenROAD's own routed DEF on the same design shows only
**19 / 19** — our router's routed-wire antenna exposure is
~6× on nets (~12× on pins), and all 119 violating nets are
*routed* nets (zero overlap with the 1,814-net unrouted census).

This ticket attributes the gap before any fix is attempted —
the same census-then-fix pattern that closed the DRT
negotiation and N7 arcs.

## Phase A — attribution (required first)

1. **Per-net decomposition.** From the committed
   `picorv32.drt.ours.reference.json` antenna block (and a fresh
   `check_antennas -verbose` run if more detail is needed —
   `gate_info` carries per-pin layer/area ratios), decompose the
   119 violating nets:
   - violated-layer distribution (which PAR/PSR/CAR/CSR rules
     fire — partial vs full ratios, which metal layers);
   - wire-area vs gate-area ratio distribution — are violations
     driven by a few very long/high-fanout wires or uniformly
     thin margins;
   - correlation with net class: clock vs signal, layer of the
     violating wire (met1 pin-access paint vs met2/3 long wires),
     guide-covered vs unguided-adjacent nets.
2. **OpenROAD-side comparison.** On `picorv32.routed.def`
   (OpenROAD's route, 19 violations) run the same decomposition
   — what do the 19 look like vs our 119? Which structural
   property (layer usage, wire length distribution, diode
   presence) separates them?
3. **Mechanism hypotheses to evaluate** (pre-register which are
   testable):
   - antenna-unaware routing — our maze cost has no antenna
     term, so long parallel runs on one layer accumulate
     gate-area ratio violations;
   - missing antenna diodes — does the emitted DEF contain any
     antenna-diode cells (`sky130_fd_sc_hd` has them; check
     whether OpenROAD's route inserts them and ours never does);
   - pin-access paint — met1 stubs near pins contribute area
     that OpenROAD's access patterns avoid;
   - layer-choice — our router may prefer met1/met2 where
     OpenROAD spreads to met3+ (check violated-layer histograms).
4. **Verdict gate** (pre-register): name the dominant mechanism
   class with numbers — e.g. "X% of violations are met1
   pin-access on Y% of nets" or "no diodes present; OpenROAD
   inserts N". If no single mechanism dominates (>50% share),
   record the decomposition as the named residual.

## Phase B — bounded fix (conditional)

Only if Phase A names a dominant mechanism AND a bounded fix
exists within this ticket's scope. Candidate directions
(evaluate, don't assume): diode insertion at emit time for
violating nets, an antenna-aware cost term in the maze router,
or a post-route antenna-fixup pass. Constraints if a fix ships:

- `grus-eda drc` antenna join must stay exact vs
  `check_antennas` (the 119/119 property is the gate);
- picorv32 default-posture routed nets must not regress
  (unrouted ≤ 1,814, `lef_expressible` findings ≤ pinned
  residuals);
- gcd control unchanged or provably equivalent;
- determinism `cmp`-clean; version bump per repo rules.

If Phase A lands diffuse/multi-mechanism: measurement-only —
the decomposition table + sharpened residual, no `crates/`
change, no version bump.

## Measurement

- Primary: per-net/per-layer antenna decomposition tables for
  both DEFs; diode census (count antenna-diode cells in each
  DEF); violated-rule histogram.
- `docs/results.md` entry: date, design, ours vs OpenROAD
  numbers, decomposition shares, runtimes.
- Legs: container `check_antennas`/Magic runs (~minutes), ours
  `drc` runs (~seconds) — no multi-hour emit needed unless a
  Phase-B fix requires re-routing (then the picorv32 emit leg
  is ~12 min at v0.18.20, detached).

## Hard constraints

- OpenROAD is BSD-3 — source may be read for understanding
  (not copied); OpenSTA remains GPL — no source.
- Phase-A analysis is read-only on committed artifacts +
  container probes; no `crates/` change unless Phase B ships.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green.
- Version bump iff shipped output changes (same commit).

## Files

- `tests/designs/picorv32/picorv32.drt.ours.reference.json`
  (read), `picorv32.routed.def` / `picorv32.drt.ours.routed.def`
  (gitignored — regenerate via existing scripts if absent)
- `tests/designs/drc_posture_diff.py` or a sibling script if a
  reusable decomposition tool is warranted
- `crates/grus-eda-core/src/drc/antenna.rs`, `drt/` (Phase B
  only)
- `docs/results.md`, `docs/e7-drc.md`, `docs/status.md` (E7 row)
- `kurena/tasks/drt-antenna-attrib/design/` — decomposition
  tables + verdict
