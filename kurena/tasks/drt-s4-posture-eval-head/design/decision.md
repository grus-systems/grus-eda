# decision — refreshed table schema, recommendation rubric, doc updates

The deliverable is a **refreshed** per-design decision table in
`docs/results.md` that re-issues the eval's stale keep-opt-in
calls on HEAD evidence. The eval's 2026-12-06 decision entry
stays untouched as history; the new entry carries the updated
table with per-row measurement vintage made explicit. The
recommendation reasoning is recorded **before** any follow-up
is proposed — this ticket proposes none.

## results.md entry format

Two dated entries (house style: date, exact commands or
pointer to `design/measurement.md` templates + per-leg argv
deltas, measured numbers verbatim from extracts, extract
filenames, honest caveats):

1. `### YYYY-MM-DD — drt-s4-posture-eval-head: jpeg posture
   pair on HEAD (capped@2)` — written as each leg lands.
   Contents per the eval's jpeg entry shape: both legs'
   `guided/routed/unrouted` census, unrouted pins
   (`NoPath`+`Unattachable` split), `iterations` +
   `blocker-ext window` fires, `route_ms`, DEF sha256 pair,
   DRC `findings` + per-rule deltas d→s4, antenna
   nets/pins, the `default-i2` sha256 anchor result, any
   attempt-N restart record, extract filenames. The s4-i2
   leg's `route_ms`/`drt: total` wall is recorded
   separately from `route_ms` (eval did the same).
2. `### YYYY-MM-DD — drt-s4-posture-eval-head: refreshed
   posture decision` — the closing entry: refreshed decision
   table, per-design recommendations with reasoning,
   determinism record, version-bump decision.

## Refreshed decision-table schema

Same columns as the eval table plus a **vintage** marker —
the whole point of this ticket is that the eval rows are
mixed-era:

| design | unrouted nets d→s4 (Δ%) | unrouted pins d→s4 (Δ%) | route_ms d→s4 | ratio | iterations d→s4 (ext windows) | DRC findings d→s4 | antenna nets/pins d→s4 | cap | vintage | recommendation |
|---|---|---|---|---|---|---|---|---|---|---|

- **jpeg** — new HEAD pair (`default-i2`/`s4-i2`,
  `--max-iters 2` both), vintage `HEAD v0.18.17`.
- **aes** — HEAD s4 numbers from the
  `drt-s4-drc-regression` probe leg, vintage
  `s4=HEAD probe / d=eval DEF (byte-stable)`:
  unrouted nets 3,122→**1,923** (−38.4%), pins
  4,505→**4,199** (−6.8%; `NoPath`=3,734 +
  `Unattachable`=465), `route_ms` 246,208→~1,676,650
  (~6.8×; probe runs 1,678,356 / 1,674,944), iters 8→20
  (3 windows @ 8/12/16), DRC findings **3→3 flat**,
  antenna **205/214→225/258**. Footnote required: the pair
  is mixed-era — the default side is the eval v0.18.13 DEF
  (valid: BothParties byte-stable), the s4 side is the HEAD
  in-process probe leg (CLI-identical census; DEF sha256
  `4703c6b5…` ≠ eval `987e072d…`, expected post-B1). The
  eval row (3,122→2,028, 4,505→4,366, 3→9, 205/214→
  235/266) stays in the 2026-12-06 entry as history; the new
  entry carries a **dated correction note** naming the
  superseded cells.
- **gcd / picorv32 / ibex** — eval numbers carried forward,
  vintage `eval v0.18.13 (pre-B1 s4)`. Honest annotation
  required: post-B1 changed the s4 routes on gcd (12→10
  nets / 23→12 pins) and picorv32 (752 nets / 2,536 pins
  per `drt-neg-attach-residual`; DRC 4 findings, antenna
  110/137 per its DEF legs) — those HEAD deltas live in
  their own tickets' entries; this table keeps the eval
  pair because no fresh same-session pair exists and the
  verdict doesn't hinge on their exact s4 cells. ibex s4
  was never re-measured post-B1 — say so.

## Recommendation rubric (guidance, fixed before numbers land)

The eval rubric stands (`keep opt-in` / `preset` /
`default-candidate`); what changes is the **evidence
standard for the DRC/antenna axes**, per overview
decision 4. For each contested design the entry must state,
explicitly and separately:

