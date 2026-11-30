# cts-pin-balance — Skew-gap diagnosis

The acceptance requires the +34.35 ps gap (ours 70.563 ps vs reference
spread 36.209 ps) decomposed into **wire-RC / buffer-delay /
dummy-load contributions with numbers in `docs/results.md` before the
fix is chosen**. This document specifies the instrument and the
attribution arithmetic. Everything here lands in a `test:` commit —
no production behaviour changes.

## Why an exact replay

The prior decomposition (`kurena/tasks/e5-cts-e2e/design/decomposition.md`)
proved the gap is tree-shape: ours-STA on the *reference* DEF
reproduces every one of the 1,597 clock-pin latencies to ≤0.41 ps.
What is missing is *which part of the tree* is worse — wire RC,
buffer delay under load, or the reference's dummy loads. A new
approximate model would re-open the "is the instrument right?"
question; instead we replay STA's own arithmetic so the breakdown is
validated pin-by-pin against `run_sta_with_state` output.

## Instrument: `clock_pin_delays`

New module `crates/grus-eda-core/src/cts/delay.rs`
(`#[cfg(test)] mod delay;` in commit 1, ungated in the balancing
commit). Signature sketch:

```rust
/// Per-pin propagated-clock insertion delay, decomposed by hop type.
pub(crate) struct PinDelay {
    pub arrival_ns: f32, // seed + wire + cell (RISE transition)
    pub wire_ns: f32,    // Σ wire Elmore hops along the path
    pub cell_ns: f32,    // Σ buffer arc delays along the path
    pub slew_ns: f32,    // propagated RISE slew at the pin
}

/// Replays `propagate_clock`'s RISE arrival on the clock trees and
/// attributes each hop. `cap_scale(pin)` scales individual pin
/// capacitances — `|_| 1.0` normally, `0.0` on dummy pins for the
/// no-dummy-load counterfactual.
pub(crate) fn clock_pin_delays(
    db: &DesignDb, tech: &TechDb, lib: &LibDb, sdc: &Sdc,
    parasitics: &NetParasitics,
    roots: &[ClockRoot],
    cap_scale: &dyn Fn(PinId) -> f32,
) -> Result<BTreeMap<PinId, PinDelay>>
```

### What it replicates (all from `sta/analysis.rs`)

Forward walk from each propagated clock's port pin, one root at a
time. Per pin carry `(arrival, wire_acc, cell_acc, slew)`; every pin
has a single driver on a clock tree, so values are order-independent
— still process in `PinId` order for determinism.

1. **Seed** — port pin: `arrival = source_latency_ns +
   edge_offset(0)`, `slew = input_transition_ns(port)`
   (`propagate_clock`, analysis.rs ~2219–2227). `edge_offset(0)` = 0
   on the committed 50 %-duty SDCs.
2. **Net hop** (driver pin `d` → each non-driver member `p` of
   `pin_nets[d]`):
   - `wire = LN_2 · elmore` when `d` is a port pin, else `elmore`
     (`sink_state_with_wire` port arm); `elmore =
     tree.elmore_ns(&caps_rise)[idx_of_p]`; `× sdc.derate(true,
     DERATE_NET, true, RISE)` (= 1.0 on cts SDCs — no
     `set_timing_derate`).
   - `slew` degrade: port → `slew + WIRE_SLEW_FACTOR·elmore`; cell →
     `hypot(slew, WIRE_SLEW_FACTOR·elmore)` (`slew_sink`).
3. **Cell hop** — only through *clock-buffer-shaped* cells: exactly
   one non-power input pin and one non-power output pin that drives a
   net (this excludes FFs — many pins — and dummy loads — unconnected
   output — automatically). For the arc `related_pin → target_pin`
   with `dst_pol = RISE`: `(delay_table, slew_table) =
   (cell_rise, rise_transition)`, `in_slew` = propagated slew at the
   input pin, then `driver_response_equiv`:
   - `pi = tree.pi_model(&caps_rise)` when the driven net has a
     non-lumped `NetRcTree`, else lumped fallback;
   - pi path: `solve_dmp(&pi, RD_SCALE, &memo_table(…))` →
     `(r.delay as f32, driver_waveform_slew(&pi, &r, &table))`;
   - lumped path: `eval_nldm_*` at `net_load = Σ sink_cap +
     (total_wire_cap − dead_wire_cap)`;
   - `cell_delay × sdc.derate(true, DERATE_CELL, true, src_pol)`.
