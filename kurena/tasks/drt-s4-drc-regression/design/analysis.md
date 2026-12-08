# analysis — finding/antenna diff and classification model

Everything in Phase A except the probe leg is produced by one
committed script, `tests/designs/drc_posture_diff.py`
(stdlib-only: `json`, `re`, `math`, `argparse`; precedent:
`guide_islands.py`, `guide_caps.py` at `tests/designs/`). It is
invoked manually with explicit paths — it must NOT depend on
gitignored `runs/` contents at test time (AGENTS §2: no silent
skips; a missing input is a hard error).

## Inputs

| input | path (main checkout unless noted) | role |
|---|---|---|
| default DRC JSON | `tests/designs/aes/runs/drt-s4-posture-eval/aes.default.drc.json` | finding set A (fresh re-run copy preferred — A0) |
| s4 DRC JSON | `…/aes.s4.drc.json` | finding set B |
| default route log | `…/aes.default.log` | unrouted-net census, via/wirelength totals |
| s4 route log | `…/aes.s4.log` | same + `blocker-ext window=` fire lines |
| default DEF | `…/aes.default.def` | per-net geometry baseline |
| s4 DEF | `…/aes.s4.def` | per-net geometry candidate |
| ext-owner lines | `EO|` lines from the probe-leg log (legs.md) — pass the run log or a `grep '^EO|'` extract | optional owner census |

Freshness (A0): before diffing, re-run the DRC legs
(measurement.md §DRC-leg template, `--json` into
`runs/drt-s4-drc-regression/`) and assert the **finding set**
(rule+finding identity, below) is identical to the eval JSON's.
Byte-equality is NOT required (`runtime_ms` differs); a
finding-set delta means DRC code drifted — stop, name it,
do not diff stale data.

## Finding identity and matching

A finding is one element of `rules[].findings[]` in the DRC
JSON (`RuleOutcome{family, rule, rule_name, layer, bound,
candidates, findings[]}`; `Finding{bboxes: Vec<RectDbu>, bound,
measured, nets}` — `nets` holds 0–2 net names; spacing → the
two parties, width/area → typically 1 or 0).

Canonical key: `(rule, frozenset(nets), frozenset(bboxes))`.
`RectDbu`'s JSON shape is whatever `report.rs` serializes —
the script must read the first record's actual shape (object
`{xl,yl,xh,yh}` or array) and normalize to a tuple; do not
assume.

Diff default→s4 per rule:

- `unchanged` — key present in both.
- `moved` — s4 finding unmatched by key, but a same-`rule`
  default finding exists with bbox-center distance ≤ 50 µm
  (single-linkage, documented threshold — descriptive, not a
  DRC claim) → same violation, shifted geometry. DBU→µm
  conversion uses the DEF `UNITS DISTANCE MICRONS <n>`
  factor parsed once per input (verify against the LEF —
  do not hardcode).
- `new` — s4 finding with no `unchanged`/`moved` counterpart.
- `resolved` — default finding with no counterpart.

Also diff `rules[].candidates` per rule — the candidate-pair
count is a geometry-volume proxy (s4 routes more wire; more
pairs ⇒ more violation opportunity). Report the per-rule
candidate delta table verbatim.

## Per-finding tags (the classification)

Every `new`/`moved`-regressed finding gets the full tag tuple;
counts are reported per tag AND a primary class is assigned by
the precedence below.

| tag | source | definition |
|---|---|---|
| `net_scope` | `Finding.nets` | `same_net` (≤1 distinct name — intra-net artifact: self-spacing/width/area on own geometry), `foreign` (2 distinct), `untagged` (0) |
| `routed_status` | unrouted censuses + DEF geometry | per named net, mutually exclusive (below) |
| `eo_member` | EO\| file | per named net overlay: `none`/`ext_window`/`ext_window_proxy` (below) |
| `cluster` | `RuleOutcome.layer` + bbox centers | `(rule, layer, 100 µm grid bin of bbox center)` — descriptive density map |

Two orthogonal per-net axes (both recorded in the JSON
sidecar; a net carries one `routed_status` plus an
`eo_member` overlay — window membership is independent of
routed status):

`routed_status` per named net N (mutually exclusive — first
match wins):

1. `s4_only_routed` — N ∈ default-log unrouted census AND N
   has geometry in s4 DEF. (Unrouted census = the per-net
   `  unrouted <name>` blocks in the raw route log — same
   parser handles CLI logs and the probe-leg log, which emits
   the identical format; legs.md.)
2. `changed_both` — N routed in both DEFs but per-net geometry
   signature differs.
3. `identical_both` — N routed in both, signature identical
   (the *foreign party* changed, not N — still a real
   regression cause: neighbor churn).
4. `lost_in_s4` — N routed in default DEF but unrouted in s4
   census (or no s4 geometry) — routing regression on N
   itself; rare, kept for completeness.
5. `partial_both` — N unrouted in both postures but has DEF
   geometry in both (partial/stub routes still emit).
6. `unrouted_both` — N unrouted in both and no s4 geometry.

`eo_member` overlay per net N: `none` | `ext_window` |
`ext_window_proxy`. `ext_window` = N ∈ EO|-file owner set
(any window; `attach_src`/`wave_src`/`outcome`/`commit_iter`
recorded) — **exact only when the probe DEF sha256 == eval
`aes.s4.def` sha256**; on mismatch the tag becomes
`ext_window_proxy` = N ∈ HEAD-leg owner set by name
(design-stable names) — reported separately, never merged.

