# sta-spef-strict — api / code shape

All changes in `crates/grus-eda-core/src/sta/analysis.rs` unless
noted. Public API unchanged; everything `pub(crate)` or private.
Line numbers are post-v0.17.6 (~17 076 lines).

## 0. Step-1 probe (temporary — not committed)

`#[cfg(test)]` dump or `GRUS_STA_DEBUG`-gated prints, per
`probe.md` §B:

- In `collect_endpoints`'s check loop (~L8690–8773), behind the env
  gate, print per `ArrivalEvent` at the probe pins: `origin`, seed
  name (resolve via `port_seeds`/`launch_seeds`/`latch_seeds`
  ordinals — `origin` is the dense seed ordinal from
  `eval_seed_events`), `pol`, all twelve corner fields, and the
  `min_pick`/`max_pick` `(arr, req, slack)` plus the `(d, g)` bits
  `eval_setup`/the hold loop actually tried.
- In `prepare_sta` after `propagate_clock` (~L3173–3178), dump
  `clk_state`/`unified_slew`/`clock_parity` at the probe pin list.
- Run `latch_parasitic` zero-wire + SPEF via the existing
  `sta_edge_run`/`run_sta_detail` path in a scratch test; harvest
  output into `docs/results.md` probe entry (measurements are
  committed as text, code is not).

## 1. Workstream B — sequential gate on `min_pulse_width` (land first)

`build_graph` arc dispatch (~L1631–1637):

```rust
TimingType::MinPulseWidth => {
    if lib_cell.is_sequential || lib_cell.is_latch {
        graph.pulse_width_checks.push(PulseWidthCheck { pin: dst, lib_arc });
    } else {
        *skipped
            .recognized_check_arcs
            .entry("MinPulseWidth".to_string())
            .or_default() += 1;
    }
}
```

`lib_cell` is already in scope (used at L1608/L1615). Verify
`arcs_skipped()` accounting stays exact — the deferred count moves
from the retain-drop site to construction for ICG cells; total
recognized+skipped must be unchanged. `pulse_row_count` (~L7765)
and the retain (~L1840) need no edit.

## 2. Workstream A — launch pairing (shape depends on probe)

### 2a. If parity realign confirmed (`c0 = 1`, `en` event present)

Port seeds in `eval_seed_events` (~L3663–3668):

```rust
par_max: 3,   // both launch-edge parities — was u8::from(arr_max.is_finite())
par_min: 3,   // was 0 (→ parity-0 fallback)
```

Rationale to encode in the comment: an input port's arrival is
anchored by `set_input_delay`, not by a clocked launch; OpenSTA
pairs it against every capture-edge parity and keeps the worst
slack (observed: `en` path at `u_lb3/D` scored unshifted while the
parity-0 fallback shifted it a full period). `dom_*`/`crpr_*`
unchanged — the domain mask is already real.

`par_max` change is the risky half: it adds setup-side `(d,g)`
candidates too. Land `par_min = 3` first, measure; only extend to
`par_max` if a max-side residual shows the same signature
(`max_arr`/`max_req` off by ~period on port-launched endpoints).

Borrow-born events (~L4029–4033, `par_min: 0`, `dom_min: 0`):
their launch is the latch's own clock edge — definite parity.
Candidate: `par_min = 1 << open_par` mirroring the `par_max` the
borrow arm already sets, or `3` if the probe shows OpenSTA treats
them ambiguously. Decide from the dump; do not guess.

### 2b. If an event field diverges

Fix at the producing site named by the dump:

- `arrival_min` wrong → propagation leg (`eval_pin` arc/net event
  shift, ~L3846–3888 / net stage) or the port seed's `per_pol`
  corner (check `eval_seed_state` parity ~L3282–3335 for the
  matching scalar merge).
- `slew_min`/`slew_max` wrong → same propagation sites; slew feeds
  `early_time`/`late_time` constraint lookups.
- `crpr_min`/`dom_min` wrong → seed masks or the mask-inheritance
  rule in event propagation (masks copy verbatim today — verify
  the scalar `PinTimingState` merge at the same pins agrees).
- Event absent → `merge_event` keep-set/ranked fill (~L285+) or
  `EVENT_CAP`; census first (`borrow_cone_census*` tests).

## 3. Workstream C — gated-clock propagated state

No code shape until the probe localizes (ICG arc vs `gclk_net`
wire vs sink slew). Candidate sites, in likely order:

- `propagate_clock` arc leg (~L2440–2498): the `CLK→GCLK` /
  `GATE→GCLK` legs of `dlclkp` — delay/slew table selection,
  `arc_legs` polarity filtering, `unified_slew` input.
- `sink_state_with_wire` / `wire_delays_per_net` for `gclk_net`:
  per-pin SPEF wire delay, `is_port` branch, net cap load.
- `propagate_slew` merge at `u_icg/GCLK` (enable arc dominating
  output slew) — affects `unified_slew` → delay lookups AND the
  `state[pin].slew_max` that `eval_pulse_width_checks` reads for
  `required_ns`.
- `eval_pulse_width_checks` slew source (~L7844): if OpenSTA's
  required uses a different slew corner than `slew_max[open]`, the
  fix is here — but the vertex-slew match (§A.3) says our *value*
  is wrong, not the accessor, so this is last.

## 4. Version + lint

`Cargo.toml` `[workspace.package]` patch bump in the first
functional commit (AGENTS.md §5); `Cargo.lock` regenerated. Clippy
`-D warnings` clean; no new dependencies expected.

## Non-goals

- No changes to `reference.json`/`reference.pinned.json` content
  (re-pin only via `generate_pinned.sh` after fixes, residual
  fields named).
- No `LibDb` schema change (no `clock_gating_integrated_cell`
  parse) — sequential test covers the observable rule.
- No event-table changes outside the borrow cone; no new report
  fields.
- The Step-1 probe instrumentation is not committed.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `Cargo.toml`, `Cargo.lock` (version bump)
- `docs/results.md`, `docs/e3-sta.md`, `docs/status.md`
- `tests/designs/sta_edge/latch_parasitic/` (re-pin outputs only)
- `kurena/tasks/sta-spef-strict/design/`