4. **`sink_cap` replication** (feeds `elmore_ns`, `pi_model`,
   `net_load`): port non-driver → `sdc.output_load_pf(name)`; cell pin
   that is a driver of a non-tristate Liberty pin → 0; otherwise
   `cap_rise`. `cap_scale` multiplies the cell-pin result — that is
   the whole dummy-load what-if mechanism: zeroing a dummy's input cap
   needs **no parasitics rebuild** (`NetRcTree` stores wire geometry;
   pin caps are call-time arguments).

### Named limitations (assert, don't silently approximate)

- **RISE-only tracking.** `arrival_max[RISE]` is what the skew metric
  uses. Both committed trees contain only positive-unate `clkbuf_*`
  buffers on paths (inverting cells appear only as *dummy* sinks).
  If traversal meets a non-positive-unate arc on a clock path, **bail
  with an error** naming the cell — never guess.
- **`net_wire_loads` (`set_load` on nets) ignored** — cts SDCs carry
  `set_load` only on `[all_outputs]`; the validation step below would
  expose any divergence.
- **`unified_slew` not replicated.** Clock-tree pins see only clock
  arcs, so propagated slew == the merged slew there; validated
  indirectly through multi-level delay agreement.

### Magic constants — make them shared, not copied

`RD_SCALE = 3.0` and `WIRE_SLEW_FACTOR = LN_2·2` are private in
`sta/analysis.rs`. Change both to `pub(crate)` (2-word diff, no
behaviour change) so the breakdown cannot silently drift — same
precedent as `#[cfg(test)] pub(crate) fn run_sta_with_state`.
`WIRE_SLEW_FACTOR`, `LN_2`, `DERATE_NET/CELL`, `sink_cap`-adjacent
helpers that are private get the same treatment **only if** needed;
prefer calling the existing `pub(crate)`/`pub` items (`eval_nldm_*`,
`solve_dmp`, `memo_table`, `driver_waveform_slew`, `PiModel`,
`NetParasitics::net`, `NetRcTree::{elmore_ns,pi_model,total_wire_cap_pf,dead_wire_cap_pf,lumped}`)
before widening visibility.

## Validation gate (before any number is believed)

`clock_pin_delays` must reproduce `state[p].arrival_max[RISE]` from
`run_sta_with_state` for **every sink pin** on both committed trees:

- gcd (`gcd.placed.def` + `gcd.cts.sdc`, host `grus-eda cts`)
- picorv32 (same path; fixtures gitignored but present/regenerable —
  `generate_cts_ours.sh picorv32`)
- and the **reference** trees: `picorv32.cts.def` /
  `gcd.cts.def` parsed the same way (this is what makes the
  wire/buffer/dummy comparison possible — the instrument must be
  right on *their* buffers and dummy loads too, not just ours).

Assert `max |replay − STA| <= 1e-5 ns` initially; record the actual
max in `docs/results.md` (expect ~1e-6 or better — the arithmetic is
identical). If it does not converge, fix the instrument; **do not
proceed to attribution with a mismatched replay**.

## Attribution arithmetic

Per pin `p` on each tree `t ∈ {ours, ref, ref_nd}`:

```
lat_t(p) = seed + W_t(p) + C_t(p)          # exact, by construction
ref_nd    = ref tree with every dummy-load pin cap scaled to 0
```

`ref_nd` isolates the dummy-load contribution **exactly** — it is a
real recomputation (same geometry, zeroed caps), not a hybrid.

Spreads are taken over the sink-pin set, latency minus the common
seed. Two baselines are needed because `W`/`C` themselves change when
dummy caps are removed (`ref` vs `ref_nd` are both real recomputations,
not hybrids):

