# decision — pre-registered verdict gate and Phase-B eligibility

This file is written **before** the decomposition tables are examined.
It fixes the denominator, the mechanism classes, the threshold, and
the conditions under which Phase B may ship a fix. Deviating after
seeing the tables requires a recorded reason in the run record and a
re-review of this file, not a silent re-gate.

## 1. Verdict gate (pre-registered)

Denominator: **violating nets on the ours DEF** (119). Pin and cell
counts are reported as secondary shares, never as the primary
denominator, because the ticket's gap is stated in net violations
(119 vs 19) and pin violations are a consequence of net geometry.

Each violating net is assigned to **at most one** primary mechanism by
the ordered classifier below; nets that satisfy no class are
`unclassified_residual`. The classifier uses only T1–T7 outputs and is
deterministic.

| order | mechanism class | assignment rule (first match wins) |
|---|---|---|
| 1 | `missing_diode` | ours diode census = 0 **and** OpenROAD diode census > 0 **and** the net is in OpenROAD's `diode_nets` set (T7) |
| 2 | `pin_access_paint` | ≥50% of the net's violated cells are in `pin_access` (`li1`/`mcon`/`met1`) **or** the net's cumulative (`car`/`csr`) violations are driven by `pin_access`-group cells while no `upper_route` partial violation exists |
| 3 | `layer_choice` | ≥50% of the net's violated cells are in `upper_route` (`met3+`) **and** T6 shows the violated layer is absent from the net's guide layers or above `guide_max_metal` |
| 4 | `antenna_unaware_long_wire` | net has `max_severity >= 2.0` **and** ≥50% of its DEF wire length is on `low_route`+`upper_route` layers **and** it does not meet classes 1–3 |
| 5 | `unclassified_residual` | none of the above |

A mechanism is **dominant** iff its primary-class net count is
**> 50% of 119** (i.e. ≥ 60 nets). Ties and near-ties (<60 for every
class) are `diffuse`.

Verdicts:

- `mechanism-named:<class>` — exactly one class ≥60 nets; Phase B may
  be considered under §3.
- `diffuse` — no class ≥60; the decomposition tables +
  `unclassified_residual` census are the named residual; **no**
  `crates/` change and **no** version bump.

Secondary shares (pins, cells, severity bins, partial/cumulative
split, guide correlation, diode census) are still reported in full —
they explain *why* the primary class won or why the result is
diffuse.

## 2. Hypothesis evaluation rules

Each of the four spec hypotheses gets a numeric verdict line in the
run record, independent of the primary class:

1. **antenna-unaware routing** — supported if `antenna_unaware_long_wire`
   or `layer_choice` is dominant **and** ours' violating nets show
   materially longer `low_route`+`upper_route` wire per violating pin
   than OpenROAD's 19 (median and p90 both reported). Refuted as
   *sole* mechanism if violations are thin-margin (`max_severity`
   mostly <1.5) rather than long-wire-driven.
2. **missing antenna diodes** — answered explicitly by T7. Supported
   only if ours=0 and OpenROAD>0 **and** `diode_coverage_share` >=
   50% (>=60 of the 119 violating nets sit in OpenROAD's
   diode-connected net set); a nonzero OpenROAD count with ours=0 but
   coverage <50% is `contributing`, not dominant. If ours>0 the
   "ours never inserts" claim is false — report both censuses and
   treat the hypothesis as `contributing` unless a bounded emit/route
   path to existing diodes is shown.
3. **pin-access paint** — supported if `pin_access_paint` is dominant
   or if T3 shows cumulative violations whose lower-chain area is
   dominated by `pin_access` layers. Note the known shape: ours'
   committed summary has **no** `met1` violated layers, so this class
   can only win through cumulative (`car`/`csr`) attribution — the
   classifier says so explicitly.
4. **layer-choice** — supported if `layer_choice` is dominant or if
   T6 shows a large share of `met3+` violations on layers absent from
   / above the guide while OpenROAD's 19 concentrate lower. A guide
   that itself contains `met3+` for the same nets weakens this to
   `inherited_from_guide`.

## 3. Phase-B eligibility (conditional)

Phase B requires **all** of:

- verdict `mechanism-named:<class>`;
- a bounded implementation site already present in the codebase
  (`drt/maze.rs` edge cost, `drt/emit.rs` post-pass, or a narrowly
  scoped re-route of violating nets only) — no new placement/legalization
  flow, no DEF-component insertion that changes the netlist, no
  OpenROAD-source port;
- the fix is expressible as one commit-sized change (~50–150 lines per
  AGENTS §6) with deterministic output;
- any golden/test pin change carries prove-red evidence (intentional
  break → red → restore) per AGENTS §7;
- pre-registered regression gates from `acceptance.md`: antenna join
  stays exact vs `check_antennas` on the regenerated DEF, picorv32
  default-posture `unrouted <= 1814` and `lef_expressible` findings
  `<=` pinned residuals, gcd control green, determinism `cmp`-clean,
  version bump in the same commit.

Default expectations (not guarantees):

- `missing_diode` → likely **not** bounded: inserting cells changes
  placement/netlist; unless T7 shows OpenROAD merely *routes to*
  existing diodes, expect measurement-only.
- `pin_access_paint` / `layer_choice` / `antenna_unaware_long_wire`
  → candidate bounded fix is an antenna-aware maze cost or a
  violating-net-only re-route pass; it must be evaluated, not assumed.
- `diffuse` → measurement-only landing.

If no candidate satisfies §3, the landing is the decomposition +
sharpened residual: `docs/results.md`, `docs/e7-drc.md` §20,
`docs/status.md` E7 row, and the design run record. No `crates/`
change, no `Cargo.toml` bump.

## 4. Measurement-only is a valid outcome

The spec explicitly allows diffuse/multi-mechanism. In that case the
deliverable is the committed decomposition (T1–T8), the verdict line,
and the sharpened residual sentence for §20/status — not a fix.

## 5. Ours-DEF regeneration determinism

`generate_drt_ours.sh picorv32` is run **without** `--verify` by
default: at v0.18.20 the emit leg measured `route_ms=713898` (~12 min)
and `--verify` doubles that inside the ticket window. Determinism is
still evidenced by the committed gates (gcd byte-compare test,
serial/parallel identity tests, the v0.12.9 record) plus the emitted
DEF sha256_16 matching the committed reference's
`input_def_sha_prefix` (`cc96fe38a035446d`). A sha mismatch stops the
ticket — route drift since `e7-antenna-refresh` is a finding, not an
attribution input. If a Phase-B fix ships, `--verify` (or an equivalent
two-run `cmp` on the regenerated DEF) becomes mandatory under the
Phase-B gates.

## Files

- `kurena/tasks/drt-antenna-attrib/design/decision.md` — this file
- `kurena/tasks/drt-antenna-attrib/design/decomposition.md` — cell
  model and tables consumed by the classifier
- `kurena/tasks/drt-antenna-attrib/design/run-record.md` — created
  during implementation with the measured shares and verdict
- `docs/results.md`, `docs/e7-drc.md`, `docs/status.md` — landing
  surfaces for either outcome
