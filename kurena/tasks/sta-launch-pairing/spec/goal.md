# sta-launch-pairing: fix min/hold-side launch event selection

Follow-up to `sta-spef-strict` workstream A — the last named
residual on `tests/designs/sta_edge/latch_parasitic/`. After the
coupling-cap fix (v0.18.2), strict residual is **19 fields in
BOTH zero_wire and spef modes** — the same launch-pairing family:
`par_min`/`dom_min` fallback picks a different launch event than
OpenSTA's per-path scoring (e.g. `u_lb3/D.min` — golden's
1.135458 ns arrival is the `origin=0` event; our
`par_min=0 → parity-0` fallback realigns by a full period), plus
same-polarity slack ties. Affects min-side arr/req/slack/slew on
latch-D rows, `wns_min`/`tns_min`, `hold_violations`.

The analysis is already done:
`kurena/tasks/sta-spef-strict/design/{mechanism.md §A,
probe.md,steps.md}` derive OpenSTA's observable per-path
scoring rule (GPL source must NOT be read — AGENTS.md §3) and
enumerate three candidate mechanisms for the `u_lb3/D` loss
(parity realign / event-field divergence / missing-wrong-origin
event) with a probe to decide between them, plus the fix shape
for each (`par_min = 3` both-parity candidates is the leading
candidate — it can only add `(d,g)` candidates so min slack can
only decrease).

## Scope

1. **Run the probe first** (`design/probe.md` / `steps.md` Step
   1): dump the `u_lb3/D` min-side event state and determine which
   candidate mechanism fires. Record the finding in
   `docs/results.md`.
2. Implement the fix shape the probe selects. If parity: port
   seeds carry both launch parities (`par_min = 3`, evaluate
   `par_max` separately); borrow-born events per the design's
   rule. If event-field or missing-event: fix the named
   propagation/seed/keep-set divergence.
3. Measure: `*_pinned` strict tests in both modes — report field
   counts before/after (baseline 19/19), per-endpoint movement,
   eval cost. Gate: full `sta_edge/*` + design-golden diff — any
   endpoint where OpenSTA does not try both parities would newly
   diverge, so regression surface is real.

## Hard constraints

- OpenSTA GPL: no source reading; rule derivation from golden
  outputs only.
- Goldens (`reference*.json`) never hand-edited.
- If a residual remains it must be a *different* named cause with
  evidence.
- Determinism preserved; `cargo test --workspace --profile
  verify` + clippy `-D warnings`.
