# drt-wave-steer-bounded: bounded-cost wave steering (§3.4 follow-up)

`drt-wave-steer` proved the mechanism works — picorv32 unrouted
−15.1 % (2,137→1,814), `neg_attach_stub` 1,539→1,077 probe pins —
but shipped **opt-in** at 2.89× `route_ms`. The cost is structural,
not price-proportional: the hard iteration's all-
`ATTACH_BLOCK_PRICE` frontier forces full-graph settles per wave
round (two giant nets ≈91 min of a 163 min leg; `net[4958]` alone
4,318.9 s on 1,853 nodes — cost follows frontier dynamics, not
graph size). The gcd `attach_block_price` sweep {4096…1048576}
was flat — the blocked set is price-invariant.

`docs/e6-negotiation.md` §3.4 names the follow-up: a
**bounded-surcharge or windowed-steering variant**. This ticket
implements one (or both, measured) and decides the posture with
data.

## Scope

1. **Design first** (`kurena/tasks/drt-wave-steer-bounded/design/`):
   pick the bounding mechanism. Candidates the design must
evaluate (not necessarily all implement):
   - *Bounded surcharge*: cap the `attach_w` term's contribution
     to the wave key (e.g. saturating add, quantized tiers, or a
     hard ceiling below `ATTACH_BLOCK_PRICE`) so contested
     corridors cost bounded extra, not unbounded frontier floods.
   - *Windowed steering*: apply the offer surcharge only inside a
     spatial/graph window around the pin's attachable region —
     the wave still reaches far attach nodes, it just does not pay
     offer prices everywhere.
   - *Iteration scoping*: the flood lives in the hard iteration'
     all-blocked frontier — evaluate steering only soft iters, or
     a reduced-price hard-iter variant, if the design shows the
     benefit survives without the hard-iter cost.
   Record why the chosen variant bounds the *structural* cost
   (frontier size / settle count), not just the price level.
2. **Implement** per design. `extend_once` / `attach_offer` /
   `NetAdj` are the change sites; `MazeConfig` gains the knob(s)
   with `wave_steer=false`-equivalent defaults. Determinism,
   `test_net_graph_rebuild_identity`, and the rayon contracts
   must hold.
3. **Measure honestly** on gcd + picorv32, same-session A/B:
   unrouted census, `route_ms` (the gating metric — the ≤1.5×
   default-on bound from `drt-wave-steer-picorv32` stands),
   `iter_prov`/`iter_progress` tails, peak RSS, `drt::probe`
   negotiation-share delta. **Long legs: commit each completed
   leg's artifacts (census, logs, results.md entries)
   incrementally** — driver timeouts must never lose finished
   work (precedent: three rejected cards on this exact failure).
4. **Posture decision** in the design/decision doc: default-on /
   opt-in / negative, with the numbers. Default stays off unless
   the bounded variant meets the cost bound AND keeps the census
   benefit.

## Hard constraints

- `wave_steer=false` and `OccMode::Disabled` routes stay
  byte-identical (digest pins hold).
- Snapshot reads only inside the wave; fixed-order tie-breaks.
- No default flip without same-session measured evidence.

## Files

- `crates/grus-eda-core/src/drt/maze.rs`, `crates/grus-eda-core/src/drt/probe.rs`,
  `crates/grus-eda/src/main.rs` (knobs)
- `crates/grus-eda-core/tests/drt.rs` (pins for the new variant)
- `docs/e6-negotiation.md` §3.4, `docs/e6-drt.md`, `docs/results.md`,
  `docs/status.md`
- `kurena/tasks/drt-wave-steer-bounded/` design + measurement docs
