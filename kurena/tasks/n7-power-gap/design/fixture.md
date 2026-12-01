# n7-power-gap — `mbs` fixture (landed)

`mbs` ("microbench sequential") landed under
`tests/designs/microbench/` and is the golden that pins the cyclic-cone
rules the real-design gap needed. This revision does not change the
fixture; it remains the strict guard that the follow-up edits must not
regress.

## What it pins

`mbs.def` / `mbs.sdc` (20 ns) / `mbs_p40.sdc` (40 ns) carry one
mechanism per sequential cone, measured against OpenSTA inside
`librelane:3.0.16` and committed as `mbs.activity.reference.json` +
`mbs.none.openroad.txt` via `generate_seqcone_ref.sh`:

| cone | OpenSTA result | rule pinned |
|---|---|---|
| grounded `D = a XOR Q` loop | `Q = 5.0e7/0.5 propagated` | cyclic cone resolves; `Q` density clipped at `f_clk` |
| grounded `D = a AND Q` contraction | `Q = 0/0 propagated` | converged-to-zero is `propagated`, not `unknown` |
| `D = !Q` toggle, no input | `unknown` | autonomous/non-convergent cone stays `unknown` |
| `P=0.25` tap off a resolved loop | `Q = 2.75e7/0.25 propagated` | `P_Q = P_D`; unclipped `d` verbatim |
| mutual `D = a XOR Q_other` loops | both `5.0e7/0.5 propagated` | multi-flop loop converges, clip applies |
| `Q→D` direct/buf loops, no input | `unknown` | ungrounded sequential cone → `unknown` |

`mbs_p40.sdc` pins the `f_clk` scaling of both the clip (2.5e7 at 40 ns)
and the input seed (`f_clk/10`). Combinational values on the probe were
already bit-exact vs OpenSTA (`u_xg/X = 5.5e7/0.5`, `u_xh/X =
2.75e7/0.25`), so the fixture isolates the sequential/cyclic residual.

## Golden test

`crates/grus-eda-core/src/power.rs::
 test_seqcone_activity_mbs_matches_opensta` runs `resolve_activity` for
`s_none` and `s_p40`, asserts strict per-pin `{density, prob, source}`,
`origin_counts` (`clock=1 input=1 propagated=10 unknown=6`),
`cyclic_unconverged == 0`, and `report_power` group totals vs
`power_groups` inside the microbench tolerances (~0.4 % total / ~2 %
groups). It was red before the propagation change and is green after;
it stays green through this revision because no estimator code moves.

## Non-regression contract for this follow-up

- `mb`, `mbw`, `mba` goldens must not move: the only code edit in this
  revision is inside `tests/irdrop.rs` (a gate bound), so the estimator
  outputs are bit-identical by construction. The existing tests are the
  guard; no tolerance edits are allowed.
- The fixture's deliberately absent cases stay named residuals: a
  `P ≠ 0.5` *clipped* density, `QN`/`latch` clip semantics, and multi-clock
  `f_clk` selection. Do not widen the fixture to cover them silently.
