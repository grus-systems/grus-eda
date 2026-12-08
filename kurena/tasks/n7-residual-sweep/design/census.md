# Census — per-item inventory, priors, and verdict slots

Filled during Phase A. The **prior** column cites committed data
available before any leg runs; the **measured** column is filled
from `measurement.md` legs. Verdicts follow
`preregistration.md` §1–§2 — the candidate column records the
pre-registered expectation, the verdict column the outcome.

Summary table (updated as legs land):

| # | item | magnitude (prior → measured) | tolerance / bound | fixture | verdict |
|---|------|------------------------------|-------------------|---------|---------|
| 1 | cap misses @96 | 3 density + 3 prob_one misses + 1 trickle (committed trajectory) → confirmed at s96; O-pico `total_w` = 1.4380144e-2 W | r_d ∈ [0.67, 1.5], \|ΔP\| ≤ 0.05 per pin; 32-pin band | trajectory.tsv + golden (committed) | **named-residual-sharpen** — Stage-1 trajectory observability fails |
| 2 | zero-wire switching | −2.1 % total switching on gcd VCD → mode-independent gap confirmed: ours spef 1.188e-4 vs OR spef 1.209e-4 (−1.7 %); OR default == `estimate_parasitics -placement` bit-identical (EST-0018 zero wire cap) | ~2 %/group documented class; no committed gcd bound | gcd.vcd + gcd.placed.def | **named-residual-sharpen** — activity/cell-model term, not wire RC |
| 3 | state-weighted `when` leakage | gcd comb +23 % @ ~1.9e-10 abs → Δ ≈ +1e-14 ≈ 0 after clock-group attribution | leakage 1 % + 1.5e-12 floor (microbench) | gcd power JSONs + mbw golden | **out-of-scope** — `when`-weight error nil; +23 % is the named clock-attribution shift |
| 4 | `s_full` `y` pin/net gap | pin read {3e6, 0.25} vs net {6e6, 0.47}; zero watt impact → confirmed | n/a — pin-read only | mba golden (committed) | **out-of-scope** |
| 5 | `unknown` `when` weight | unmeasured → OR `report_power` **bit-identical** incl. negative `u_t` internal −1.395897e-7 and `unknown {0,0}` cone | print-precision on `u_t` internal_w | mbwu (new, deleted — no consumer) + OR probe | **out-of-scope** — semantics verified identical |
| 6 | precedence ×3 | unmeasured → OR: `{−pins, −input_ports, dump}` share one temporal last-wins slot (driver-pin `mbw_*` probes — dump wins canonical flow); non-driver `-pins` live per-pin in OR vs our dead entries → **fixed** + residual named | resolved-activity equality | mba + mbw (committed) + OR probes | **bounded-fixable → resolved** (seed-order swap ×2 + pin tests); non-driver `-pins` → named residual |
| 7 | `user` under `input N` | golden split `input 2` vs our `user 2`; values identical → confirmed | n/a — label shape | mba golden (committed) | **out-of-scope** |

## Item 1 — per-pin cap misses at `CYCLIC_MAX_SWEEPS = 96`

**Named in**: `spec/goal.md` inventory; `classification.md`
Phase-B addendum (cap-96 eval, 29/32 in-band).

**Committed priors** (trajectory.tsv `s96` rows = cap-96 shipped
values; golden = `picorv32.activity.reference.json` `default`):

| pin | ours@s96 {density, P(1)} | OpenSTA {density, P(1)} | r_d | ΔP | dp_ok | k* (classification) |
|-----|--------------------------|--------------------------|-----|-----|-------|----------------------|
| `_05254_/Y` | 2.029675e7, 0.99301 | 5.09161e6, 0.998 | ≈3.99 | −0.005 | 1 | s48 (single-point) |
| `_05257_/Y` | 4.825200e8, 0.77052 | 5.94773e7, 0.382 | ≈8.11 | +0.389 | 0 | none (non-monotone) |
| `_08961_/X` | 4.975823e6, 0.001755 | 2.28442e7, 0.987 | ≈0.218 | −0.985 | 0 | s320 (dp_ok=0 there too) |
| `_09581_/X` | 2.405995e7, 0.01234 | 3.41451e7, 0.501 | ≈0.705 (in-band) | −0.489 | 0 | s128 (dp_ok=0) |
| `_04922_/Y` | 0.0, 1.0 (converged) | 0.00113687, 1.0 | 0 | +0 | — | converged, class asymptote-below |