```
A   = spread(W_ours  + C_ours)     # ours, as built
B   = spread(W_ours  + C_ref_nd)   # our wire, ref cell delays
C   = spread(W_ref_nd + C_ours)    # ref wire, our cell delays
D   = spread(W_ref_nd + C_ref_nd)  # ref with dummy caps zeroed
S_r = spread(W_ref   + C_ref)      # ref as built (dummies live)
```

The acceptance gap is `G = A − S_r`. Split it exactly:

```
G = (A − D) + (D − S_r)
    └─ vs no-dummy ref ─┘ └─ dummy effect ┘
```

`D − S_r` is the **dummy-load contribution**: positive ⇒ reference
dummies narrow its spread ⇒ they add `D − S_r` to our gap.

`A − D` is not linear in W/C, so report **both** telescoping
orderings and their interaction rather than one forced scalar:

```
wire-first : A − D = (A − C) + (C − D)   # wire on our cells + cell on ref wire
cell-first : A − D = (A − B) + (B − D)   # cell on our wire  + wire on ref cells
interaction = (A − C) − (A − B) = B − C  # reported, not hidden
```

Each bracketed term is a real spread difference of per-pin sums —
arithmetic on measured quantities, not a fitted model. The
results.md table prints `A B C D S_r`, both orderings, the
interaction, and `D − S_r`.

The ours and ref breakdowns run on **two different `DesignDb`s**
(`*.cts.ours.def` vs `*.cts.def` parses), so `PinId`s differ; the
hybrid spreads join per-pin `W`/`C` by `inst.pin` name (both trees
cover the same 1,597 clock sinks of the same placement — verify the
join is total, i.e. every ours sink name resolves in ref and vice
versa, and assert it).

Plus the **extreme-pin table**: for our min/max pins and ref's, list
`W`, `C`, arrival, dummy-flag — the mechanism story (e.g. "our min is
26 ps *below* ref min while our max is 8.6 ps *above*" ⇒ both tails
contribute) must be told in numbers, not adjectives.

### Dummy-load identification

A pin `p` on a visited clock net is a dummy-load pin iff its cell's
output pin is unconnected (`pin_nets == None`) or drives a net with
`net_pins.len() <= 1` — the same `outfan <= 1` rule the reference
census uses (`repair_clock_nets` lineage, documented). Collect during
the traversal's visited-net set; `cap_scale = 0` on those pins gives
`ref_nd`. Cross-check the count against
`picorv32.cts.reference.json`'s `dummy_loads` total (56 cells /
~60+ pins — exact pin count from the census rule, recorded).

## Tests (all `#[cfg(test)]`, in `cts/mod.rs` tests or `delay.rs`)

- `test_cts_delay_breakdown_matches_sta_{gcd,picorv32}` — replay vs
  `arrival_max[RISE]` per sink; prints max |diff|; asserts ε.
- `test_cts_delay_breakdown_matches_sta_reference_{gcd,picorv32}` —
  same on `*.cts.def` reference trees (gcd's is committed;
  picorv32's regenerates via `generate_cts_ref.sh`).
- `test_cts_skew_decomposition_picorv32` — prints the full table:
  six spreads, dummy what-if, extreme pins, per-pin `ΔW`/`ΔC` stats
  (max |Δ|, mean |Δ|). This printed output is pasted into
  `docs/results.md` verbatim (E0 lesson 1: numbers come from the
  committed test run, not hand-typed).
- Fail-proof (AGENTS §7.7): zero `cap_scale` on *tree-buffer* pins
  instead of dummy pins → dummy what-if number changes → proves the
  what-if path is live; a wrong `RD_SCALE` → validation red.

## Deliverable of this phase

`docs/results.md` entry **"cts-pin-balance — skew-gap decomposition"**
containing: instrument max-diff per tree, the spread table, the
bracketed attribution, the dummy effect, the extreme-pin story, and
the explicit statement of which term(s) dominate — this *is* the
input to `balancing.md`'s operator selection.
