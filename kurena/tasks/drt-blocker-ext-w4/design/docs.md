# drt-blocker-ext-w4 — Docs

## `docs/results.md` — appended dated entry (end of file)

The ticket's core deliverable is a *measurement-gated
decision*, so the entry leads with the rule and the outcome:

- **Decision rule** (restated from `design/decision.md`):
  D0 vacuous / K1–K5 keep clauses — including the K5
  marginal-efficiency floor `G4_p ≥ G3_p/4` against the
  committed w3 reference — and the `route_ms` budget
  justification (recorded *before* measurement per
  acceptance).
- **Fourth-window evidence**: `WE| windows=` per s4 posture,
  the fourth `WE| window fired_iter=…` line (expected
  `fired_iter=20`) with `owners` / `moved` / `recommitted` /
  `failed`, wall-class recounts (`ext_*` / `window_*` /
  `standing`, overall + `nw=`), `iterations` 20 → 24 iff
  fired.
- **Before/after tables** per posture: unrouted nets **and**
  pins, `route_ms` absolute + ratio, `route_digest`, DEF
  `xxh3`, class recounts (`neg_wave`, `neg_attach_stub`,
  `neg_wave_obs_frontier`, `neg_wave_unattributed`, geom
  floor) where routes moved.
- **Marginal gain per added window time**, numerically:
  `(nets^B − nets^N) / (ms^N − ms^B)` per fired posture —
  the acceptance's required figure — **plus** the
  `G4_p / G3_p` efficiency ratio vs the w3 window-3
  reference (picorv32 ≈ 0.193 nets/s, gcd ≈ 3.88 nets/s).
- **Branch taken** + which clause decided it; on D0/revert,
  the named "3 is the measured sweet spot" conclusion; on a
  K5 revert, name K5 and the ratios.
- Posture non-regression: control legs' literal/byte-identity
  evidence.
- Determinism runs, prove-red runs, DRC/antenna deltas (or
  the byte-identical-DEF argument), and an explicit
  what-ran-vs-not list naming every leg + duration class
  (picorv32 s4 ~45 min attended ×2 pre+post, default+steer
  ~46 min; say so).

## `docs/e6-drt.md`

- Constants table (~633–635): `ATTACH_EXT_MAX_WINDOWS` row —
  shipped value + one-line measured rationale ("fourth window
  measured <date>: fired/not-fired, nets gained, route_ms
  cost, G4/G3 ratio" or "measured sweet spot = 3 — fourth
  window never re-armed / churn no longer converts cheaply").
  `MAX_ITERS` row's derived bound stays symbolic — verify it
  still reads correctly.
- Blocker-extension paragraph (~824–887): the "iterated"
  sentence gains the fourth-window outcome — fired_iter
  cadence (8, 12, 16, 20), owner moved/recommit/failed
  split for window 4, and the keep/revert conclusion with a
  pointer to `docs/results.md`. The measured chain
  "28 → 24 → 17 → 12" / "1,051 → 892 → 790" gains a →?
  arrow on keep-4; on revert the chain ends at the w3
  values with the sweet-spot sentence.

## `docs/e6-negotiation.md`

- §2.4 rip-up window bullet (~366–386): `ATTACH_EXT_MAX_WINDOWS`
  `(= 3)` and `iterations ≤ max_iters + 12` → shipped values
  (`= 4` / `max_iters + 16` on keep-4); append the measured
  fourth-window sentence (same content as e6-drt,
  negotiation-side framing: whether the bound is still
  negotiating or exhausted — the K5 efficiency ratio is the
  negotiation metric).

## `docs/status.md`

- Header "Last updated" line per convention (ticket slug,
  version, one-line outcome).
- E6 row: update the s4 residual figures **only if** the
  shipped posture's numbers moved (keep-4); on revert the
  v0.18.12 figures stand — record the measurement conclusion
  in the header line instead. Keep edits minimal; the row is
  already long.

## Committed `.log` extracts

Per the established convention — trimmed leg output including
the census sections, named for this ticket:

- `tests/designs/gcd/gcd.drt.blocker-ext-w4.s4.log`
- `tests/designs/gcd/gcd.drt.blocker-ext-w4.default.log`
- `tests/designs/picorv32/picorv32.drt.blocker-ext-w4.s4.log`
- `tests/designs/picorv32/picorv32.drt.blocker-ext-w4.default-steer.log`

Include the `WE|`/`WB|`/`WX|` sections and the
`route_ms=`/`route_digest=`/`def=…xxh3=` lines; trim
per-pin probe dumps as prior extracts do. `.pre.log`/`.def`
baselines stay uncommitted in the main checkout's `runs/`
dir (precedent: `runs/drt-blocker-ext-w3/*.pre.*`).

## Version

`Cargo.toml` `[workspace.package]` 0.18.12 → **0.18.13**
(patch) in the last code-carrying commit **iff** the shipped
diff touches code (keep-4 constant, an `OccMode::Disabled`
digest re-pin, or a fixture strengthening). A pure revert
leaves routing code identical to v0.18.12 — then no bump;
state that in the commit message per AGENTS §5 (bumps ride
functional change).