1. **Unrouted yield** — nets and pins d→s4 (the stub-
   conversion split `NoPath`/`Unattachable` decides whether
   the pin number is real yield or churn).
2. **DRC findings** — count d→s4 plus the diff's
   new/resolved/moved decomposition (same_net vs foreign,
   routed-status tags) — a flat count with churned members
   is not the same as flat-and-stable.
3. **Antenna** — nets/pins d→s4 **plus the coverage/
   composition decomposition** from `drc_posture_diff.py`:
   how many `new_violating` nets are `s4_only_routed` with
   `dwl=0.0` (coverage — mechanically added by routing more
   nets) vs `changed_both` (genuinely worsened shared
   routes). The aes precedent: 54/72 new violating nets
   were coverage. "Regresses on every axis" is judged on
   *genuine* degradation, with the raw counts disclosed
   alongside — the entry must say which reading it used.
4. **Cost** — same-session `route_ms` ratio and iterations/
   windows fired.

**jpeg verdict rule (pre-registered, from the spec):**
keep-opt-in stands **only if** HEAD DRC/antenna still
regresses on every axis *and* the pin yield stays weak;
otherwise the verdict may move to preset for jpeg too.
Reading: "every axis" = findings + antenna nets + antenna
pins all genuinely worse under criterion 3; "pin yield
weak" = the eval's standard (large-design pin Δ in the
−2%…−12% band, i.e. stub conversion eating the net gain).
If the antenna delta decomposes as mostly coverage while
findings stay flat-or-better and pins improve materially,
the honest call is preset — the posture buys nets *and*
cleanliness on the design that can afford the wall time.
State the reasoning before naming any follow-up.

**aes row:** apply the same standard for consistency —
its HEAD cells already show findings flat (3→3) and
antenna +20/+44 that the regression ticket decomposed as
coverage/composition-dominant. Whether that moves aes off
keep-opt-in is decided by the same rubric, with the
mixed-era caveat disclosed; do not re-litigate the
regression ticket's mechanism verdict (measurement-only,
named residuals stand).

**gcd/picorv32/ibex:** recommendations carry forward as
**preset** — their eval-era wins (nets −50%…−83%, DRC
neutral-to-better) are not contradicted by anything this
ticket measures; the post-B1 deltas noted above are
directions-of-travel evidence, recorded as context.

**Cross-design verdict:** restate preset vs the alternatives
only if the refreshed rows change the picture (e.g., jpeg
joining preset strengthens it; jpeg staying keep-opt-in
leaves the eval verdict standing with two named exceptions).
Either way the entry names the reasoning.

## docs/e6-drt.md + docs/status.md updates

- `docs/e6-drt.md` (~lines 1028–1047, the
  `drt-s4-posture-eval` posture paragraph): append a dated
  follow-on paragraph — HEAD re-measurement of jpeg
  capped@2, the refreshed per-design calls (pointer to the
  results.md closing entry, not duplicated tables), and the
  revised keep-opt-in caveat line ("the aes/jpeg
  keep-opt-in caveat stands" must be rewritten to match the
  new verdict — it cannot stay stale).
- `docs/status.md`: E6 row known-gaps cell — the cell
  already carries the eval verdict + the regression
  attribution clause; append the HEAD refresh outcome in
  one clause (jpeg HEAD numbers direction + revised calls).
  `Last updated:` line: prepend the new dated entry naming
  this ticket and version (if bumped — none expected).
- Version bump: `[workspace.package] version` — **no bump
  expected** (measurement + docs only; the eval/w4-revert
  precedent). Record the call in the close-out commit
  message.

## What this ticket does NOT do

- No routing-code, test-code, or CLI-flag changes.
- No OpenROAD/Magic reference legs — posture-vs-posture on
  our own emitted DEFs (the committed comparison bar).
- No re-measurement of gcd/picorv32/ibex/aes legs — aes HEAD
  numbers come from the committed regression-ticket
  artifacts; the others stay eval-era with vintage labels.
- No jpeg EO/`blocker_ext` owner census — would cost a
  second ~4 h leg for attribution the verdict doesn't
  need; if implementation decides it does, escalate via
  the kurena card first.
- No extrapolated estimates presented as measurements —
  every table number comes from a run in this ticket or a
  cited committed artifact; eval numbers are labeled by
  vintage.
