# n7-cyclic-iterate: does OpenSTA's per-pin activity sit on our iterate trajectory?

`n7-activity-golden` (merged) landed rubric **H3**: the
ours-vs-OpenSTA per-pin divergence on picorv32 tracks the
sweep-cap-unconverged set — still-moving pins skew upward
(in-SCC median +0.85 log10 `r_d`, seq +1.00, 19/32 diverged)
while every converged pin sits at parity. The named next
ticket is iteration/fixed-point work on the cyclic activity
map.

The catch that makes this non-trivial: `n7-cyclic-convergence`
measured our iterated map's *fixed point* at ~**+37 %** over
OpenSTA (S8192 `s` = −1.05, tail ratio 0.99983/sweep — the
iterate is still rising at cap 8192). So "converge faster" is
not obviously the answer: if our trajectory simply climbs past
OpenSTA's value toward a higher fixed point, faster convergence
makes the overshoot *worse*, not better.

## The question

For each golden pin, what does our `{prob_one, eff_toggles}`
trajectory look like across sweep checkpoints, and **where does
OpenSTA's golden value sit relative to it**?

- If OpenSTA's value lies *on* our trajectory at some sweep k
  (our iterate passes through it on the way up), then OpenSTA's
  effective result corresponds to a truncation/ordering point —
  the gap is an iteration-semantics difference, and the fix is
  matching that semantics (bounded iteration count, update
  order, or cycle handling), not the map.
- If our trajectory asymptotes strictly above OpenSTA's value
  (OpenSTA's value is never on it), the iterated map's fixed
  point genuinely differs inside the SCC — back to a
  model-semantics residual, now localized per-pin by the golden.
- Mixed patterns (some pins on-trajectory, some off) are
  recorded per-pin — the SCC is heterogeneous.

## Phase A — trajectory census (required first)

1. **Checkpoint dumps.** Extend the ephemeral
   `GRUS_MODEL_DUMP`/`GRUS_CYCLIC_*` instrumentation (same
   pattern as runs #131–#133, reverted before commit) to emit
   per-candidate `{prob_one, eff_toggles}` at sweep
   checkpoints — e.g. every 32 or 64 sweeps through 512, plus
   extended caps (1024/2048) for the still-moving set. Keep it
   bounded: the 48 golden pins plus their in_set ancestors are
   the required coverage; a wider dump is fine if cheap.
2. **Trajectory table.** For each of the 48 golden pins
   (joined via `picorv32.activity.ours.tsv` /
   `picorv32.activity.reference.json`), record density and
   `prob_one` at each checkpoint vs OpenSTA's golden density /
   `P(1)` — the per-pin `r_d(k)` and `ΔP(k)` curves.
3. **Classification.** Per pin: `on-trajectory` (some checkpoint
   lands within a pre-registered band of OpenSTA's value, e.g.
   `r_d ∈ [0.67, 1.5]`), `asymptote-above`, `asymptote-below`,
   `non-monotone`. Pre-register the band and classification
   rules in the design doc before looking at data.
4. **SCC-level rollup.** Aggregate: what fraction of the
   still-moving divergence is on-trajectory vs fixed-point-gap;
   does the answer differ comb vs seq, rho_pos vs rho_zero.

## Phase B — bounded fix (conditional)

Only if Phase A names an iteration-semantics cause with a
concrete mechanism (e.g. "OpenSTA-equivalent answer = our
iterate at ~k sweeps under order X" or "a specific cycle-breaking
rule reproduces the golden"). Candidates to evaluate, bounded:

- effective-iteration matching (if OpenSTA's semantics correspond
  to a specific sweep count or convergence criterion);
- update-order variants already instrumented (O-seqfirst /
  O-netid / O-jacobi) re-measured *per-pin against the golden*
  rather than by aggregate `s` — the golden is a sharper
  discriminator than the total;
- cycle-handling variants (e.g. seq-copy clip timing, back-edge
  treatment) if the trajectory data points there.

Phase B ships at most one bounded change, gated on: picorv32
`inst_feed_total_w` moves toward 1.439582e-2 W, gcd control
stays `cmp`-clean / +0.5 %-class, E8 `irdrop.rs` gate green,
golden re-pins with prove-red, determinism `cmp`-clean.

If Phase A lands `asymptote-above` dominant (fixed-point gap,
not iteration), the ticket is measurement-only: sharpen the
residual to name the SCC-internal map element the trajectories
implicate, and record the per-pin golden as the standing
discriminator for any future model ticket.

## Measurement

- Primary: per-pin `r_d(k)`/`ΔP(k)` trajectory table for the 48
  golden pins; stratum aggregates.
- picorv32 `power --json` `inst_feed_total_w` before/after any
  Phase-B change; `cyclic_unconverged` count.
- gcd control on every shippable-candidate leg.
- Determinism: two-process `cmp` on every emitted JSON/dump.
- Runtime: cyclic phase ~1.1 s debug post-v0.18.4 — checkpoint
  dumps add overhead; record wall per leg, keep total bounded.

## Hard constraints

- OpenSTA is GPL — golden outputs and published descriptions
  only, no source reading.
- Phase-A instrumentation ephemeral (`/tmp` patch, reverted
  before commit) unless a Phase-B change ships.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green; golden changes carry prove-red.
- Version bump iff shipped output changes (same commit).

## Files

- `crates/grus-eda-core/src/activity.rs` (Phase B only;
  Phase A instrumentation ephemeral)
- `crates/grus-eda-core/tests/` (goldens if Phase B lands)
- `docs/results.md` — trajectory table + classification +
  verdict-of-record
- `docs/status.md` — N7 residual updated
- `kurena/tasks/n7-cyclic-iterate/design/` — pre-registered
  bands, classification rules, per-pin trajectory data
