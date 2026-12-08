# Pre-registration — verdict categories and decision rules

This document is committed **before any measurement leg runs**.
It fixes the verdict vocabulary, the per-item decision rules, and
the Phase-B selection gate so the census cannot be steered after
the fact.

## 1. Verdict categories

Every inventory item ends Phase A in exactly one of:

### `bounded-fixable`

All of the following hold:

1. **Real magnitude vs tolerance**: the measured divergence
   exceeds the item's tolerance/golden bound by a margin that
   matters — not a sub-print-precision trickle, not a
   reporting-shape difference with identical values. "Matters"
   means at least one of: a committed test bound is exceeded, a
   documented tolerance (e.g. the N7 "+/− ~2 % per group" class)
   is exceeded, or the divergence propagates into a watt column
   that a control leg can see.
2. **Named mechanism**: the census identifies *what* diverges
   (a code path, an ordering, a weight formula) well enough that
   a fix diff can be described in one sentence before writing it.
3. **Bounded diff**: the fix is localized (single module, no new
   subsystem, no golden-format change) — roughly the
   ~50–150-line kurena ticket envelope.
4. **No control regression risk that cannot be re-pinned**: any
   golden movement must be re-pinnable with prove-red, and the
   gcd/picorv32 controls must stay in their documented class.

### `named-residual-sharpen`

The item is real (magnitude above noise) but fails at least one
`bounded-fixable` criterion: the mechanism is a model difference
(would need a new model, not a fix), the magnitude is real but
below every tolerance, the fix is unbounded, or the "fix" would
only move the divergence elsewhere. The landing sharpens the
residual's *text* — name the mechanism and the measured
magnitude — in `docs/status.md`/`docs/roadmap.md`.

### `out-of-scope`

The measured magnitude is nil or the divergence is a documented,
intentional semantic difference with zero watt-column impact
(e.g. a per-pin read that `report_power` never consumes, or a
label/bucket naming difference where the underlying values are
identical). The landing records the measurement and closes the
item without residual text.

## 2. Per-item decision rules

### Item 1 — per-pin cap misses at `CYCLIC_MAX_SWEEPS = 96`

- **Quantify (no new legs required)**: from committed
  `kurena/tasks/n7-cyclic-iterate/design/trajectory.tsv` (the
  `s96` checkpoint rows are the cap-96 shipped values — the
  trajectory instrumentation was verified read-only),
  `classification.md`, `picorv32.activity.reference.json`, and
  `picorv32.activity.ours.tsv`. Cross-check: one fresh
  `power --json` leg on picorv32 at the shipped cap confirms the
  run still lands `inst_feed_total_w = 1.4380144e-2 W` class
  (−0.11 % vs OpenSTA feed) — this doubles as the picorv32
  control.
- **Adaptive-cap evaluation is triggered**: the committed k*
  distribution over the 31 band-measured still-moving in-SCC
  pins is {32: 4, 48: 1, 64: 2, 96: 20, 128: 1, 320: 1, 448: 1,
  512: 1} plus `_05257_/Y` (non-monotone, no k*) — genuinely
  distinct values, not noise. The evaluation proceeds in two
  stages:
  - **Stage 1 — trajectory observability (no code)**: for each
    candidate per-net rule, ask whether a signal computable from
    the iterate *at or before* sweep 96 separates the three
    density misses from the 28 in-band pins. Candidate rule
    families (pre-registered, not exhaustive): freeze-on-peak /
    freeze-on-sustained-decrease; relative-delta threshold with
    patience; stratum/kind-scoped caps. A rule survives Stage 1
    only if it would have stopped `_05254_` near s48,
    `_05257_` near its crossing (~s16–s32), and `_08961_` near
    s320 *without* stopping any in-band pin before its own k*
    — evaluated on the trajectory rows, acknowledging the
    Gauss-Seidel caveat (freezing changes downstream iterates;
    Stage 1 is necessary-not-sufficient).
  - **Stage 2 — ephemeral legs (only if Stage 1 survives)**:
    implement the surviving rule behind `GRUS_CYCLIC_*` env
    knobs (`instrumentation.md`), run picorv32, and measure the
    32-pin band + `inst_feed_total_w`. The rule is
    `bounded-fixable` only if it lands strictly more of the 32
    in-band than cap-96's 29/32 *and* keeps `inst_feed_total_w`
    within the not-regressed bound.
