# sta-launch-pairing — mechanism

Code-level map of the residual family and the three candidate
mechanisms. All line numbers are post-v0.18.2 `analysis.rs`
(~17 076 lines); re-verify at implementation time.

## 1. How launch events are seeded and scored

### Seed classes (`eval_seed_events` ~L3635, `eval_seed_state` ~L3542)

Every `ArrivalEvent.origin` decodes to one of:

- **Port seeds** (`en`, `d_a0`–`d_f3`, `y_*` sinks excluded):
  - event view: `par_max = u8::from(arr_max.is_finite())`,
    `par_min = 0` (~L3663–3668);
  - scalar view (`eval_seed_state` ~L3561–3562): same masks;
  - `state_ports` merge in `prepare_sta` (~L3110–3111): same masks
    but feeds `propagate_slew` only — slew fields, timing masks
    dead.
- **Launch seeds** (FF `Q` pins): `par = 1 << seed.par` definite
  on both min and max; `dom = dom_bit(seed.dom)`; `crpr = seed.tag`.
- **Latch seeds** (latch `Q` non-borrow launches): same definite
  form.
- **Borrow-born events** (borrow arm ~L4019–4034): late-corner
  only — `arrival_min = dly_min = +INF`, `par_max = 1 << open_par`,
  `par_min = 0`, `crpr_max = 1`, `crpr_min = 0`, `dom_max =
  dom_bit(en_dom)`, `dom_min = 0`.

`merge_event` (~L285) dedups by `(origin, pol)` and keeps per-field
extremes; `EVENT_CAP = 8` never binds on this fixture (max 4 per
`(pin, pol)` slot — `borrow_cone_census*` tests) ⇒ the residual is
not cap pruning.

### Consumption (`collect_endpoints` ~L8251+, `score_view` ~L8510)

For each check, `evs` = event table at the check pin; per
`ArrivalEvent` per `pol`, `score_view` iterates `(d, g)`:

- `d ∈ dom_min[pol]` (or fallback `dom_bit(cap)` when mask is 0 —
  borrow-born only, dead state);
- `g ∈ par_min[pol]` with the **`par == 0 → mask 1` fallback**
  (~L8543–8549): port seeds therefore try *only* launch-edge
  parity `g = 0` on the min side;
- same-domain (`d == cap` bit): min side scores
  `arr = arrival_min + realign`, where `realign = +P` iff
  `edge_offset(c0) > edge_offset(g)` (~L8618); `req =
  clk_state.arrival_max[edge] + early_time + unc − credit`;
- cross-domain: `setup_edge_pair`/`hold_edge_pair` grid pairing.
- `c0 = edge_parity(clk_pin, check.edge)` = `clock_parity[pin][edge]`
  with `unwrap_or(edge)` fallback.

Scalar path (`CornerView::from_state`) uses the same mask fields
on `PinTimingState` — non-cone endpoints (`u_fa*`, `u_fb0`) score
here, fed by the scalar borrow merge (same mask choices as
events).

## 2. Mechanism 1 — parity/mask fallback

**Claim**: OpenSTA pairs each path's launch edge against *both*
capture-edge parities (or at least does not restrict port launches
to parity 0). Our `par_min = 0 → mask {0}` fallback means a port
launch arriving near a `c0 = 1` capture edge gets `realign = +P`
(full period) where OpenSTA scores it against the nearer edge.