Per-net geometry signature (DEF parse, below): per layer, the
sorted multiset of segment endpoints + via rows, hashed.
`changed_both`/`identical_both` need only this signature —
not full geometry equality.

Finding-level tags = `net_scope` + multiset of named nets'
`routed_status` + count of `eo_member != none` nets +
`cluster`. Counts table reports each value's finding count;
a finding with mixed statuses counts under each (tags are
not exclusive — stated in results.md).

Primary-class precedence (for the headline "classed as"
count): `same_net` > `ext_window`(any eo_member) >
`s4_only_routed` > `changed_both` > `identical_both` >
`partial_both` > `lost_in_s4`/`unrouted_both` > `untagged`.
Rationale: same-net artifacts are the cheapest explanation;
window owners are the prime mechanism suspect; the rest are
supporting detail. The full tag multiset is always reported
alongside — precedence never hides evidence.

## DEF parser (`--def` inputs)

Parse each DEF's `NETS` section: per net, per layer —
`NEW <layer> x y` / `- <layer> x y` wire rows and via rows.
Produce per net: layer set, segment/via counts, bbox,
approximate wirelength (Manhattan over consecutive same-layer
points; via rows count as vias, 0 length). Document the
approximation in the script header.

**Self-check (required, AGENTS §2-style):** the route log's
emit census prints `via.mcon/via/via2/via3/via4 ours=N` and
`wirelength_um ours=W`. The parser's summed via counts must
equal the `via.*` totals exactly; wirelength must match
`wirelength_um` within a stated tolerance (DEF-coordinate
length vs the router's internal metric may differ — record
the actual ratio, do not silently absorb it). A mismatch is
a parser bug or an emit/filtering surprise — stop and name it.
Also verify parsed net count == log's `routed=` count.

Used for: `changed_both`/`identical_both` signatures,
`s4_only_routed` geometry presence, and antenna deltas
(Δwirelength, Δvias per net).

## Antenna diff

`antenna.nets[]` → per net `pins[]` → per pin `layers[]` →
`par/car/psr/csr {actual, required, violated}`. Pin labels
carry the cell type in parens (e.g. `"_16847_/D
(sky130_fd_sc_hd__dfxtp_2)"`) — extract it for pin-type
correlation.

Diff default→s4:

- violating-net set: `new_violating`, `resolved_violating`,
  `persisting` (net-level; a net is violating if any
  pin/layer/ratio has `violated`).
- per new-violating net: which `(pin, layer, ratio)` cells
  newly violate; actual-vs-required deltas; the net's
  `routed_status`/`eo_member` tags (same machinery — antenna
  violations live on routed geometry); Δwirelength/Δvias/
  layer-mix from the DEF parse; pin cell types.
- aggregate: per-layer and per-ratio violation counts
  d→s4 (does s4 shift violations to upper layers / psr-csr
  vs par?).

## Region/layer cluster evidence

`cluster` tags give the density map. Supplement with the
per-`area_residual`/`notch_residual`/`stub_outside_cover`
lines in the s4 route log (they carry net name + layer +
`RectDbu` region — directly joinable to `met3.6`/`met1.6`
area findings): report how many new area findings co-locate
with a logged residual region (same rule layer + bbox
overlap/center distance). This is the concrete test of
"region-layer cluster" as a *cause* vs a coincidence of
density.

## Hypothesis → observable mapping

| hypothesis (spec §3) | signature in the diff |
|---|---|
| extension-window churn → worse re-commits | new findings concentrate on `ext_window`-tagged nets, esp. owners with `FailedReroute`/`Moved`; s4-only-routed nets that exist only because windows extended the budget |
| displacer rip-up → tighter channels | `foreign` findings where ≥1 party is `ext_window`/`changed_both`; spacing families (met1.x) grow faster than area; route_ms/iteration inflation correlates |
| res-hist step-4 → layer/via drift | layer-mix shift in DEF parse (via3/via4/met3/met4 up); antenna violations concentrate on specific layers/ratios; findings diffuse across nets but layer-correlated |
| diffuse route-quality drift | no tag or layer concentrates; counts spread ~uniformly → named residual |

A mechanism-attributable verdict requires a **named mechanism
+ measurable footprint**: e.g. "K of N new findings carry
`ext_window`" or "all new met3.6 findings co-locate with
logged `area_residual` regions on nets X,Y". Anything less is
diffuse.

## Corroboration (zero legs)

Run the same script on the picorv32 and gcd eval pairs
(artifacts exist). picorv32 s4 *improved* DRC — if its
`resolved` findings carry the same tags that aes's `new`
findings carry, the mechanism story is coherent (the
posture's churn cuts both ways); if tags diverge, that is
itself evidence about scale-dependence. Report as a short
corroboration paragraph, not a second full analysis.

## Outputs

- `runs/drt-s4-drc-regression/<d>.diff.json` — full tag
  multiset + antenna deltas (gitignored sidecar).
- Committed extract `tests/designs/<d>/<d>.drc.
  s4-drc-regression.diff.log` — the text report: per-rule
  finding table (unchanged/moved/new/resolved + candidates
  delta), tag-count tables, primary-class table, antenna
  net/pin/layer deltas, cluster summary, DEF self-check
  results. Filtered verbatim script output — no hand-edited
  numbers (results.md quotes from it).

## Files

- `tests/designs/drc_posture_diff.py` — the script
- `tests/designs/aes/aes.drc.s4-drc-regression.diff.log` —
  committed extract
- `tests/designs/{picorv32,gcd,jpeg}/*.drc.s4-drc-regression.
  diff.log` — only if those diffs run (jpeg gated per
  overview §5)
- `docs/results.md` — entry quoting the extract
