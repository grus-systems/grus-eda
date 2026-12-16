# drt-met1-underuse — docs update spec

## `docs/results.md`

Dated entry (2026-12-xx, actual run date) containing:

- Verdict line: `verdict: mechanism-named:<class>` or `verdict:
  diffuse`.
- The five pre-registered metrics with values + effect sizes +
  PASS/FAIL per class.
- Hypothesis lines `H_access`/`H_supply`/`H_cost`/`H_struct`/
  `H_diffuse` each with evidence pointer (table/file/line).
- Probe-arm table: arm, design, met1 WL share Δ (pp), unrouted Δ,
  runtime, DEF sha256_16.
- Artifact provenance: ours/oroute DEF shas, script version,
  test-leg digests.
- Explicit "ran vs pending" list (e.g., picorv32 arm skipped →
  repro command).
- If Phase B shipped: fix description, invariant table
  (unrouted, lef_expressible, antenna join, gcd, determinism),
  version bump, reference-JSON regen note.

## `docs/e6-drt.md`

New/extended subsection under the routing-quality / layer-
allocation material:

- **met1 underuse attribution**: one-paragraph mechanism verdict.
- Supply/demand summary table (per-layer channel track-length vs
  wirelength demand, ours vs oroute).
- Access-stack census result (entry-layer histogram summary +
  attach-kind/layer distribution).
- Cost-term audit table (the legs.md L3 table, condensed).
- Counterfactual outcomes (G-strip/G-boost/C-cost responses).
- Named residuals: whatever remains unexplained after the verdict
  (feeds the next ticket's spec).
- Update any stale claims (e.g., if the earlier "layer-allocation"
  section implied cost was the whole story).

## `docs/status.md`

One-line update in the DRT/routing section: met1 underuse
attribution status + verdict + pointer to e6-drt.md section.

## `kurena/tasks/drt-met1-underuse/design/run-record.md`

Created during implementation (not part of this design commit):
full measurement tables, exact commands, shas, runtimes, probe
patch diffs + revert evidence, verdict computation working, and
the honest ran-vs-pending list.
