# pdk-gf180-cts-quality-probe: measurement-only post-CTS timing-quality comparison on gf180mcuD

Measure the timing quality and legality of the grus-eda clock tree on
gf180mcuD against the TritonCTS reference tree, by feeding both post-CTS
DEFs through the identical OpenROAD analysis surface. Since v0.18.23
grus-eda CTS completes end-to-end on gf180mcuD (6 buffers, depth 2, 35
sinks — see `docs/results/2026-12.md` and the re-measurement recorded in
the private log), quality — not completion — is now the open question:
skew and insertion latency have never been measured for a grus-eda tree on
this PDK. This is measurement only: do not implement production PDK
abstraction, do not tune or patch CTS to close whatever gap appears, and
do not claim gf180mcu or multi-PDK support.

Public baseline facts:

- The reference post-CTS DEF is the CTS probe's committed artifact
  `runs/cts-probe/ref/gcd.cts.def` with its census in
  `tests/designs/gf180mcu/cts_probe_census.json` (TritonCTS: 6 instances,
  depth 2, 35 sinks, worst skew -0.002444 ns, insertion latency
  0.539190-0.541634 ns, clock-net HPWL 613.799 µm — measured in the CTS
  process itself).
- The grus-eda post-CTS DEF is reproducible on demand: release-built
  `grus-eda cts` on the same five pinned inputs with `--root-buf
  gf180mcu_fd_sc_mcu7t5v0__clkbuf_16 --buf-list "gf180mcu_fd_sc_mcu7t5v0__clkbuf_8
  gf180mcu_fd_sc_mcu7t5v0__clkbuf_4 gf180mcu_fd_sc_mcu7t5v0__clkbuf_2"
  --wire-layer Metal2 --dummy-cells "gf180mcu_fd_sc_mcu7t5v0__clkbuf_1
  gf180mcu_fd_sc_mcu7t5v0__clkbuf_2 gf180mcu_fd_sc_mcu7t5v0__clkbuf_4
  gf180mcu_fd_sc_mcu7t5v0__clkbuf_8 gf180mcu_fd_sc_mcu7t5v0__clkbuf_16
  gf180mcu_fd_sc_mcu7t5v0__clkinv_2 gf180mcu_fd_sc_mcu7t5v0__inv_4"` exits 0
  in ~50 ms and writes both outputs. (`inv_4` substitutes for sky130's
  `inv_6`, which gf180 does not carry — record this substitution in the
  census.)
- The re-measurement showed grus-eda's inserted buffers come out `PLACED`
  with coordinates, but nothing is known about their legality (rows,
  sites, overlap) or about either tree's timing quality under a common
  analysis.
- The reference skew/latency numbers in the committed census were captured
  in the same OpenROAD process that ran CTS. For a like-for-like
  comparison both DEFs must go through one identical analysis-only Tcl —
  the reference leg is re-measured, not copied from the census, so any
  process-dependent difference between in-CTS and analysis-only capture is
  itself visible (record both if they differ).
- The sky130 measuring stick: `tests/designs/gcd/gcd.cts.reference.json`
  and its committed harness document what agreement looks like on sky130;
  cite it as context, not as a target.

## Pre-registered questions

1. Does OpenROAD read the grus-eda post-CTS DEF cleanly — no parse errors,
   no dangling nets, no missing macros?
2. Are the grus-eda-inserted buffers legally placed (`check_placement`:
   0 violations or how many, of what kind)?
3. Under the identical analysis (`set_wire_rc -layer Metal2`,
   `estimate_parasitics -placement`), what are worst clock skew
   (setup/hold) and insertion latency (min/max) for each tree, and what is
   the delta?
4. Does the re-measured analysis-only reference surface reproduce the
   committed in-CTS census values (skew -0.002444 ns, latency
   0.539190-0.541634 ns), or is there a process-dependent difference?
5. What do the secondary timing surfaces say — worst setup/hold slack
   (WNS) and total negative slack (TNS) for each post-CTS design?
6. `first_blocking_class`: none, or the first stage at which the grus-eda
   leg cannot be compared (def_parse / placement_illegal / analysis_crash
   / output_parse), with verbatim evidence.

## Required measurement design

Follow the established probe shape (`tests/designs/gf180mcu/cts_probe.sh`
is the template): a `cts_quality_probe.sh` driver plus a Python
compare/emit module, everything large under gitignored
`tests/designs/gf180mcu/runs/cts-quality-probe/`, one committed census
`tests/designs/gf180mcu/cts_quality_probe_census.json`. Phases:

- **artifacts**: hash the pinned inputs against the committed censuses
  (placement probe's `gcd.ref.def`, scoping flow's final SDC, tt liberty,
  cell LEF, nom TLEF) plus the CTS probe's reference post-CTS DEF
  `runs/cts-probe/ref/gcd.cts.def`. On miss/mismatch regenerate exactly
  once through the committed upstream phases (placement probe
  artifacts+ref, cts probe ref — never any census). Record reused vs
  regenerated per input.
- **ours**: release-build grus-eda, run exactly one `grus-eda cts`
  invocation with the gf180 flag surface quoted above, capture
  stdout/stderr/exit/report/DEF. A failure here is evidence, recorded,
  not fixed.
- **analyze**: for each post-CTS DEF (reference first, then ours), one
  clean OpenROAD process inside the pinned LibreLane container running the
  identical analysis-only Tcl: read liberty/TLEF/LEF/DEF/SDC →
  `set_wire_rc -layer Metal2` → `estimate_parasitics -placement` →
  `check_placement` → the clock report surface (`report_clock_skew
  -setup/-hold -digits 6`, `worst_clock_skew`, insertion latency min/max
  per the CTS probe's scalars capture) → WNS/TNS for setup and hold.
  Marker-bracket every stage; capture per-stage exit evidence. The two
  runs differ only in the DEF path — no other token.
- **compare/census**: parse both capture sets with degrade-not-fail
  semantics into `cts_quality_probe_census.json`: both skews and the
  delta, latency ranges, legality violation counts, WNS/TNS, the
  analysis-only-vs-in-CTS reference comparison, buffer census of both
  trees, `first_blocking_class` with verbatim evidence, input provenance
  (reused/regenerated + hashes), runtime and container/OpenROAD versions.
  Never fabricate numeric agreement across a failed leg — a missing side
  is null with its reason, not a number.

## Required honesty rules

- Every number in the census must trace to a committed-script capture in
  `runs/cts-quality-probe/`; no hand-copied values.
- DEF UNITS come from the DEF being analyzed, not assumptions.
- The comparison is symmetric only where both sides produced the quantity;
  label single-sided quantities.
- Negative controls stay negative: if either analysis leg exits nonzero or
  a report marker is missing, the census records the failure class instead
  of a metric.
- `docs/results/2026-12.md` gains the entry in the established format:
  date, design, reference value, our value, difference, runtime, and the
  residual or divergence named.

## Non-goals

- No production Rust changes, no `Cargo.toml`/`Cargo.lock` changes, no CTS
  algorithm or parameter tuning — whatever gap appears is the next
  ticket's input, not this one's problem.
- No re-measurement of the reference tree's construction (the committed
  `gcd.cts.def` is the reference input; only its analysis is re-run).
- No routed-DEF or multi-corner analysis, no picorv32, no other PDK.
- No changes to the committed cts probe harness or census.

## Files

- `tests/designs/gf180mcu/cts_quality_probe.sh`
- `tests/designs/gf180mcu/emit_cts_quality_probe.py`
- `tests/designs/gf180mcu/cts_quality_probe_census.json`
- `docs/results/2026-12.md`
