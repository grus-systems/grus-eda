# decision — results.md table schema, recommendation rubric, doc updates

The deliverable is a per-design decision table in `docs/results.md`
that either justifies a follow-up default-ization/preset ticket or
names why the posture stays opt-in. The recommendation reasoning is
recorded **before** any code change is proposed — this ticket
proposes none.

## results.md entry format

One dated `### YYYY-MM-DD — drt-s4-posture-eval: <design>` entry
per design as its legs complete (5 entries, chronological), plus
one closing `### … — drt-s4-posture-eval: posture decision table`
entry carrying the cross-design table and the recommendation.
House style: date, exact commands (or pointer to
`design/measurement.md` templates + per-leg argv deltas), measured
numbers verbatim from the extracts, extract filenames, and honest
caveats (session-dependent `route_ms`, jpeg cap, first-run
postures).

Per-design entry carries: both legs' `guided/routed/unrouted`
census, unrouted pins (`NoPath+Unattachable`), `iterations` +
`blocker-ext window` fires, `route_ms`, DRC `findings_total` +
per-rule deltas vs the sibling posture, antenna violating
nets/pins, DEF sha256 (both postures — cheap identity evidence),
and the sanity-anchor check result.

## Decision-table schema (closing entry)

One row per design, columns:

| design | unrouted nets d→s4 (Δ%) | unrouted pins d→s4 (Δ%) | route_ms d→s4 | ratio | iterations d→s4 (ext windows) | DRC findings d→s4 | antenna nets/pins d→s4 | cap | recommendation |

- `d` = shipped default leg, `s4` = s4+displacer leg; jpeg rows
  labeled `capped@2` (base `--max-iters 2`; s4 `iterations` shows
  any extension windows fired on top).
- `route_ms` ratio = s4/default, same-session pair.
- DRC/antenna columns show both postures' counts and the delta —
  a posture that trades unrouted nets for new DRC/antenna
  findings is not a free win (the w3 K4 precedent: picorv32 s4
  antenna violating nets moved 116→122 on a legitimately changed
  route — disclosed, not gated; same disclosure standard here).
- `recommendation` ∈ {`keep opt-in`, `preset`, `default-candidate`}
  + a one-line reasoning pointer to the per-design entry.

## Recommendation rubric (guidance, not thresholds)

Decide from the measured table; every recommendation states its
reasoning explicitly. Indicative shapes:

- **default-candidate** — s4 cuts unrouted materially on most
  designs (picorv32-scale: the −45.6% precedent; absolute terms
  matter at gcd's 70-net scale where 12 vs 70 is already small)
  at `route_ms` ratio ≲ ~1.5×, with no new DRC rule family and
  antenna movement explainable as route-churn (w3 K4 standard).
  → name the follow-up ticket concretely, e.g.
  `drt-s4-posture-default` (flip `RES_HIST_STEP_DEFAULT` /
  `RipupArg` default, or a `--preset` mechanism — the ticket
  picks).
- **preset** — s4 wins on the congested designs but the cost or
  regression pattern doesn't generalize (e.g., aes/ibex/jpeg
  plateaus eat the extension windows for little yield, or
  route_ms ratio ≫1.5×). → name a preset-scoped follow-up, e.g.
  `drt-quality-preset`, rather than a default flip.
- **keep opt-in** — no material cross-design win, a regression,
  or prohibitive cost. → the named residual in `docs/results.md`
  + `docs/e6-drt.md`/`docs/status.md` says why the posture stays
  opt-in (e.g., "wins confined to picorv32/gcd-scale designs;
  jpeg/aes/ibex show plateau-limited yield at >N× route_ms").

Mixed outcomes are expected and legitimate — the table is the
deliverable, not a forced verdict.

## docs/e6-drt.md + docs/status.md updates

- `docs/e6-drt.md`: the posture/CLI section (~line 631 const
  table, ~line 1506 usage block) gains a dated paragraph recording
  the measured cross-design posture comparison and the
  recommendation — mirroring how `ATTACH_EXT_MAX_WINDOWS`'s row
  already cites w3/w4 measurements. If the recommendation is
  keep-opt-in, this is where the residual is named.
- `docs/status.md`: E6 row's known-gaps cell and/or the
  Last-updated line record the posture decision (the E6 cell
  already tracks "opt-in s4+displacer 790 nets / 2,431 pins" —
  update with the cross-design verdict and any new residual).
- Version bump: `[workspace.package] version` patch bump **only
  if** the recommendation produces a shipped-behavior doc/config
  change; a pure measurement ticket with keep-opt-in outcome
  likely needs none — decide at close-out and record the call in
  the commit message (w4 revert precedent: "no version bump").

## What this ticket does NOT do

- No routing-code, test-code, or CLI-flag changes.
- No OpenROAD/Magic reference legs — the comparison is
  posture-vs-posture on our own emitted DEFs (the committed
  comparison bar per prior tickets).
- No extrapolated estimates presented as measurements — every
  number in the table comes from a run in this ticket; prior
  numbers are cited only as labeled anchors/context.