- **Verdict prior**: `named-residual-sharpen` — the three misses
  sit in one giant SCC (per-SCC ≈ global cap), the prob_one-side
  misses are partly model divergence (`_08961_` ΔP ≈ −0.98 even
  at s2048), and `_04922_/Y` is a sub-print-precision trickle.
  Stage 1/2 exists to *test* that prior, not assume it.

### Item 2 — zero-wire-parasitics switching term

- **Quantify**: ours `power --vcd
  tests/designs/gcd/power/gcd.vcd` legs at parasitic
  modes {default zero-wire, `--parasitics placement`,
  `--spef tests/designs/gcd/gcd.rcx.spef`} (each ×2 `cmp`) + OR
  probe legs on `power_vcd_check.tcl` variants {as-committed,
  `+ estimate_parasitics -placement`, `+ read_spef
  gcd.rcx.spef`} (each ×2, filtered-stdout compare). Microbench
  power goldens (`mb`, `mbw`, `mba`, `mbs`) run as committed
  context.
- **Decision rule**: `bounded-fixable` only if the measurement
  isolates a *bounded* cap/model defect (e.g. a per-direction or
  driver-cap asymmetry) that a small diff corrects toward OR
  under the *same* parasitic mode. If the residual is "zero-wire
  mode has no wire cap while OR always estimates one" — a mode
  difference — it is `named-residual-sharpen` (name the wire-RC
  model gap and its measured share of the switching delta).
  Matching OR's DEF-estimated parasitics inside zero-wire mode
  is a feature, not a fix.

### Item 3 — state-weighted `when` leakage attribution

- **Quantify**: (a) arithmetic check on the committed gcd group
  table — does `ours_comb_leak − (or_comb_leak + or_clock_leak)
  ≈ 0`? If yes the gcd +23 % is purely the clock-group
  attribution shift (mid-tree clock cells land Combinational —
  the residual already named at `power.rs` group_of), not a
  `when`-weight error. (b) mbw committed golden: state-weighted
  `when` leakage already verified ~1e-7 %-class — cite the
  measured residual from a test run. (c) if a residual survives
  the arithmetic check, decompose per-instance via `power
  --json` `instances[].leakage_w` (no OR per-instance exists —
  group-level + ours-side attribution only).
- **Decision rule**: `bounded-fixable` only if a `when`-weight
  formula defect is isolated *and* moves a watt column beyond
  tolerance. Group-attribution or sub-floor magnitude →
  `named-residual-sharpen` (fold into the clock-network
  attribution residual) or `out-of-scope`.

### Item 4 — per-pin/per-net annotation gap (`s_full` `y`)

- **Quantify (no legs)**: committed `mba.activity.reference.json`
  `s_full`: port `y` = `{3e6, 0.25, vcd}` per-pin vs its driver
  `u_xor/X` = `{6e6, 0.47, propagated}`. Our per-net model
  resolves net `y` to the driver value (strict-equal to OR's
  propagated per-pin values — asserted by the committed test).
- **Decision rule**: `out-of-scope` — expected verdict. The
  divergence is a pin-read vs net-value semantic; `report_power`
  consumes the net/driver value in *both* tools, so no watt
  column can move (the `s_full` group asserts already pass).
  Matching would require a per-pin activity model — unbounded.
  If measurement somehow shows a watt impact, re-open as
  `bounded-fixable` candidate.

### Item 5 — `unknown`-net `prob_one: Some(0.0)` / `when` semantics