**Evidence for**: `u_lb3/D.min` — golden winner is the `en` port
path (arr 1.135458, slack 0.521624); ours reports `u_lb2`'s latch
path (1.160173 / 0.546339, golden's own #2). If `en`'s min-side
score were shifted +P its slack would be ~+3.9 and lose — but only
if `c0 = 1`.

**Evidence against** (planning deduction, probe must settle):
`u_la0/D.min` matches golden *exactly* on port-launched `d_a0`
(0.988834 unshifted ⇒ `g = 0` scored unshifted ⇒ `c0 = 0` at
`u_la0/GATE_N`). `u_lb3/GATE_N` sits on the same `gclk_net`, same
driver (`u_icg/dlclkp`), same `dlxtn` check edge ⇒ `c0` should be
identical ⇒ `c0 = 0` ⇒ the realign cannot fire at `u_lb3` either
⇒ `en` should score 0.5216 and win. Unless `clock_parity` splits
per pin (walk vs `unwrap_or` fallback), mechanism 1 does **not**
explain the min residual ⇒ `en` event absent or field-diverged.

**If confirmed anyway** (per-pin `c0` split): fix = port seeds
carry both launch parities — `par_min = 3` at *both* scalar sites
(`eval_seed_state` ~L3561, and `state_ports` ~L3110 for
consistency) and the event site (`eval_seed_events` ~L3663);
`par_max` evaluated separately (same-domain setup scoring is
provably insensitive — the `capture_extra` rule makes `g = 0`
conservative for `c0 = 1` — but `setup_edge_pair` cross-domain
pairing makes it live on multi-clock fixtures).

**Added-candidate surface**: `par_min = 3` enlarges the `(d, g)`
candidate set ⇒ min slack can only decrease; `xdomain_defer`'s
`pair_ok` (~L8168) then requires *both* `g` bits to pair —
multi-clock fixtures (`two_clock`, `t2_*`, `sta_edge` multi-clock
fixtures) may newly defer ⇒ explicit diff gate (see `tests.md`).

## 3. Mechanism 2 — event-field divergence

The `en` event exists at `u_lb3/D` but a field differs from
OpenSTA's path state:

| Field | Consumer | Symptom if wrong |
|---|---|---|
| `arrival_min` | min-side `arr` | wrong arr / loses min_pick |
| `slew_min` | `early_time` → `req` | req wrong ⇒ slack wrong (golden `en`/`u_lb2` share req 0.613834 — same `early_time` ⇒ their `slew_min` should produce identical constraint values) |
| `par_min`/`dom_min` masks | `(d,g)` candidates | realign or cross-domain branch |
| `crpr_min` | `credit_for` | req shift |
| `dly_*` | `has_min`/`has_max` gating | event dropped from a side |

Production sites to check, in order: seed `per_pol` anchors
(`prepare_sta` ~L3078–3101), `shift_event_wire`, per-arc event
legs (~L3846–3900), borrow arm per-event window fields
(`open`/`close`/`pulse`/`unc`/`setup_e`/`k_e` ~L3940–4038),
`merge_event` extremes.

## 4. Mechanism 3 — missing/wrong-origin event

The `en` event never reaches `u_lb3/D`, or an extra event OpenSTA
pruned reaches a diverging endpoint. Candidate gates:

- net-stage event copy: `borrow_cone[p] && !events[drv].is_empty()`
  (~L3769);
- arc-leg event propagation guards (~L3846);
- borrow admission: `e.pol == src_pol` filter and
  `e.arrival_max <= open - unc_e → continue` (~L3965) — **the
  per-event window gate**: a D event arriving before `open − unc`
  launches nothing. If OpenSTA's "time given to startpoint"
  admits a window ours rejects (or vice versa), the borrow launch
  set differs ⇒ phantom/missing `Q` events ⇒ *both* the
  slack-0-saturated max rows and late FF-`D` arrivals downstream.
- `merge_event` keep-set (cap never binds — ruled out for this
  fixture but check `dom`/`par` mask union correctness).

## 5. Max-side residuals — likely borrow launch set, not parity

Patterns: ours emits `arr == req` slack-0 saturated rows
(`u_la2/D`, `u_lb3/D` max) and late arrivals (`u_fa0/D` +58 ps,
`u_fa1/D` +237 ps — note `u_fa1/D` golden arr 2.6701 equals the
`u_lb3/Q` vertex max *exactly*, i.e. the borrow launch value
propagates verbatim through the point-to-point `q_lb3` net) where
golden reports specific `(startpoint, transition)` paths with
positive/less-negative slack. Both extra and missing candidates
exist ⇒ probe the borrow arm per-event and compare against
OpenSTA's per-path tables (`probe_borrow.txt` precedent) plus
`spef` variants.

The scalar borrow merge (~L4001–4015) and event borrow arm share
mask choices (`par_max = 1 << open_par`, `dom_max = dom_bit(en_dom)`,
`crpr = 1` sentinel). Whether OpenSTA pairs a borrowed path by the
*latch open edge* or the *original startpoint edge* is exactly
what `report_checks` `clk_skew` per path disambiguates (port
`en`: −0.725281; latch `u_lb2`: −0.300000 at `u_lb3/D` — skew names
the launch identity).

## 6. Fix-shape decision table

| Probe outcome | Mechanism | Fix site(s) |
|---|---|---|
| `c0(u_lb3/GATE_N) = 1`, `c0(u_la0/GATE_N) = 0`; `en` event present with correct fields | 1 parity | `par_min = 3` at `eval_seed_state` + `eval_seed_events` (+ `state_ports` for consistency); `par_max` per cross-domain evidence; `pair_ok` multi-bit semantics reviewed |
| `c0` identical (=0); `en` event present, a field diverges | 2 field | producing site named by dump |
| `c0` identical; `en` event absent at `u_lb3/D` | 3 missing | propagation gate named by trace |
| max rows: borrow launch set ≠ OpenSTA vertex set | 2/3 borrow | borrow arm admission/window or per-event fields |
| max rows: scalar-side divergence off-cone | 2 scalar | scalar borrow merge fields |

Multiple mechanisms may fire — one per residual family. Each fix
is its own commit with its own before/after measurement.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs` (read-only analysis;
  fix sites per `api.md`)
- `kurena/tasks/sta-launch-pairing/design/`
