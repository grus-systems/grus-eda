# n7-model-semantics — decision (pre-registered)

One question, answered with measured numbers in `docs/results.md` and
this file's outcome section. **This gate is fixed before any leg runs.**

## Q — which activity-model element carries the picorv32 comb-feed overshoot?

`n7-cyclic-convergence` proved the overshoot is a property of the
iterated map's fixed point, not the iteration scheme. This ticket asks
which *element of the map* differs from OpenSTA's semantics closely
enough to account for it.

### Definitions (fixed before any leg runs)

- `ours_base` = picorv32 `inst_feed_total_w` ours at the shipped
  configuration on this ticket's instrumented build — cap 512,
  topo-then-netid order, undamped, `{0,0}` init, `ff` clip at `f_clk`,
  unknown-supplies-`{0,0}` (expected `1.689834e-2 W`; **re-measured,
  not assumed** — the L0 leg produces it).
- `opensta` = `1.439582e-2 W` (committed `inst_power_feed` /
  `components.tsv` total in `picorv32.irdrop.reference.json`; asserted
  feed-sum-consistent by `load_design`).
- `gap = ours_base − opensta` (positive — ours is above; expected
  `2.50252e-3 W`, the same convention as `n7-cyclic-convergence`;
  recomputed from the measured `ours_base` and recorded).
- `s_leg = (ours_base − ours_leg) / gap`. `s > 0` = toward OpenSTA;
  `s < 0` = away. Deterministic output ⇒ any nonzero `s` is real; the
  threshold guards against shipping a behavior change for a
  negligible move. **Identical formula to the previous ticket — the
  `s` values are directly comparable to its leg table.**
- **Measurement cap**: every variant leg runs at the shipped
  `CYCLIC_MAX_SWEEPS = 512` unless it is a persistence-discriminator
  leg (`legs.md`). Iteration is not the variable under test.
- **Meaningful share**: `s ≥ 0.20` at cap 512 (closes ≥ 20 % of the
  gap). Below that the residual stays named and the ticket lands
  measurement-only.

### Attribution requirement (what "the element carries it" means)

`s ≥ 0.20` at cap 512 alone is **not** sufficient — the
`n7-cyclic-convergence` D05 leg showed a variant can move the 512
iterate toward OpenSTA while converging to the *same* high fixed
point (truncation-point cosmetics). A qualifying leg must additionally
pass the **persistence discriminator**: the same variant re-run at
`GRUS_CYCLIC_MAX_SWEEPS = 2048` must keep `s ≥ 0.20`. Rationale: the
base iterate *rises* with cap (512 → 1.6898e-2, 2048 → 1.9084e-2,
8192 → 1.9529e-2), so a variant whose map genuinely moved its fixed
point toward OpenSTA stays low at 2048 (`s` grows or holds), while a
variant that only perturbed transient dynamics climbs back toward the
base trajectory (`s` collapses toward ≤ 0). If `s(512) ≥ 0.20` but
`s(2048) < 0.20`, the leg is recorded as **iterate-shift —
disqualified**, and counts as evidence *against* that element carrying
the fixed-point gap.

