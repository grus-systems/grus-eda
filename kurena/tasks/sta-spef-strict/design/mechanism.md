# sta-spef-strict — mechanism

Three workstreams. A and C are gated on the Step-1 probe
(`probe.md` §B); B is fully determined by observable evidence.

## A. Min/hold launch pairing

### What OpenSTA does (observable)

Every `(startpoint, data-transition)` path is scored independently
against the capture clock lattice; the endpoint row reports the
minimum slack. Required times are identical across launches sharing
a capture edge (u_lb3/D paths 1–2: req 0.613834). Arrivals in the
report are the path's own data arrivals — no period realignment is
visible in `data_arrival_time`. `clk_skew` shows the launch/capture
clock-pin skew differs per startpoint (−0.725281 port vs −0.300000
latch at u_lb3/D) — OpenSTA pairs each launch with the capture edge
that minimizes slack for that path.

### What we do

`ArrivalEvent` carries per-launch `(par_*, dom_*, crpr_*)` masks
through the borrow cone; `score_view` iterates the `(d, g)` bit
pairs they name. Degenerate masks fall back:

- `par_min == 0` → `min_mask = 1` → only launch-edge parity `g = 0`
  is tried (`analysis.rs` ~L8549).
- `dom_min == 0` → `dom_bit(cap)` (capture domain).
- Port seeds are born with `par_min = 0`, `par_max = 1`,
  `dom_* = seed.dom[*]` (`eval_seed_events` ~L3663–3668);
  borrow-born events are born `par_min = 0`, `dom_min = 0`
  (~L4029–4033).
- The min-side realign adds a full period to `arrival_min` when
  `cap_clk.edge_offset(c0) > cap_clk.edge_offset(g)` (~L8618), where
  `c0 = edge_parity(clk_pin, check.edge)` is the capture pin's first
  check-edge parity.

### Candidate mechanisms for the `u_lb3/D` loss (probe decides)

1. **Parity realign (spec's hypothesis).** Fires only if
   `edge_offset(c0) > edge_offset(0) = 0`, i.e. `c0 = 1`. Requires
   the first `RISE` arrival at `u_lb3/GATE_N` to carry clock-edge
   parity 1 (an odd number of inversions on the `clk → u_icg →
   gclk_net` path, or a parity-walk divergence). Counter-evidence:
   `u_la0/GATE_N` sits on the same net with the same check edge and
   its port-launched winner matched *unshifted* — either `c0 = 0`
   there (per-pin `clock_parity` fallback split between
   `clk_parity`/`ideal_par` could produce it) or the realign is not
   the cause at all.
2. **Event-field divergence.** The `en` event exists (census showed
   no cap pruning) but its `arrival_min`, `slew_min` (→ `early_time`
   → `req`), `crpr_min` (→ `credit_for`), or `dom_min` differs from
   OpenSTA's path state — e.g. slew through `u_x40`/`u_x39` or a
   mask that routes it into the cross-domain `hold_edge_pair`
   branch.
3. **Missing/wrong-origin event.** `merge_event` keep-set or the
   net/arc propagation dropped or merged the `en` origin.

### Fix shape (chosen after probe)

- If parity: port seeds carry **both** launch parities —
  `par_min = 3` (and evaluate `par_max = 3` separately). The `(d,g)`
  loop then tries both realignments and keeps the worst slack,
  which is exactly OpenSTA's per-path min semantics. Borrow-born
  events get the same treatment or the latch's `open_par` —
  decided by whether their launch edge is definite.
- If event-field: fix the propagation/seed field that diverges
  (named by the dump), scoped to the borrow cone.
- If missing: fix `merge_event`/keep-set for the observed prune.

Regression surface: `par_min = 3` only *adds* `(d,g)` candidates;
min slack can only decrease. Any endpoint where OpenSTA does not
actually try both parities would newly diverge — the full
`sta_edge/*` + design-golden diff after the change is the gate.

## B. `pulse_width` row count — determined

OpenSTA reports pulse checks only on sequential cells. Liberty
census: the only non-sequential cells carrying `min_pulse_width`
arcs are the six `clock_gating_integrated_cell` cells; all 63
sequential carriers keep their rows.

**Fix**: in `build_graph`'s arc dispatch (~L1635), emit
`PulseWidthCheck` only when `lib_cell.is_sequential ||
lib_cell.is_latch`; otherwise count the arc in
`recognized_check_arcs["MinPulseWidth"]` exactly like the
non-clock-net retain drop (~L1840–1850). `u_icg/CLK` then produces
no row in either mode → 21 rows. `pulse_row_count`, the
`pulse_width_checks` consumer seeding (~L3200, ~L3251), and
`propagate_clock` gating (~L3161) all key off the retained list, so
they need no change.

Alternative considered and rejected: parsing
`clock_gating_integrated_cell` into `LibCell` — coincides with the
sequential test on sky130_hd but costs a `LibDb` schema/serde
change; the sequential rule is observable-equivalent here and
simpler. If a future library has a non-sequential non-ICG
`min_pulse_width` carrier, revisit.

## C. SPEF gated-clock propagated state

`required_ns` and `actual_ns` both diverge only on `gclk_net` pins
and only under SPEF; `clk_trunk` pins match in both modes. The
`u_la0/D` SPEF hold-req divergence (+0.396) has the same signature
— `req` reads `clk_state.arrival_max[edge]` at the capture pin.

Region: `propagate_clock` (~L2369) walks clock arcs; slew lookups
use `unified_slew` (~L2460–2472, enable arc can dominate — by
design); sink arrivals go through `sink_state_with_wire` with
`wire_delays_per_net`; slews are overwritten by `unified_slew`
(~L3175–3178). `eval_pulse_width_checks` reads arrivals from
`clock_state` and slew from `state` (= `base_state` ← `clk_state`
for propagated consumers, ~L3201–3211).

**Probe localizes**: dump `clock_state`/`unified_slew` at
`u_icg/CLK`, `u_icg/GCLK`, `u_fa0/CLK`, `u_la1/GATE`, `u_lc0/GATE`
(both corners, both transitions) vs OpenSTA §A.2. Then:

- divergence already at `u_icg/GCLK` → the ICG arc leg
  (`CLK→GCLK`/`GATE→GCLK` delay+slew tables under SPEF load, or the
  enable-dominated `unified_slew` at `GCLK`);
- divergence only at `gclk_net` sinks → `sink_state_with_wire` /
  `wire_delays_per_net` for that net (per-pin wire delay, port-vs-
  cell `is_port` branch, SPEF cap load);
- slew wrong but arrivals right → `propagate_slew` merge at the
  ICG (enable arc dominating `GCLK` slew) or the
  `state[pin].slew_max` source for pulse `required`.

The `actual_ns` ∓0.168 skew (rise early / fall late relative to
OpenSTA, or vice versa) is the diagnostic signature: it points at a
per-transition delay asymmetry in the ICG arc or the net, not a
uniform offset.

Once `clock_state` matches OpenSTA's vertex table, `actual_ns`
follows; once `state[pin].slew_max[open]` matches the vertex slew,
`required_ns` follows (the 1-D table interpolation is already
verified exact against ref values). `u_la0/D.min_req` and the
`hold_violations` count move with the arrival fix — verify, don't
assume.