- **Quantify**: new fixture `mbwu` (mbw variant: ebufn `u_t.A`
  driven by an ungrounded dfxtp+inv feedback cone — the
  mba-proven `unknown {0,0}` mechanism in *both* models; ports
  `clk`/`teb`/`z`; VCD annotates `teb`/`z`/`clk` only, never the
  `A` net). Ours leg: `power --vcd mbwu.vcd --json`. OR legs:
  container probe — `read_vcd` + `report_power` +
  `get_property` on `u_t/A`, `u_t/TE_B`, `u_t/Z` +
  `report_activity_annotation` (×2 compare). The measured OR
  internal/leakage on `u_t` is decomposed under hypotheses
  {when-weight = 0, = 1−0 = 1, = OR-printed prob, = marginal
  product} to name OpenSTA's actual `when` weight on `unknown`.
- **Decision rule**: `bounded-fixable` if OR's measured weight
  differs from ours *and* the delta moves `u_t`'s internal_w
  beyond print precision with a one-place code change (e.g.
  `prob_one` representation or `eval_when` unknown handling).
  Otherwise `named-residual-sharpen` (record OR's measured
  semantics verbatim) — the fixture + probe numbers are the
  deliverable either way.

### Item 6 — unmeasured precedence choices

- **Quantify**: OR probe legs on committed `mba` (no new
  fixture): (a) `user`-vs-dump — `set_power_activity
  -input_ports [all_inputs]` + `read_vcd mba_ports.vcd`, read
  port sources; (b) `-pins`-vs-`-input_ports` — both set on
  overlapping/divergent pins, read sources + annotation split;
  (c) duplicate `-pins` — two `set_power_activity -pins` calls
  on the same pin with different values, last-wins check. Each
  probe emits `get_property` ACT rows + `report_activity_annotation`
  + `report_power`; ×2 filtered-stdout compare.
- **Decision rule**: compare OR's measured order against our
  recorded choices (`activity.rs` seed order: Constant → Clock →
  Global → User(`-pins`) → User(`-input_ports`) → Annotated →
  Input → propagation → Unknown; `-pins` beats `-input_ports`;
  last `-pins` call wins per-pin-map insert). Any measured
  mismatch that would change resolved activity on a real
  override mix → `bounded-fixable` (seed-order or map-insert
  change + new golden session to pin it). All-match → the item
  *closes*: measured-equal-to-chosen, recorded in census,
  verdict `out-of-scope` (no residual left) — the choices were
  "unmeasured", now they are measured and confirmed.

### Item 7 — `user`-under-`input N` accounting

- **Quantify (no legs)**: committed golden `s_input_ports`
  `report_activity_annotation` split `{input: 2, unannotated:
  41}` (per-pin basis) vs the same golden's per-pin
  `get_property` sources (`user` on `a`/`b`) vs our per-net
  `origin_counts` `{user: 2, ...}` asserted in
  `test_activity_defaults_mba_matches_opensta`.
- **Decision rule**: `out-of-scope` — expected. OpenSTA's split
  bucket labels user-set pins `input` while its own per-pin
  source says `user`; ours reports `user` per net. Identical
  activity values (strict asserts pass), zero watt impact —
  a reporting-shape difference.

## 3. Phase-B selection gate

Phase B runs **iff** ≥1 item verdicts `bounded-fixable`. Among
candidates, select the single best by, in order:

1. **Magnitude vs tolerance** — largest normalized exceedance
   (measured delta / tolerance bound).
2. **Mechanism boundedness** — smallest, most localized diff.
3. **Control risk** — prefer the candidate whose golden movement
   is smallest and whose prove-red is cleanest.

Ties → the lower inventory number. At most one fix ships; every
other `bounded-fixable` item is demoted to
`named-residual-sharpen` with its measured magnitude recorded —
the census table shows the demotion explicitly.

## 4. Measurement independence

- Legs for different items may share artifacts (the gcd power
  JSONs serve items 2 and 3; the picorv32 control serves item 1
  and Phase-B gating) but each item's census row cites only the
  legs that measure *its* semantics.
- No leg result may be reused across verdict categories: an
  item-2 number cannot close item 3.
- Failed/divergent legs are recorded in `docs/results.md`
  (including `cmp` failures and container probe errors) — never
  averaged or dropped.

## Files

- `kurena/tasks/n7-residual-sweep/design/` — this document only.
- No code, fixture, or doc files touched by this document.
