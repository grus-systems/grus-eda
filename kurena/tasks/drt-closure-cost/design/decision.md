# decision — posture rule (pre-registered)

Two independent questions; both answered in `docs/results.md` and
the close-out summary with the leg numbers.

## Q1 — the closure fix itself

| outcome | posture |
|---|---|
| Output-invariant speedup lands (digests + censuses identical on every leg) | **ships unconditionally** — no knob, no opt-in; it helps OFF too (`cpuregs[5][7]`'s 79 s is the same disease). Default behavior changes only in wall time. |
| Route-affecting variant is the only effective fix | **opt-in `MazeConfig` knob + CLI flag**, default = current behavior; ships only with same-session A/B (leg CB becomes mandatory) and the census delta named. |
| No bounded fix found inside the closure/attach path | **negative** — document the named residual (which `cl_*` counters dominate, which nets), steer stays opt-in, closure cost recorded in `docs/status.md` as a known gap. |

An output-invariant fix that *also* needs a knob for A/B purposes
(diagnostic toggle) keeps the knob default-off and out of the
shipped path.

## Q2 — `wave_steer` default (only if Q1 lands a fix)

Gate, all required:

1. **CS/CO `route_ms` ratio ≤ 1.5×** (same-session, sequential
   legs, `measurement.md` §gating).
2. **Steered census delta = 0**: unrouted stays 1,814, digest
   `0x8d2f2d7cd8944174` (output-invariant fix) — or every delta
   named and justified.
3. **gcd parity**: `0x9e55ce1b47630d34` / 199 routed / 70
   unrouted on leg CG; `GCD_ROUTE_DIGEST` OFF pins hold.
4. **OFF byte-identical**: leg CO digest `0x1fd7693db8b786c4` /
   2,137 unrouted; `OccMode::Disabled` digest pins in the
   non-ignored suite.

- All green → `--wave-steer` default-on is *eligible*; the actual
  flip is a separate posture line in `docs/status.md` (this
  ticket's decision doc recommends, the merge commit decides).
- Ratio improved but >1.5× → steer stays **opt-in**; the closure
  fix still ships per Q1 (it is independently valuable — OFF
  closure drops too).
- Ratio ≥ prior 5.10× or census drift unexplained → **negative**
  for default-on; fix evaluated on its own OFF-merit.

## Outcome (legs IA/IC/CG/CS/CO, 2026-12-03)

| gate row | result |
|---|---|
| CS/CO `route_ms` ratio | **1.092×** (1,140,737 / 1,044,867) ≤ 1.5× — was 5.10× |
| steered census delta | **0** — 1,814 unrouted, digest `0x8d2f2d7cd8944174` identical to BP |
| gcd parity (CG) | `0x9e55ce1b47630d34` / 199 / 70 — identical to IA |
| OFF byte-identical (CO) | `0x1fd7693db8b786c4` / 2,137 — identical to IC/BO; `cl_fills`=46,171 identical pre/post fix |

**Q1: output-invariant speedup landed → ships unconditionally.**
`LayerPieces` candidate frontier is wall-only: digests and every
deterministic counter reproduce on gcd and picorv32, both arms.
Iter-8 closure: gcd 156.66 s → 0.67 s; picorv32 steered
3,420.7 s → 9.02 s; picorv32 OFF 106.7 s → 1.01 s.

**Q2: all four gate rows green → `wave_steer` default-on is
ELIGIBLE.** Recommendation: flip the default to the bounded
`RelativeMin` variant in the merge commit; `--steer-surcharge
absolute` keeps the unbounded reproduction path. `route_ms`
carries the standing same-session contention caveat, but 1.09×
is far inside the bound and every deterministic count is
identical.

## What is NOT decided here

- Whether `RelativeMin` vs other `SteerSurcharge` variants matter
  post-fix — out of scope; recorded as follow-up if the residual
  is steer-mechanism, not closure-cost.
- `GRUS_DRT_HARD_PROBE` stays a measurement artifact — never a
  shipped path.
