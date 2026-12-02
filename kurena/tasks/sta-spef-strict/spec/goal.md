# sta-spef-strict: close the latch_parasitic strict residual (min/hold launch pairing + gated-clock slew)

`sta-borrow-event-prop` (v0.17.4–v0.17.6) fixed the borrow-launch
collapse and pinned the strict golden tests as `*_pinned` twins vs
`reference.pinned.json`. The remaining named residual — recorded
in `docs/results.md` (2026-12-01 entries) — is **19 zero-wire /
98 SPEF fields** on `tests/designs/sta_edge/latch_parasitic/`:

1. **min/hold-side launch pairing.** The `par_min`/`dom_min`
   fallback selects a different launch event than OpenSTA's
   per-path scoring. Concrete case: `u_lb3/D.min` — the golden's
   1.135458 ns arrival is the `origin=0` event, but our
   `par_min=0 → parity-0` fallback realigns it by a full period.
   Affects min-side arr/req/slack/slew on `u_fa*`/`u_la*`/`u_lb*`/
   `u_lc4`/`y_a`/`y_c` latch-D rows, `wns_min`/`tns_min`, and
   `hold_violations` (ours 1 vs ref 0). Same-polarity slack ties
   are also implicated.
2. **SPEF gated-clock slew divergence** (pre-existing, named in
   the v0.17.2 entry): `pulse_width` `required_ns` ~2× on the
   propagated gated clock (`u_fa*/CLK`, `u_la*/GATE*`,
   `u_lb*/GATE*` rows) and the 22-vs-21 `pulse_width` row count.

This ticket attacks both root causes and drives the strict
residual toward zero — or names precisely what remains.

## Scope

1. **Design first** (`kurena/tasks/sta-spef-strict/design/`):
   - Map OpenSTA's per-path launch selection from observable
     behavior — golden field values, per-endpoint arrival/required
     tables, the `reference.pinned.json` rows. **OpenSTA is GPL:
     its source must not be read** (AGENTS.md §3); derive the rule
     from outputs and published descriptions only.
   - Explain the `par_min`/`dom_min` fallback's divergence cases
     (full-period realignment, same-polarity ties) and specify the
     corrected selection rule.
   - For the gated-clock slew: trace where `pulse_width`
     `required_ns` doubles on propagated gated clocks in SPEF mode
     and specify the fix.
2. **Implement** per design. Change sites are the STA eval path
   (`ArrivalEvent`/`merge_event` machinery from
   `sta-borrow-event-prop`, parity/dom pairing, pulse-width check
   construction). `reference.json`/`reference.pinned.json`
   goldens are **never edited** — if our numbers move, the pinned
   expectations move only via the documented re-pin procedure.
3. **Measure**: re-run `test_sta_edge_latch_parasitic_{zero_wire,
   spef}_pinned` plus the whole `sta_edge/*` fixture suite and the
   `latchscale`/`latch_parasitic` census tests. Report field-count
   deltas per mode (19/98 baseline), per-endpoint movement, and
   eval cost. Every moved field gets a root-cause line in
   `docs/results.md`.
4. **Posture**: if a residual remains, it must be a *different*
   named cause with evidence — not the same two buckets renamed.

## Hard constraints

- No regression on any existing `sta_edge/*` fixture or the
  non-latch STA suite (gcd/picorv32/aes/ibex/jpeg goldens).
- Determinism preserved; `cargo test --workspace --profile
  verify` and clippy `-D warnings` pass.
- Golden files are emitted by OpenSTA scripts only — never
  hand-edited (AGENTS.md §2, E0 rules).
