# jpeg-guide-accuracy-probe: whose guides predict routed reality better?

Measure whether grus-eda guides or OpenROAD guides better predict the
final routed-outcome STA surface on sky130 jpeg, using the already-
proven flow-probe chains. The E4.1 criterion treats guide-box overlap
with OpenROAD (>= 0.70) as the quality proxy, but the jpeg flow probe
measured overlap 0.032 while both chains completed detailed routing
with DRC 0 and wirelength parity — so overlap demonstrably fails to
predict routing outcome at 61k cells. The decision-relevant question
is prediction accuracy against final routed reality, not similarity to
the reference. Measurement only: no production changes.

Public baseline facts:

- `tests/designs/jpeg/flow_probe_census.json`: both chains routed
  end-to-end (DRC 0), ours wirelength 1,395 um shorter, full routed
  STA surfaces captured per chain. The routed DEFs are regenerable
  deterministically — but detailed routing costs ~38 minutes per
  chain, so this probe must FIRST check whether the flow probe's
  run artifacts survive on the driving host and only re-run what is
  missing.
- `docs/e4-guides.md` §11: the established decomposition — topology
  axis (ours vs reference guide topology) is the gate residual for
  end-to-end guide STA; parasitics and engine axes are solved. The
  criterion-4 gate compares against OpenSTA on OpenROAD's own guide
  SPEF, i.e. the reference topology is the implicit ground truth.
  This probe tests routed reality as the ground truth instead.
- grus-eda `guide` emits `<d>.guide.ours.spef` (guide parasitics
  SPEF) and OpenROAD `estimate_parasitics -global_routing` gives the
  reference-side equivalent; both are seconds-scale measurements.

## Pre-registered questions

1. Per chain, how close is the guide-stage STA estimate (endpoint
   arrival/slack distribution, WNS/TNS) to the same chain's final
   routed STA? Measure the guide-vs-routed error distribution for
   chain-ours (grus guides) and chain-ref (OpenROAD guides) on jpeg.
2. Which engine's guide-stage estimate predicts its OWN routed
   outcome better — error median/p90/worst per chain?
3. Cross-check: does either guide stage predict the OTHER chain's
   routed outcome better than its own (i.e., is one chain's routed
   result intrinsically closer to what guides assume)?
4. Cost-of-divergence: does the guide-to-routed error scale with the
   guide overlap discrepancy, or is the overlap metric orthogonal to
   prediction accuracy at this scale?
5. Control: the same measurement on picorv32 where overlap is high —
   does prediction accuracy track overlap there?

## Non-goals

- No production changes, no router or topology changes.
- No re-running of detailed routing if valid routed artifacts exist
  (hash-verify them against the committed census first).
- No changes to existing probe harnesses or committed censuses.

## Files

- `tests/designs/jpeg/emit_guide_accuracy_probe.py`
- `tests/designs/jpeg/guide_accuracy_probe.sh`
- `tests/designs/jpeg/guide_accuracy_probe_census.json`
- any committed Tcl the analysis requires
- `docs/results/` monthly shard update
