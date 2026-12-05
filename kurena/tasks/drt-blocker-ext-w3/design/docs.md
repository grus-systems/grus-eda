# drt-blocker-ext-w3 — Docs

## `docs/results.md` — appended dated entry (end of file)

The ticket's core deliverable is a *measurement-gated
decision*, so the entry leads with the rule and the outcome:

- **Decision rule** (restated from `design/decision.md`):
  D0 vacuous / K1–K4 keep clauses / revert conditions, and
  the `route_ms` budget justification (recorded *before*
  measurement per acceptance).
- **Third-window evidence**: `WE| windows=` per s4 posture,
  the third `WE| window fired_iter=…` line with `owners` /
  `moved` / `recommitted` / `failed`, wall-class recounts
  (`ext_*` / `window_*` / `standing`, overall + `nw=`),
  `iterations` 16 → 20 iff fired.
- **Before/after tables** per posture: unrouted nets **and**
  pins, `route_ms` absolute + ratio, `route_digest`, DEF
  `xxh3`, class recounts (`neg_wave`, `neg_attach_stub`,
  `neg_wave_obs_frontier`, `neg_wave_unattributed`, geom
  floor) where routes moved.
- **Marginal gain per added window time**, numerically:
  `(nets^B − nets^N) / (ms^N − ms^B)` per fired posture —
  the acceptance's required figure.
- **Branch taken** + which clause decided it; on revert,
  the named "2 is the measured sweet spot" conclusion.
- Posture non-regression: control legs' literal/byte-identity
  evidence.
- Determinism runs, prove-red runs, DRC/antenna deltas (or
  the byte-identical-DEF argument), and an explicit
  what-ran-vs-not list naming every leg + duration class
  (picorv32 s4 ~35–55 min attended; say so).

## `docs/e6-drt.md`

- Constants table (~633–635): `ATTACH_EXT_MAX_WINDOWS` row —
  shipped value + one-line measured rationale ("third window
  measured <date>: fired/not-fired, nets gained, route_ms
  cost" or "measured sweet spot = 2 — third window never
  re-armed / churn exhausted"). `MAX_ITERS` row's derived
  bound stays symbolic — verify it still reads correctly.
- Blocker-extension paragraph (~824–884): the "iterated"
  sentence gains the third-window outcome — fired_iter
  cadence, owner moved/recommit/failed split for window 3,
  and the keep/revert conclusion with a pointer to
  `docs/results.md`.

## `docs/e6-negotiation.md`

- §2.4 rip-up window bullet (~366–383): `ATTACH_EXT_MAX_WINDOWS`
  `(= 2)` and `iterations ≤ max_iters + 8` → shipped values;
  append the measured third-window sentence (same content as
  e6-drt, negotiation-side framing: whether the bound is
  still negotiating or exhausted).

## `docs/status.md`

- Header "Last updated" line per convention (ticket slug,
  version, one-line outcome).
- E6 row: update the s4 residual figures **only if** the
  shipped posture's numbers moved (keep-3); on revert the
  v0.18.11 figures stand — record the measurement conclusion
  in the header line instead. Keep edits minimal; the row is
  already long.

## Committed `.log` extracts

Per the established convention — trimmed leg output including
the census sections, named for this ticket:

- `tests/designs/gcd/gcd.drt.blocker-ext-w3.s4.log`
- `tests/designs/gcd/gcd.drt.blocker-ext-w3.default.log`
- `tests/designs/picorv32/picorv32.drt.blocker-ext-w3.s4.log`
- `tests/designs/picorv32/picorv32.drt.blocker-ext-w3.default-steer.log`

Include the `WE|`/`WB|`/`WX|` sections and the
`route_ms=`/`route_digest=`/`def=…xxh3=` lines; trim
per-pin probe dumps as prior extracts do. `.pre.log`/`.def`
baselines stay uncommitted in the main checkout's `runs/`
dir (precedent: `runs/drt-neg-wave-residual/*.pre.*`).

## Version

`Cargo.toml` `[workspace.package]` 0.18.11 → **0.18.12**
(patch) in the last code-carrying commit **iff** the shipped
diff touches code (keep-3 constant, generalized test
predicates, or an `OccMode::Disabled` literal re-pin). A
pure revert leaves routing code identical to v0.18.11 —
then no bump; state that in the commit message per AGENTS
§5 (bumps ride functional change).
