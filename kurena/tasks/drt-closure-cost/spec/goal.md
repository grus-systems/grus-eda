# drt-closure-cost: bound the attach-closure cost on steered routes

`drt-wave-steer-bounded` (merged, v0.17.8) eliminated the wave-frontier
flood: bounded `RelativeMin` steer keeps the picorv32 route
digest-identical to the unbounded variant (unrouted 1,814, census
4,930/1,814) while cutting steered `route_ms` 9,795,082 → 4,180,557.
But the same-session OFF control (Leg BO, `route_ms`=819,537 under
light host load) puts **BP/BO = 5.10×** — still over the ≤1.5×
default-on bound, so `--wave-steer` stays opt-in.

Phase decomposition named the residual: hard-iter `route=`3,536.2 s
of which **`closure=`3,420.7 s** — `try_pin_paint` calls on the
steered route's redirected attaches. The same-session OFF leg's
closure was 79.7 s (~10 % of its route). Wave is no longer the cost
center; attach enumeration is — and it is ~43× more expensive on the
steered route.

`RoutePhases` already carries `closure` / `closure_calls` counters,
and `AttachAttemptCensus` / `AttachSkips` attribute per-pin outcomes.
This ticket profiles the closure cost, implements a bounded fix,
and re-measures the steered A/B honestly.

## Scope

1. **Attribute first** (`kurena/tasks/drt-closure-cost/design/`):
   before choosing a fix, decompose the 3,420 s. Questions the design
   must answer with numbers:
   - Call volume: `closure_calls` per iteration/net vs OFF; is the
     steered route issuing more `try_pin_paint` calls, or are calls
     individually expensive?
   - Per-call breakdown: `scan_stub` hits, `attach_verdict`,
     `probe_collisions`, candidate sort/dedup, `tried_proj`/
     `tried_arc` growth across `'outer` passes.
   - Concentration: do a few nets/pins dominate (the former flood
     nets `net[4593]`/`net[4958]`, or redirected-attach clusters)?
   - Mechanism: why does steering inflate closure — more pins
     reaching paint, deeper candidate lists, occupancy-map misses?
2. **Implement** the bounded fix the attribution supports. Candidate
   directions (evaluate, not mandatory): candidate pruning or caps
   per pin, spatial indexing / early-exit in stub scans,
   cross-pass memoization of `tried_*` verdicts, cheaper
   `probe_collisions` for large candidate sets. `MazeConfig` gains
   knobs with safe defaults; OFF-equivalent paths stay untouched.
3. **Measure honestly**, same-session A/B on picorv32 steered
   (`RelativeMin`) vs OFF, plus a gcd smoke leg: `route_ms`,
   per-phase sums (wave/closure/search), `closure_calls`,
   unrouted census, peak RSS. The gating question: does the
   steered BP/BO `route_ms` ratio move materially toward ≤1.5×, and
   at what census cost (must stay 1,814 or explain any drift)?
   **Long legs: commit each completed leg's artifacts
   (census, logs, results.md entries) incrementally** — driver
   timeouts must never lose finished work.
4. **Posture decision** in the design/decision doc: what ships
   default-on vs opt-in vs negative, with the numbers. A general
   `try_pin_paint` speedup that helps OFF too is welcome but must
   not change OFF routes — digest pins hold unless a change is
   gated and measured.

## Hard constraints

- `wave_steer=false` and `OccMode::Disabled` routes stay
  byte-identical (digest pins hold). Any route-affecting speedup
  is opt-in with same-session evidence.
- Snapshot reads only inside the wave; fixed-order tie-breaks;
  determinism + rayon contracts intact.
- `cargo test --workspace --profile verify` and clippy
  `-D warnings` pass.
