# decision — pre-registered verdict gate and Phase-B eligibility

This file is written **before** the decomposition tables are
examined. It fixes the gap faces, the mechanism classes, the
metrics, the thresholds, the dominance rule, and the conditions
under which Phase B may ship a fix. Deviating after seeing the
tables requires a recorded reason in the run record and a
re-review of this file, not a silent re-gate.

## 1. Verdict gate (pre-registered)

### 1.1 Gap faces and denominators

The router-quality gap has two faces; every class metric names
which face it prices.

- **Face W — wire quality on routed nets.** Denominator: the
  **common routed set** = nets carrying wire geometry in *both*
  DEFs. ours routed = 4,930 of 6,744 guided; OpenROAD baseline
  routed = 6,744. The common set is expected to be all 4,930
  ours-routed nets (the census verifies membership and reports
  any divergence); OpenROAD-only nets (≈1,814 + unguided io)
  enter only as context rows, never in a ours-vs-oroute
  comparison. ours' 1,814 unrouted nets carry no wire geometry
  and cannot enter Face-W ratios.
- **Face U — unrouted residual.** Denominator: the **3,188
  failed pins** of ours' 1,814 unrouted nets
  (`unrouted_kinds NoPath=2111 Unattachable=1077`, committed
  `ours_router` block). OpenROAD's routed DEF has zero unrouted
  guided nets, so the gap is ours' whole residual.

Classes are mechanism-level, not per-net labels: a net can
suffer two mechanisms, so the gate scores each class on its own
primary metric rather than force-assigning units.

### 1.2 Class tests

Each class has exactly one primary metric, a PASS threshold,
and an effect size `e` used only for dominance ordering. All
metrics are deterministic functions of the leg outputs
(`legs.md`); "common set" and "failed pins" are §1.1.

| class | face | primary metric | PASS threshold | effect size `e` |
|---|---|---|---|---|
| `layer-allocation` | W | `Δshare` = ours met2+ wirelength share − oroute met2+ share on the common set, wirelength-weighted, percentage points. met2+ = {met2,met3,met4,met5} (`LOW_PLUS_UPPER`); shares are of total routed wirelength on {li1,met1..met5} | `Δshare ≥ +8.0pp` | `e = Δshare / 8.0` |
| `detour-quality` | W | `ratio` = median per-net detour ratio (DEF wirelength / HPWL pin-point bound) ours ÷ oroute on common nets with HPWL > 0 and ≥2 resolved pin points | `ratio ≥ 1.15` | `e = ratio / 1.15` |
| `ripup-churn` | W+U | `late_share` = wirelength share of common-set nets whose final commit iteration ≥5 (of 8), and `Δmet2` = their met2+ wirelength share − the met2+ share of nets committed on iteration 1 | `late_share ≥ 15%` **and** `Δmet2 ≥ +8.0pp` | `e = max(late_share/15, Δmet2/8)` |
| `floor-is-real` | U | `eff_floor` = (`geom_floor_pins` + `spot_frac` × `pocket_analog_pins`) / 3,188, where `geom_floor_pins` = `geom_pocket`+`geom_obs_sealed`+`geom_off_track`+`geom_no_in_region`+`geom_disjoint` failed pins (default-leg probe census; **`geom_met3_bridge` excluded** — it is a guide-shape residual, reported as its own sub-class, not an immovable wall), `pocket_analog_pins` = default-leg `neg_wave*` pins whose recorded wall reads are all immovable kinds (legs.md §L4 definition, cross-checked against the s4 `pocket_geometric` class), `spot_frac` = the **default-frame** spot-check's `immovable_seal`/20 (the frame `pocket_analog_pins` is drawn from; the s4 frame's fraction is reported alongside — a >20pp divergence is a recorded finding) | `eff_floor ≥ 50%` | `e = eff_floor / 50` |

`diffuse` is the fifth verdict, not a scored class.

Threshold rationale (fixed now, not tuned later): +8pp is a
material layer-mix shift (the antenna tail measured +36pp on
violating pins; all-net exposure should be smaller); 1.15× is a
median detour inflation a competitive router would notice;
15%/8pp for rip-up-churn matches the "late-pass upper-layer
concentration" mechanism the spec hypothesises; 50% effective
floor is the majority claim `floor-is-real` actually makes.

`floor-is-real`'s ceiling is deliberately narrow — stated now,
not discovered later: `geom_floor_pins` is pinned at **73** by
the committed default-leg census (`geom_pocket`=73, every
other `geom_*` class 0 — `geom_met3_bridge`'s 466 are excluded
by definition), and `pocket_analog_pins` ≤ 1,528 (the
`neg_wave`+`neg_wave_obs_frontier` population; the 44
`neg_wave_unattributed` pins carry no wall read and cannot be
analog). Even at `spot_frac` = 1.0 the metric caps at
(73+1,528)/3,188 ≈ **50.2%** — PASS requires essentially the
entire eligible population to be analog *and* a clean sweep of
the sample. That is the honest price of the majority claim;
the class is expected to fail and the decomposition stands as
the named residual either way.

