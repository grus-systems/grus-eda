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

## What is NOT decided here

- Whether `RelativeMin` vs other `SteerSurcharge` variants matter
  post-fix — out of scope; recorded as follow-up if the residual
  is steer-mechanism, not closure-cost.
- `GRUS_DRT_HARD_PROBE` stays a measurement artifact — never a
  shipped path.