(prob_one columns are `prob_one`; density_rate is the per-second
rate compared as r_d = ours/OR. r_d/ΔP recomputed exactly by the
census join — the ≈ values above are hand-checked from the same
rows. `spec/goal.md` quotes the Phase-B addendum's cap-96-run
figures (4.06/8.20/−0.43); the trajectory `s96` checkpoint rows
give 3.99/8.11/−0.49 — same misses, slightly different eval
point. The census records the committed-row values and lets the
O-pico leg confirm which operating point shipped.)

**`picorv32.activity.ours.tsv` is cap-512-era** — committed by
`n7-activity-golden` before `n7-cyclic-iterate` shipped
`CYCLIC_MAX_SWEEPS` 96. Verified: its ours-side `{prob_one,
density}` rows match trajectory **s512** checkpoints (e.g.
`_11323_/Q` 1.899e-2/5.615e7 vs s512 1.894e-2/5.603e7), not s96.
Use it only as the OR-side join reference and historical record;
shipped values come from trajectory `s96` rows + the O-pico leg.

**Trajectory facts bearing on the adaptive-cap evaluation**:

- k* distribution over the 32-pin verdict population: {32: 4,
  48: 1, 64: 2, 96: 20, 128: 1, 320: 1, 448: 1, 512: 1} +
  `_05257_` with no k* — distinct values → Stage-1/2 evaluation
  triggered (`preregistration.md` item 1).
- All misses sit in the single giant SCC (6061 members) —
  per-SCC cap degenerates to the global cap.
- prob_one-side divergence is partly cap-independent:
  `_08961_` ΔP ≈ −0.925 even at s2048; `_09581_` −0.278 at s2048
  (slow); `_05257_` +0.023 at s2048 (converging). Density misses
  are the cap-fixable subset in principle.
- `_04922_/Y` is converged (`still_moving=0`): OR prints a
  1.1e-3/s trickle where ours is exactly 0 — sub-print-precision,
  no band membership either way (`in_band=0` is a degenerate-r_d
  artifact of the band formula, not a miss).

**Stage-1 result (trajectory observability)**: no iterate-
observable signal separates the misses from the in-band pins.
`_05254_/Y` density grows monotonically through s1536 (crosses
out of band upward ~s64, never returns); `_05257_/Y` jumps
r_d 0.61→1.96 between s16–s32 — skips the band entirely, min
post-peak ≈10.4; `_08961_/X`/`_09581_/X` show ΔP ≈ −0.97/−0.49
at *every* checkpoint (prob_one model divergence, not cap).
Distance-to-band is not observable without the golden → Stage 1
fails for every pre-registered rule family; Stage 2 not entered.

**O-pico control**: `total_w` = 1.4380144e-2 W — cap-96 shipped
operating point confirmed (cmp-clean ×2).

**Verdict**: `named-residual-sharpen`. The misses are real
(3 density + 3 prob_one + 1 converged trickle) but no bounded
per-net rule is derivable from iterate-observable signals; the
prob_one-side divergence is partly model-semantics, not cap.

## Item 2 — zero-wire-parasitics switching term