### 1.3 Dominance rule

1. Compute all four class tests. A class **PASS**es iff its
   threshold holds; record `e` either way.
2. **Exactly one PASS** → `mechanism-named:<class>`.
3. **≥2 PASS** → let `e_max`/`e_second` be the top two effect
   sizes. If `e_max ≥ 1.5 × e_second` →
   `mechanism-named:<class of e_max>`; else `diffuse`
   (co-dominant mechanisms are a named multi-mechanism
   residual, not a fix target).
4. **0 PASS** → `diffuse`.

`diffuse` lands the decomposition + sharpened residual: no
`crates/` change, no version bump (acceptance Phase-B escape).

### 1.4 Hypothesis verdict lines

Each spec-framing question gets a numeric verdict line in the
run record, independent of the primary class:

1. **Upper-layer overuse** — supported iff `layer-allocation`
   PASSes, or `Δshare ≥ +4pp` with the violating-net met2+
   share split (leg C4) showing the same direction. Refuted as
   *systematic* if `Δshare < +4pp` (a violating-pin-only
   effect is `antenna-tail-local`, reported verbatim).
2. **Worse paths / rip-up artifacts** — supported iff
   `detour-quality` PASSes **or** `ripup-churn` PASSes with
   trajectory corroboration (legs.md §L3c). ours' ~50% lower
   total wirelength makes a detour-quality win unlikely; a
   *negative* result here is itself the named finding
   ("ours routes shorter-but-differently, not longer").
3. **Negotiation pushes survivors onto met3+** — supported iff
   `ripup-churn` PASSes; the commit-iteration layer census
   (leg C7) is the direct evidence, the `--max-iters`
   trajectory (leg L3c) the corroboration.
4. **Floor is real** — supported iff `floor-is-real` PASSes;
   the spot-check sample table (leg L4) is reported verbatim
   either way, including every `self_inflicted` and
   `inconclusive` row.

## 2. Phase-B eligibility (conditional)

Phase B requires **all** of:

- verdict `mechanism-named:<class>`;
- a bounded implementation site already in the codebase —
  candidate sites per class in `phase-b.md` (`maze.rs`
  `edge_cost` layer term, guide-layer penalty read off the
  net's guide join, rip-up ordering in the `bad`-set
  construction, or history-pricing constants-as-code) — no new
  placement/legalization flow, no netlist or component
  insertion, no OpenROAD-source port;
- the fix is expressible as one commit-sized change
  (~50–150 lines per AGENTS §6) with deterministic output;
- any golden/test pin change carries prove-red evidence
  (intentional break → red → restore) per AGENTS §7;
- pre-registered regression gates: picorv32 default posture
  `unrouted ≤ 1814`, `lef_expressible` findings ≤ pinned
  residuals, `drc::antenna` join stays exact vs
  `check_antennas` on the regenerated DEF, gcd control green,
  determinism `cmp`-clean, version bump in the same commit.

Default expectations (not guarantees):

- `layer-allocation` → candidate bounded fix is a per-layer
  wire-cost bias in `edge_cost` (`maze.rs` ~2715: `base` is
  today only `PREF_COST`/`OFF_AXIS_COST`/`VIA_COST` — no
  layer term exists) or a guide-layer penalty for edges above
  the net's `guide_max_metal`; must be evaluated, not assumed.
- `detour-quality` / `ripup-churn` → candidate bounded fix is
  rip-up ordering or negotiated-reroute pricing in the
  iteration loop; evaluate boundedness before committing.
- `floor-is-real` → **no bounded fix is expected**: immovable
  geometry cannot be priced around; unless the spot check
  itself shows the walls are self-inflicted (which would
  contradict the verdict), expect measurement-only.
- `diffuse` → measurement-only landing.

If no candidate satisfies §2, the landing is the decomposition
tables + the sharpened residual sentence for `docs/results.md`,
`docs/e6-drt.md`, `docs/status.md`, and the design run record.
No `crates/` change, no `Cargo.toml` bump.

## 3. Ours-DEF regeneration determinism

Same contract as `drt-antenna-attrib` decision.md §5: Phase A
consumes the sibling-artifact DEF (sha256_16
`cc96fe38a035446d` == committed `input_def_sha_prefix`); a
fallback re-emit whose sha differs is a route-drift stop, not
an attribution input. Phase B makes `--verify` (or an
equivalent two-run `cmp`) mandatory on the regenerated DEF.

## Files

- `kurena/tasks/drt-router-quality-scoping/design/decision.md` —
  this file
- `kurena/tasks/drt-router-quality-scoping/design/legs.md` —
  the instruments every metric consumes
- `kurena/tasks/drt-router-quality-scoping/design/phase-b.md` —
  per-class bounded-fix candidates + disqualifiers
- `kurena/tasks/drt-router-quality-scoping/design/run-record.md` —
  created during implementation with the measured metrics,
  class-test outcomes, and verdict
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md` —
  landing surfaces for either outcome
