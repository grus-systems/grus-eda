# n7-model-semantics: identify which activity-model element carries the picorv32 comb-feed overshoot

`n7-cyclic-convergence` (merged, measurement-only) attributed the
picorv32 `inst_feed_total_w` +17.4 % overshoot (shipped 512-sweep
cap; estimated ~+37 % at the iterated map's fixed point) to
**model semantics inside the iterated map**, not iteration. It
named three candidate mechanisms in suspicion order and recorded
that power outputs alone cannot discriminate them — no per-pin
OpenSTA *activity* golden exists (per-instance *power* does:
`*.irdrop.inst_power.components.tsv`).

The candidates (`docs/results.md` 2026-12-08 entry,
`docs/status.md` N7 residual):

- **(a) seq-copy clip ratchet** — `eff_toggles.min(seq_clip_eff)`
  on sequential copies (`activity.rs` ~L549) clipping densities
  that then propagate around the 6,061-node seq-feedback SCC.
- **(b) comb prob/sensitivity map** — `bool_expr::prob` /
  `sensitivity` over independent inputs may over-count
  reconvergent activity inside the SCC (Combinational group feed
  is +44.7 % vs OpenSTA; Sequential only +5.9 %).
- **(c) unknown-supplies-`{0,0}` rule** — inputs with no
  resolved activity are zeroed; OpenSTA may resolve some of them
  differently.
- Also untested: **O-jacobi** update order (the conditional leg
  whose trigger did not fire in run #131).

## Phase A — discriminating legs (required first)

Re Produce the n7-cyclic-convergence instrumentation approach
(ephemeral patch, `/tmp` artifacts, `GRUS_CYCLIC_*` env knobs,
two-process `cmp` determinism per leg). For each candidate, run
bounded **model-variant legs** on picorv32 — each variant changes
exactly one model element, everything else shipped:

1. **A-clip**: disable or relax the seq-copy `min(d_D, f_clk)`
   clip (e.g. no clip, or clip at a much larger bound) — measure
   `inst_feed_total_w`, `s` vs the same 2.50252e-3 W gap,
   `cyclic_unconverged`, per-group feed split.
2. **A-unknown**: change the unknown-supplies-`{0,0}` rule for the
   identifiable subset (e.g. treat unresolved inputs as a small
   nonzero activity, or propagate the don't-care contribution
   differently) — measure the same metrics. If the affected
   input set is empty/small on picorv32, record that and skip.
3. **A-jacobi**: run the deferred O-jacobi leg (trigger was
   unmet last ticket; run it now as a pure measurement).
4. **A-comb** (only if a–c leave the gap unexplained): the comb
   map is the suspected carrier (+44.7 % group feed). A bounded
   probe — e.g. measure the SCC-internal reconvergence factor
   directly, or an independence-assumption relaxation on a
   sampled subcone — to test whether reconvergent paths are
   double-counted. Keep this read-only/measurement; do not
   redesign the Boolean activity algebra in this ticket.

Each leg reports: `inst_feed_total_w`, `s`, group feed
(Combinational/Sequential/Clock vs OpenSTA), `cyclic_unconverged`,
wall time. Legs that diverge or corrupt determinism are recorded
as failed, not verdicted.

### Verdict gate (pre-register in design doc before legs)

- **element-named**: ≥1 variant moves `inst_feed_total_w`
  toward OpenSTA with `s ≥ 0.20` *and* the move is attributable
  to that element (not a generic iterate shift — check the
  fixed-point direction, e.g. does the variant's S8192 still
  climb past OpenSTA?).
- **model-mismatch-deepened**: no variant reaches `s ≥ 0.20` →
  sharpen the residual: which element survives as the carrier,
  what measurement (e.g. a per-instance OpenSTA activity probe
  fixture) would discriminate next.
- gcd control must stay `cmp`-clean / +0.5 %-class on every leg
  that could plausibly ship.

## Phase B — bounded fix (conditional)

Only on `element-named`: ship the single best variant as a
bounded model change. Constraints: picorv32 `inst_feed_total_w`
must move toward 1.439582e-2 W by a real margin; gcd
`inst_feed_total_w` delta +0.5 % must not regress; E8
`irdrop.rs` gate green on both designs; golden re-pins with
prove-red; version bump per repo rules (output changes).

## Measurement

- Primary: picorv32 `power --json` `inst_feed_total_w` vs
  OpenSTA 1.439582e-2 W; group-feed split; `cyclic_unconverged`.
- gcd `power --json` control (34-sweep convergence,
  `cyclic_unconverged=0`).
- Determinism: two-process `cmp` on every `power --json`.
- Runtime: cyclic phase was ~1.1 s debug post-v0.18.4 — model
  variants must not regress it materially; record wall per leg.

## Hard constraints

- OpenSTA is GPL — **no source reading**; golden outputs and
  published descriptions only.
- All Phase-A instrumentation is ephemeral (`/tmp` patch,
  reverted before commit) unless a leg is selected for Phase B.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green; golden changes carry prove-red.
- Determinism: identical JSON across 2 processes.
- Version bump iff shipped output changes (same commit).

## Files

- `crates/grus-eda-core/src/activity.rs`, `power.rs` (Phase B
  only; Phase A instrumentation is ephemeral)
- `crates/grus-eda-core/tests/` (goldens if Phase B lands)
- `docs/results.md`, `docs/status.md` (attribution record)
- `Cargo.toml` if version bump applies
- `kurena/tasks/n7-model-semantics/design/` (decision doc with
  the pre-registered verdict gate and per-leg `s` table)