**Named in**: `docs/roadmap.md` N7 row; AP4 results entry
("Switching under-counts on zero-wire because OpenROAD estimates
wire parasitics from the placed DEF even without SPEF").

**Committed priors**: gcd VCD power, ours zero-wire total
switching 9.789e-5 W vs OR 1.00e-4 W (−2.1 %; seq −4.3 %,
comb −1.8 %) — AP4-era re-measurement on committed goldens.
Pre-AP4 zero-wire was 5.20e-5 W; `--parasitics placement` gave
6.09e-5; `--spef gcd.rcx.spef` gave 6.93e-5 (2026-11-18 entry —
pre-AP4 activity model, cite as history not current).

**Measurement**: `measurement.md` legs O-gcd-vcd-{0,p,s}
(+ optional guide-SPEF substitute) and OR-vcd-{def,placement,
spef}. The mode-decomposition isolates the wire-cap share:
`ours(spef) − ours(zero)` = our wire-cap term; OR's own
mode deltas name how much of OR's switching is wire RC. The
spec's "VCD/SAIF-path" wording bounds both activity sources with
one measurement: `switching_w` and the parasitic model are
shared across the VCD and SAIF paths — only the activity counts
differ — so the gcd VCD legs measure the wire-model term for
both; the committed `mb` SAIF golden supplies the SAIF-side
activity context.

**Measured** (all legs cmp-clean ×2, `-digits 6`):

- OR `vcd_def` ≡ OR `vcd_placement` **bit-identical** —
  `estimate_parasitics -placement` emits EST-0018 "wire
  capacitance is zero" → OR's default already produces zero wire
  cap here. **Refutes the AP4 hypothesis** that OR estimates
  wire parasitics by default.
- OR spef total switching 1.209e-4 vs ours spef 1.188e-4
  (−1.7 %); OR def-mode switching 9.999e-5 vs ours zero-wire
  9.789e-5 (−2.1 %).
- The gap is **mode-independent**: Seq −3.3..−4.5 %, Comb
  −1.5..−1.8 % in both OR modes → an activity/cell-model term,
  not wire RC. Our wire-cap share (`spef − zero` = +2.09e-5)
  is real and mode-consistent.

**Verdict**: `named-residual-sharpen` — residual renamed to the
mode-independent switching/activity-model term (Seq-dominant),
measured −1.7..−2.1 % total switching on gcd VCD.

## Item 3 — state-weighted `when` leakage attribution

**Named in**: same roadmap row; AP4 entry ("state-weighted-vs-flat
`when`-leakage residual already named on `mbw`").

**Committed priors**: gcd group table (AP4 re-measure): comb
leakage ours 1.0017e-9 vs OR 8.14e-10 (+23 %); OR Clock group
leakage 1.88e-10 vs ours 0. Arithmetic check: 8.14e-10 +
1.88e-10 = 1.002e-9 ≈ ours comb — the +23 % is *probably* the
clock-group attribution shift wholesale (mid-tree clock cells →
Combinational, the `power.rs` `group_of` named residual), leaving
≈0 `when`-weight error on a fully-annotated design. mbw leakage
already ~exact (state-weighted `when` verified when-power task).

**Measurement**: exact arithmetic on fresh gcd JSONs + mbw golden
residual from the committed test; per-instance `leakage_w`
decomposition only if a residual survives.

**Measured**: OR `vcd_def` group table — comb leakage
8.138065e-10 + clock-group leakage 1.879221e-10 =
1.0017286e-9 vs ours comb leakage 1.001729e-9 → Δ ≈ +4e-15 ≈ 0.
The +23 % comb-group figure is **wholly** the clock-group
attribution shift (mid-tree clock cells → Combinational, the
`power.rs` `group_of` named residual); the `when`-weight error
itself is nil. mbw leakage stays ~exact (committed golden,
~1e-7 % class).

**Verdict**: `out-of-scope` — `when`-weight magnitude nil; the
surviving group-level delta is the already-named clock-network
attribution residual, not a `when` defect.

## Item 4 — per-pin/per-net annotation gap (`s_full` `y`)

**Named in**: AP3/AP4 results entries; `PER_PIN_RESIDUAL =
[("s_full","y")]` in `power.rs` tests; `golden.md` ("the residual
can only ever affect the pin-level read, not a watt column").

**Committed priors** (no legs needed): golden `s_full` port `y`
`{density 3e6, prob 0.25, source vcd}` — a per-pin VCD annotation
on the *port pin* — while net `y`'s driver `u_xor/X` reads
`{6e6, 0.47, propagated}`. Our per-net model resolves `y` to the
driver value; the committed test asserts strict `{d, P}` equality
with OR's *propagated* values, so ours-net-y ≈ {6e6, 0.47}.
`report_power` consumes the net/driver value in both tools →
zero watt impact (group asserts pass on `s_full`).

**Verdict**: `out-of-scope` — confirmed from the committed
`mba.activity.reference.json` (`PER_PIN_RESIDUAL =
[("s_full","y")]`); pin-read vs net-value semantic, no watt
column can move.

## Item 5 — `unknown`-net `prob_one: Some(0.0)` / `when` semantics

**Named in**: AP3 results ("OpenSTA's own `when` weight on
`unknown` nets is unmeasured, recorded"); `activity.rs` /
`power.rs` `eval_when` path.

**Fixture**: `mbwu` — mbw variant, ebufn `u_t` with `A` driven by
an ungrounded `dfxtp`+`inv` feedback cone (mba's proven
`unknown {0,0}` mechanism — OR golden shows the same cone pins
as `unknown {0,0}` in `s_none`). Ports `clk`/`teb`/`z`; VCD
annotates `teb`/`z`/`clk` only. `mbwu.vcd` derives from `mbw.vcd`
dropping the `a` and `u_t/A` vars so the `A` net stays
unannotated in *both* models.

**Measurement**: O-mbwu leg + OR probe (ACT rows on `u_t/*`,
`report_power`, `report_activity_annotation`, ×2). Decompose OR's
`u_t` internal_w under when-weight hypotheses {0, 1, OR-prob,
marginal} to name the semantics.

**Measured** (all legs cmp-clean ×2): the `mbwu` fixture (ebufn
`u_t` with `A` on an ungrounded dfxtp+inv cone, VCD annotating
`teb`/`z`/`clk` only) puts the whole cone at `unknown {0,0}` in
**both** models — OR's `report_power` is **bit-identical** to
ours, including the negative Combinational internal −1.395897e-7
on `u_t` and `unknown {0,0}` on every cone pin. OR's `when`
weight on an `unknown` net therefore equals ours:
`prob_one = Some(0.0)` → the `when:"A"`/`when:"!A"` literal
weights resolve 0/1 exactly (`eval_when`, `power.rs`).

**Verdict**: `out-of-scope` — measured magnitude nil (bit-
identical); OpenSTA's `when`-on-`unknown` semantics are now
measured and confirmed equal to ours, closing the AP3 "unmeasured"
recording. `mbwu.*` deleted uncommitted — no consumer
(`phase-b.md` §4b).

## Item 6 — unmeasured precedence choices

**Named in**: AP4 results ("`user`-vs-dump precedence is a
*chosen* order — no committed session mixes `set_power_activity`
with `read_vcd` on the same pin"; "`-pins` vs `-input_ports`
precedence recorded as unmeasured"); `activity.rs` seed-order
comments.

**Our recorded choices** (the values OR is measured against):
seed order Constant → Clock → Global → Annotated(dump) →
User(`-pins`) → User(`-input_ports`) → Input → propagation →
Unknown (final shipped order, v0.18.20); `-pins` beats
`-input_ports` on overlap (recorded choice — OR cannot express
it); duplicate `-pins` last-wins (map insert).

**Measurement**: OR probe sessions on committed `mba` (flat
net-name dump — `u_and/A` sink pin) **and** committed `mbw`
(`u_t/Z` driver pin dumped as `dut/u_t/Z` — the driver-pin pass
added on review after the sink-pin probes proved to create no
real dump conflict). ×2 filtered-stdout compare each.

**Measured** (all probes cmp-clean ×2; `mbw_pinport`
pointer-normalized — OR's STA-0332 string embeds a heap address):

- `prec_ud`/`prec_ud_rev`: `-input_ports` then `read_vcd` →
  ports `a`/`b` = `vcd`; `read_vcd` then `-input_ports` →
  `user` {1e7, 0.4} — dump ≡ `-input_ports` share **one temporal
  last-wins slot** (order-sensitive, as recorded).
- `mbw_base`/`mbw_pud`/`mbw_pud_rev` (`-pins u_t/Z` ±
  `read_vcd mbw.vcd`): `mbw_pud` (pins→vcd) `u_t/Z` = `vcd`
  4e6/0.475, total = baseline → **dump wins when applied last**;
  `mbw_pud_rev` (vcd→pins) `u_t/Z` = `user` 4.5e7/0.9, total
  4.181534e-06 → **`-pins` wins when applied last** → `-pins`
  shares the same temporal last-wins slot. Canonical
  defaults-then-annotate flow → dump wins every conflict.
- First-pass `prec_pud`/`prec_pud_rev`/`prec_pi_a`/`prec_pi_b`
  on `u_and/A` (sink pin — the dump annotates port `a`, a
  different object): `u_and/A` = `user` 4.5e7/0.9 in both orders
  — `-pins` honored per-pin but **no real conflict measured**
  (the earlier "`-pins` strictly above dump, order-insensitive"
  reading was an overclaim, corrected on review).
- `mbw_pi`/`mbw_pi_rev` (`-pins u_t/Z` ± `-input_ports`):
  disjoint object domains — vacuous. `-pins` vs `-input_ports`
  on a shared net is OR-inexpressible (`-pins` rejects port
  objects, STA-0332/STA-0100; `[get_pins -of [get_net a]]`
  yields only sink pins) → our `-pins`-above-`-input_ports`
  order is a recorded choice.
- `mbw_dup`/`prec_dup` (two `-pins`, 0.9 then 0.3): final
  `user` 1.5e7/0.3 → **last-wins** — matches our map-insert.
- `prec_gd` (`-global` → `read_vcd`): all non-clock nets
  `global` 1e7/0.4 → `-global` strictly above the slot —
  matches.
- **Non-driver `-pins`**: OR honors `-pins` on sink pins as
  live per-pin `user` activity, watt-visible (`mbw_pinport`:
  `u_t/A` user 4.5e7/0.9 → total 4.494751e-06 vs 3.887103e-07
  dump-only; `prec_pud` mba total 1.035042e-5 vs `mba_base`
  7.501634e-6). Our per-net model counts such entries dead
  (`dead_user_entries`) — the named per-pin-vs-per-net
  residual (same class as item 4's pin-read gap, but
  watt-visible on library-API override mixes; matching needs
  a per-pin activity model — unbounded).

**Divergence**: our seed ladder put `input_ports` **and**
`-pins` above annotation, so both user forms beat the dump
where OR's dump wins the shared slot under the canonical flow.

**Verdict**: `bounded-fixable` → **resolved in Phase B** (two
revisions). Final fix: `resolve_activity` seed ladder —
annotation arm above **both** user forms; `-pins` above
`-input_ports` (recorded choice); module doc +
`ActivityOverrides` field docs updated to the measured order
incl. the non-driver `-pins` qualification. Pin tests
`test_input_ports_vs_annotation_precedence` (mba port pins)
and `test_driver_pin_vs_annotation_precedence` (mbw `u_t/Z`
driver pin + `u_t/A` dead-entry pin) assert
dump-beats-both-user-forms, `-pins`-beats-`-input_ports` with
no dump, and dead-entry accounting; prove-red verified both
rounds (`User` vs `Annotated`). No committed golden moves —
no session mixes overrides with a dump, and the CLI hardcodes
`ActivityOverrides::default()`; gcd/picorv32 control legs
byte-identical pre/post (rev-2 strictly CLI-neutral).

## Item 7 — `user`-under-`input N` accounting

**Named in**: spec inventory; AP3/AP4 results.

**Committed priors** (no legs): golden `s_input_ports`
`report_activity_annotation` = `{input: 2, unannotated: 41}` —
per-*pin* split buckets user-set pins under `input` — while the
same golden's per-pin `get_property` sources read `user` on
`a`/`b`. Ours reports `origin_counts {user: 2}` per *net*.
Activity values identical (strict asserts pass).

**Verdict**: `out-of-scope` — confirmed: OpenSTA's annotation
split buckets user-set pins under `input` while its own
per-pin source says `user`; ours reports `user` per net.
Identical activity values, zero watt impact — a reporting-shape
difference.

## Files

- `kurena/tasks/n7-residual-sweep/design/census.md` — this file,
  filled during Phase A.
- Read-only inputs: `kurena/tasks/n7-cyclic-iterate/design/
  trajectory.tsv`, `classification.md`,
  `tests/designs/picorv32/picorv32.activity.reference.json`,
  `picorv32.activity.ours.tsv`,
  `tests/designs/microbench/mba.activity.reference.json`.