Borderline clause: if `s(512) ≥ 0.20` and `0.10 ≤ s(2048) < 0.20`, one
S8192 leg is the tie-break — the variant qualifies iff `s(8192) ≥
0.20`. (Mirrors the previous ticket's conditional-leg structure.)

### Verdict gate

| Phase-A outcome | verdict | action |
|---|---|---|
| ≥1 variant leg with `s(512) ≥ 0.20` **and** persistence `s(2048) ≥ 0.20` (or the S8192 tie-break) **and** gcd control green on that leg **and** runtime veto passed | **`element-named`** | Phase B: ship the single best qualifying variant (`phase-b.md` selection rule); verdict records element class, variant, and `s` values |
| Legs reach `s(512) ≥ 0.20` but all fail persistence; **or** no leg reaches `s(512) ≥ 0.20`; **or** the only movers are iterate-shifts | **`model-mismatch-deepened`** | measurement-only landing: `docs/results.md` legs + sharpened named residual in `docs/status.md` naming the surviving carrier element(s) and the measurement that would discriminate next; no `crates/` change, no version bump |
| A leg qualifies on `s` but gcd `power --json` is not `cmp`-clean **and** not provably equivalent, or `inst_feed_total_w` delta leaves the +0.5 %-class | that leg is **disqualified**; verdict falls to the remaining legs (or `model-mismatch-deepened` if none survive) | record the disqualification in `docs/results.md` |
| Legs diverge / non-deterministic / instrumentation corrupts the map (L0 census fails the consistency check) | **stop** | fix instrumentation or record the leg as failed; do not verdict on corrupt data |

A jacobi win names the **update-order coupling** element (iteration
machinery, not a per-gate model rule) — still `element-named`; Phase B
ships the order change under identical controls since it is one
bounded `activity.rs` change.

### Tie-breaks inside `element-named`

1. Prefer qualifiers with `s(512) ≤ 1.0` (the variant does not push
   `inst_feed_total_w` *below* OpenSTA — crossing the reference by a
   wide margin is not a better answer); among them the **largest**
   `s(512)` wins. If every qualifier has `s(512) > 1.0`, ship the
   **smallest** `s(512) > 1.0` — the weakest change that still clears
   the bar. `phase-b.md` applies this rule verbatim plus the
   gcd-equivalence and runtime vetoes.
2. A model-element leg (clip / unknown / comb) is preferred over a
   jacobi leg at equal `s` (within 0.05) — the ticket's scope is model
   semantics; jacobi is the fallback element.

### What would falsify each verdict

- `element-named` falsified if the shipped variant's after-run `s`
  drops below 0.20 on re-measurement (same session, same build) —
  revert and re-verdict.
- `model-mismatch-deepened` falsified if a later ticket's model change
  moves `inst_feed_total_w` — the residual text must name the
  surviving mechanism class precisely enough to be checkable, plus
  the next discriminating measurement (pre-registered candidate: a
  per-pin OpenSTA *activity* probe on SCC pins via the committed
  `pico_act_probe.tcl` pattern — `get_property <pin> activity` returns
  `<density/s> <P(1)> <source>` and is runnable inside the librelane
  container; extending it from 11 pins to a deterministic SCC sample
  would produce the first per-pin activity golden).

## Outcome

**`model-mismatch-deepened`** — measurement-only landing; no
`crates/` change, no version bump. All legs deterministic
(two-process `cmp`-clean `power --json`; gcd control green —
jacobi legs land a last-ulp-different converged gcd fixed point,
~1e-9 relative, recorded).

| leg | `s(512)` | persistence | reading |
|---|---|---|---|
| A-clip-off | diverged (6.78e78) | — | failed leg; clip load-bearing |
| A-clip-k8 | −23.478 | S2048 −31.092 (exploratory) | clip is a suppressor, not carrier |
| A-jacobi | +0.253 | S2048 **−0.852** | iterate-shift — disqualified |
| A-unknown-fair | −0.117 | — | away |
| A-unknown-seed | −0.120 | — | away |
| A-comb (probe) | +0.000 (post-pass) | — | diagnostic only |

No leg reaches `element-named`. The A-comb probe (C1: 19.6 % of
4,513 still-moving comb candidates reconvergent in-set; C2: 8/16
samples enumerated, `ΔS_i` to 0.25 and ~4–5-order `P` misses on
reconvergent cones, bidirectional) leaves the comb
prob/sensitivity map's local-marginal independence assumption as
the surviving carrier class — named residual sharpened in
`docs/status.md`; next discriminator pre-registered: per-pin
OpenSTA activity golden via `pico_act_probe.tcl` on a
deterministic giant-SCC sample.

## Files

- `kurena/tasks/n7-model-semantics/design/` — this document set.
- `docs/results.md` — leg numbers + verdict record.
- `docs/status.md` — residual text (both verdicts update it).
- `crates/grus-eda-core/src/activity.rs` — Phase B only.
- `Cargo.toml`, `Cargo.lock` — Phase B version bump only.
- `tests/designs/{gcd,picorv32}/` — Phase B feed-move artifact
  regeneration only.
