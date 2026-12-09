# drt-met1-hull-penalty — docs update spec

## `docs/results.md`

Dated entry (actual run date) containing:

- Verdict line: `verdict: shipped` / `penalty-insufficient` /
  `penalty-futile`.
- The pre-registered gate restated (thresholds as fixed in
  `decision.md` — cite it).
- Full arm table: arm × design rows with routed/unrouted,
  `wl_total_um`, `met1_share`, `met2plus_share`, `antenna_nets`,
  `findings_total`, `route_ms`, `hull_masked`, `def_sha256_16`.
- Inertness + determinism evidence (masked-control `cmp` results,
  per-leg double-run `cmp`).
- Artifact provenance: ours/oroute DEF shas, PDK paths, patch
  diff location, census/drc commands.
- Open-arm corroboration vs predecessor unmask numbers.
- Honest ran-vs-pending list (any unrun leg + repro command).
- If shipped: winning K, shipped-posture description, regenerated
  golden note, version bump, invariant table on regenerated
  artifacts.
- Runtimes per leg (emit wall-clock, census, drc).

## `docs/e6-drt.md`

Extend the `drt-met1-underuse` follow-up material (the section
that named "hull-interior met1 penalty" as the candidate):

- One-paragraph outcome: which penalty magnitudes were tested,
  the verdict, and the mechanism reading (did the surcharge
  retain share gain while restoring routability — and at what
  magnitude the response saturated, if observed).
- Arm table (condensed: design × arm → unrouted, met1/met2+
  shares).
- Named residuals either way: via/access-stub penalty leakage
  (legs.md L1.3), mask-removal permanence if shipped, or the
  next named follow-up if futile/insufficient.

## `docs/status.md`

One-line update in the DRT/routing section: hull-penalty ticket
status + verdict + pointer to `docs/results.md` entry and
`docs/e6-drt.md` section.

## `kurena/tasks/drt-met1-hull-penalty/design/run-record.md`

Created during implementation (not part of this design commit):
full measurement tables, exact commands, shas, runtimes, the
Phase-A patch diff verbatim + revert evidence, verdict
computation working, extension-rule firing record, and the
honest ran-vs-pending list.
