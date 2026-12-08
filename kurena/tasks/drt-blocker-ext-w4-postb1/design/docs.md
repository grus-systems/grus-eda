# drt-blocker-ext-w4-postb1 — Docs

## `docs/results.md` — appended dated entry (end of file)

The ticket's core deliverable is a *measurement-gated
decision on a new route state*, so the entry leads with the
rule and the outcome:

- **Decision rule** (restated from `design/decision.md`):
  D0 vacuous / K1–K5 keep clauses — including the K5
  marginal-efficiency floor `G4_p ≥ G3_p/4` — and the
  `route_ms` budget justification (recorded *before*
  measurement per acceptance).
- **`G3_p` provenance, explicit** (acceptance-required):
  the post-B1 window-3 marginal from this ticket's
  `= 2`/`= 3` same-session legs — per-posture
  `nets(=2) − nets(=3)` and `ms(=3) − ms(=2)` stated
  numerically — or, only if the `= 2` legs could not run,
  the pre-registered w3 fallback (picorv32 ≈ 0.193,
  gcd ≈ 3.88 nets/s) with the cross-state caveat. Also
  report the pre-B1 w4 `G4_p` references
  (picorv32 ≈ 0.0879, gcd ≈ 0.703 nets/s) so the
  pre/post-B1 marginal shift is visible.
- **Three-state tables** per s4 posture (`= 2` / `= 3` /
  `= 4`): unrouted nets **and** pins, `route_ms` absolute +
  ratios, `route_digest`, DEF `xxh3`, `iterations`
  (16 / 20 / →24 iff fired), class recounts where routes
  moved.
- **Window-4 fire evidence** per posture: `WE| windows=` +
  the per-window `fired_iter`/`owners`/`moved`/`recommitted`/
  `failed` lines for all fired windows, wall-class recounts
  (`ext_*` / `window_*` / `standing`, overall + `nw=`),
  commit-iter ranges.
- **`NW|` deltas** — the postb1 census re-run on the `= 4`
  legs, including the `w4_*` lines whose referent shifts to
  the would-be *5th*-window input (disclosed semantics).
- **Marginal gains**, numerically: `G3_p` (post-B1
  window-3), `G4_p` (window-4), and `G4_p/G3_p` per fired
  posture — the acceptance's required figures.
- **Branch taken** + which clause decided it; on D0/revert,
  the named "3 is the measured sweet spot on the post-B1
  tree" conclusion; on a K5 revert, name K5 and the ratios.
- Posture non-regression: control legs' literal/byte-identity
  evidence (`blocker_ext.is_none()` + pinned literals on the
  defaults).
- Determinism runs (2 processes per fired posture),
  prove-red runs, DRC/antenna deltas (or the
  byte-identical-DEF argument), and an explicit
  what-ran-vs-not list naming every leg + duration class
  (picorv32 s4 ~50–70 min attended ×3 states ×≤2 runs,
  default+steer ~46 min; say so).

## `docs/e6-drt.md`

- Constants table (~635): `ATTACH_EXT_MAX_WINDOWS` row —
  shipped value + one-line measured rationale ("fourth
  window re-measured on the post-B1 tree <date>: fired/not-
  fired, nets gained, route_ms cost, `G4/G3` vs the
  post-B1 `G3_p`" or "post-B1 measured sweet spot = 3 —
  fourth window never re-armed / churn no longer converts
  cheaply"). `MAX_ITERS` row's derived bound stays
  symbolic — verify it still reads correctly.
- Blocker-extension paragraph (~872–895): the "iterated"
  sentence gains the post-B1 fourth-window outcome —
  fired_iter cadence (8, 12, 16, 20), owner
  moved/recommit/failed split for window 4, the post-B1
  `G3_p`/`G4_p` numbers, and the keep/revert conclusion
  with a pointer to `docs/results.md`. The measured chain
  gains the post-B1 links: pre-B1 "28 → 24 → 17 → 12" /
  "1,051 → 892 → 790" then B1's "790 → 752" /
  "12 → 10", then →? on keep-4; on revert the chain ends
  at the v0.18.17 values with the sweet-spot sentence.

## `docs/e6-negotiation.md`

- §2.4 rip-up window bullet (~366–383):
  `ATTACH_EXT_MAX_WINDOWS` `(= 3 since drt-blocker-ext-w3,
  re-confirmed by drt-blocker-ext-w4)` and
  `iterations ≤ max_iters + 12` → shipped values
  (`= 4` / `max_iters + 16` on keep-4); append the measured
  post-B1 fourth-window sentence — same content as
  e6-drt, negotiation-side framing: whether the bound is
  still negotiating or exhausted — the K5 efficiency ratio
  measured against the *same-state* `G3_p` is the
  negotiation metric.

## `docs/status.md`

- Header "Last updated" line per convention (ticket slug,
  version, one-line outcome).
- E6 row: update the s4 residual figures **only if** the
  shipped posture's numbers moved (keep-4 — the row's
  "opt-in s4+displacer 790 nets / 2,431 pins" chain gains
  the post-B1 `extend_clean_miss` + w4-postb1 links);
  on revert the v0.18.17 figures stand — record the
  measurement conclusion in the header line instead. Keep
  edits minimal; the row is already long.

## Committed `.log` extracts

Per the established convention — trimmed leg output
including the census sections, named for this ticket and
constant state:

- `tests/designs/gcd/gcd.drt.blocker-ext-w4-postb1.base.s4.log`
- `tests/designs/gcd/gcd.drt.blocker-ext-w4-postb1.w2.s4.log`
- `tests/designs/gcd/gcd.drt.blocker-ext-w4-postb1.w4.s4.log`
- `tests/designs/gcd/gcd.drt.blocker-ext-w4-postb1.default.log`
- `tests/designs/picorv32/picorv32.drt.blocker-ext-w4-postb1.base.s4.log`
- `tests/designs/picorv32/picorv32.drt.blocker-ext-w4-postb1.w2.s4.log`
- `tests/designs/picorv32/picorv32.drt.blocker-ext-w4-postb1.w4.s4.log`
- `tests/designs/picorv32/picorv32.drt.blocker-ext-w4-postb1.default-steer.log`

Include the `WE|`/`WB|`/`WX|`/`WD|`/`NW|` sections and the
`route_ms=`/`route_digest=`/`def=…xxh3=` lines; trim
per-pin probe dumps as prior extracts do. A dedicated
`*.det.s4.log` extract may be committed if the determinism
leg ran separately from the re-pin green run. `.pre`/`.def`
baseline files and any leg not run stay uncommitted in the
main checkout's `runs/` dir.

## Version

`Cargo.toml` `[workspace.package]` 0.18.17 → **0.18.18**
(patch) in the last code-carrying commit **iff** the shipped
diff touches code (keep-4 constant, an `OccMode::Disabled`
digest re-pin, or a fixture strengthening). A pure revert
leaves code+tests byte-identical to v0.18.17 — then no
bump; state that in the commit message per AGENTS §5
(bumps ride functional change).
