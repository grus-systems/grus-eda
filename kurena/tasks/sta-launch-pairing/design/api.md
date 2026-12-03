# sta-launch-pairing — api / code shape

All changes in `crates/grus-eda-core/src/sta/analysis.rs` unless
noted. Line numbers are post-v0.18.2 (~17 076 lines) — re-verify.
Public API unchanged; everything below is `pub(crate)`/private.
Each section is a *candidate* shape gated on the probe outcome —
land only the one(s) the probe selects.

## A. Mechanism 1 — port seeds carry both launch parities

Gated on: `c0` per-pin split confirmed AND `en` event present with
correct fields at `u_lb3/D`.

### A.1 Mask sites (all three must agree)

1. `eval_seed_events` port seeds (~L3663–3668):

   ```rust
   par_max: if arr_max.is_finite() { BOTH_PAR } else { 0 },
   par_min: BOTH_PAR,   // was 0
   ```

   where `BOTH_PAR: u8 = 0b11`. Keep the `is_finite` gate on
   `par_max` (an unreached corner has no parity). `par_min`
   becomes unconditional `0b11`? — **no**: mirror the same
   finite gate (`if arr_min.is_finite() { 0b11 } else { 0 }`) so
   an unreached min corner doesn't advertise parities it can't
   score. Decide against the `-INF/+INF` sentinel convention and
   record the choice.

2. `eval_seed_state` scalar port merge (~L3561–3562): same two
   mask arguments — scalar and event views must not diverge or
   cone/non-cone endpoints apply different pairing rules to the
   same launch.

3. `state_ports` merge in `prepare_sta` (~L3110–3111): same
   values for consistency even though only slew fields are
   consumed today — a future timing consumer must not inherit a
   stale convention.

`par_max` evaluation (goal: "evaluate separately"): same-domain
setup scoring is insensitive (the `capture_extra = P iff
edge_offset(c0) <= edge_offset(g)` rule makes `g = 0` the
conservative pick for `c0 = 1`, identical for `c0 = 0`), but
`setup_edge_pair` cross-domain pairing makes `par_max` live on
multi-clock fixtures. Land `par_min = 0b11` first; only widen
`par_max` if the regression diff shows golden agreement requires
it.

### A.2 `pair_ok` / `xdomain_defer` review (required, not optional)

`pair_ok` (~L8168) iterates `g` over set bits of the parity mask
and requires **every** `g` to pair. With `par_min = 0b11` a
port-origin event on an incommensurate multi-clock fixture could
newly fail `hold_edge_pair`/`setup_edge_pair` for `g = 1` ⇒
endpoint newly deferred as CrossDomain ⇒ report-shape regression.
Options, pick by fixture evidence:

- keep strict both-must-pair (faithful if OpenSTA pairs per-path
  and defers nothing);
- treat multi-bit port parity as "any `g` pairs" for defer
  purposes while scoring still tries both.

`latch_parasitic` is single-clock — both pair trivially; the
decision is forced by the `sta_edge`/design-golden diff.

### A.3 Borrow-born events

`par_min = 0` stays: `arrival_min = +INF` makes the min side dead
state — the mask is unobservable. `par_max = 1 << open_par`
(definite latch-open parity) is a separate question the borrow
census (§probe A.3/B.3) answers — do not touch without evidence.

### A.4 Comments

Update the "launch parity 0" rationale comments at the three mask
sites (~L3100, ~L3652) to state the confirmed rule (both capture
parities are scored for port launches) with the `results.md`
citation — comments explain *why*, per AGENTS.md.

## B. Mechanism 2 — event-field divergence

Fix site = wherever the dump names the divergent field:

- `arrival_*`/`slew_*`/`dly_*` wrong at a seed → `per_pol`
  anchor selection in `prepare_sta` (~L3078–3101);
- wrong after arcs → `shift_event_wire` or the arc-leg event
  loop (~L3846–3900) — check `driver_response` slew argument
  (per-event `e.slew_*` vs scalar extreme);
- wrong at borrow launch → `open`/`close`/`pulse`/`unc_e`/
  `setup_e`/`k_e` computation (~L3940–4010) or the `en` scalar
  state it reads;
- wrong `par`/`dom`/`crpr` masks → the producing merge site
  (seed, arc propagation, or borrow arm mask assignment ~L4028).

## C. Mechanism 3 — missing/wrong-origin event

Fix site = the gate the trace names:

- net-stage copy `borrow_cone[p] && !events[drv].is_empty()`
  (~L3769) — cone-membership or emptiness condition;
- arc-leg guards (~L3846) — pol/transition filter;
- borrow admission `e.arrival_max <= open - unc_e → continue`
  (~L3965) — the window rule itself vs OpenSTA's
  "time given to startpoint" semantics;
- `e.pol == src_pol` filter (~L3960);
- `merge_event` mask union (par/dom bits lost on merge).

If the rule change admits launches scalar state never saw, check
the scalar borrow merge (~L4001–4015) applies the identical
admission test — event and scalar launch sets must agree or
cone/non-cone endpoints diverge.

## D. Re-pinning (always, after functional change)

- `tests/designs/sta_edge/latch_parasitic/generate_pinned.sh` —
  regenerates `latch_parasitic.reference.pinned.json` from actual
  output; never hand-edit.
- `PINNED.md` — update the residual table with the new
  before/after counts and re-name whatever remains (if anything)
  with its own root cause.
- If `sta-pulse-width-row` landed first, the pulse-width row
  count field disappears from the residual; the re-pin records
  the tree's actual output either way.

## E. Non-goals

- No `EVENT_CAP` change (cap never binds on this fixture).
- No golden/`reference.json` edits.
- No change to `hold_edge_pair`/`setup_edge_pair` themselves
  unless the probe isolates a pairing-rule bug there (then it's
  mechanism 2 at that site).
- No pulse-width row work (`sta-pulse-width-row` owns it).

## Files

- `crates/grus-eda-core/src/sta/analysis.rs` (all change sites)
- `Cargo.toml`, `Cargo.lock` (version bump)
- `docs/results.md`, `docs/e3-sta.md`, `docs/status.md`
- `tests/designs/sta_edge/latch_parasitic/` (re-pin outputs +
  committed probe transcripts only)
- `kurena/tasks/sta-launch-pairing/design/`
