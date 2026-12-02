# measurement — leg plan and metrics

All legs: `cargo test --release -p grus-eda-core --test drt --
--ignored <filters>` with `GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1`,
`--test-threads` default (the `OnceLock` legs share one route per
process — census and probe filters for a leg MUST share one
invocation or the route executes twice, ~2× wall).

Filtered logs commit to
`tests/designs/<design>/<design>.drt.closure-cost.<leg>.log`
(gitignored `runs/` keeps raw); each completed leg gets a dated
`docs/results.md` entry **in the same commit as its log** — driver
timeouts must never lose finished work.

Machine context recorded verbatim per `docs/results.md`
convention. Wall times are contended if legs overlap — attribution
legs may overlap (counts are contention-immune); the gating A/B
legs run sequentially.

## Attribution legs (instrumented build, pre-fix)

**Leg IA — gcd steered** (~2–3 min): filters
`test_maze_census_steer_gcd test_unrouted_probe_gcd_steer` →
`gcd.drt.closure-cost.ia.log`. Reproduces the
`dpath.a_lt_b$in1[12]` 108 s closure cheaply; validates that the
new counters show the same disease shape as picorv32 before the
expensive leg is trusted. Digest must stay `0x9e55ce1b47630d34`.

**Leg IB — picorv32 steered** (~70–80 min, detached, kill at 3 h):
filters `test_maze_census_steer_picorv32
test_unrouted_probe_picorv32_steer` →
`picorv32.drt.closure-cost.ib.log`. THE attribution leg —
`cl_*`/`cl_void_*`/`cand_evals` counters on the exact nets already
named (`cpuregs[16][14]`, `cpuregs[5][7]`). Digest must stay
`0x8d2f2d7cd8944174`, unrouted 1,814 — instrumentation is
output-invariant by construction; a mismatch means a plumbing bug,
stop and fix before proceeding.

**Leg IC — picorv32 OFF** (~15 min): filters
`test_maze_census_picorv32 test_unrouted_probe_picorv32` →
`picorv32.drt.closure-cost.ic.log`. OFF attribution baseline —
shows whether `cpuregs[5][7]`'s 79 s is the same counter shape
(expected: yes) and gives per-call OFF numbers for the
"vs OFF" acceptance row. Digest `0x1fd7693db8b786c4`,
unrouted 2,137. May overlap IB (counts immune; wall not gated).

IA+IB+IC feed `options.md` §decision-matrix → one fix is chosen
and recorded in `docs/results.md` before implementation.

## Gating legs (fix build, sequential)

**Leg CS — picorv32 steered + fix** (same filters as IB):
`picorv32.drt.closure-cost.cs.log`. The money leg. Expected if the
fix works: `route_ms` ≪ 4,180,557, `closure=` collapses toward the
OFF share, digest `0x8d2f2d7cd8944174` + unrouted 1,814 **iff**
the fix is output-invariant (a route-affecting opt-in variant
records its own digest/census and is judged in `decision.md`).

**Leg CO — picorv32 OFF + fix build** (same filters as IC):
`picorv32.drt.closure-cost.co.log`. Same-session denominator +
byte-identical proof: digest `0x1fd7693db8b786c4`, unrouted 2,137,
and `GCD_OCC_OFF`-style `OccMode::Disabled` coverage stays on the
non-ignored suite. **CS and CO run back-to-back in one session** —
the BP/BO analogue is CS/CO `route_ms`.

**Leg CG — gcd steered + fix** (same filters as IA):
`gcd.drt.closure-cost.cg.log`. Smoke: green asserts + digest
`0x9e55ce1b47630d34` parity check FIRST — a mismatch stops the
card before any picorv32 leg (prior-card rule). Expect
`route_ms` ≪ 110,407 if the gcd pathology is fixed.

**Leg CB — optional steered baseline on the fix build**: only if
the fix ships behind a knob (knob-off leg isolates fix effect
from build/session noise) or if CS/CO lands near a decision
boundary and a same-build pre-fix steered denominator is wanted.
~70 min — skip unless needed; IB already provides the pre-fix
counter baseline and BP provides the pre-fix wall baseline.

## Metrics per leg

From `drt: phases`/`drt: hard done`/`drt: hard top`/census lines:

- `route_ms` (leg wall, `RoutedLeg.route_ms`), `route=`/`closure=`/
  `attach=`/`wave=`/`extract=`/`geom=` phase sums per iteration
- `closure_calls`, `paint_calls`, and the new `cl_*` block
- unrouted census (`routed=`/`unrouted=`/`digest=`), peak RSS
  (`GRUS_DRT_MEM=1` `drt: mem` lines)
- `cl_rejects`/`cl_fills`/`cl_fix_rounds`/`cl_void_*` per
  `drt: hard top` row — the per-net attribution table

## Thresholds (pre-registered, see `decision.md`)

- Output-invariant fix: every leg digest + unrouted census must
  equal its recorded value — any drift is a bug, not a trade.
- Gating ratio: CS/CO `route_ms` vs ≤1.5×.
- Census: steered unrouted must stay 1,814 (or the delta is
  named and justified).
- Kill bounds: IB/CS detached, kill at 3 h wall with last
  cumulative counters + `sample` windows recorded (leg-C
  precedent); a killed leg is reported as partial, never silent.

## Files

- `tests/designs/gcd/gcd.drt.closure-cost.*.log` — leg extracts
- `tests/designs/picorv32/picorv32.drt.closure-cost.*.log` — leg
  extracts
- `docs/results.md` — dated entry per completed leg
