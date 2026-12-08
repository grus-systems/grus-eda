# n7-cyclic-convergence — decision (pre-registered)

One question, answered with measured numbers in `docs/results.md` and
this file's outcome section.

## Q — is the sweep-512 overshoot an iteration-scheme or a
model-mismatch problem?

### Definitions (fixed before any leg runs)

- `ours_base` = picorv32 `inst_feed_total_w` at L0 (expected
  `1.689834e-2 W`; re-measured, not assumed).
- `opensta` = `1.439582e-2 W` (committed `inst_power_feed` /
  `components.tsv` total; asserted `cmp`-stable by
  `load_design`).
- `gap = ours_base − opensta` (positive — ours is above).
- `s_leg = (ours_base − ours_leg) / gap`. `s > 0` = toward OpenSTA;
  `s < 0` = away. Deterministic output ⇒ any nonzero `s` is real; the
  threshold guards against shipping a behavior change for a
  negligible move.
- **Meaningful share**: `s ≥ 0.20` (closes ≥ 20 % of the 2.50252e-3 W
  overshoot). Below that the residual stays named and the ticket lands
  measurement-only — a < 20 % move does not justify a version bump,
  golden churn, and E8 artifact regeneration.

### Verdict gate

| Phase-A outcome | verdict | action |
|---|---|---|
| ≥1 bounded leg with `s ≥ 0.20` **and** gcd control green **and** E8 gate green **and** runtime veto passed | **`iteration-scheme`** | Phase B: ship the single best qualifying change (`phase-b.md` selection rule) |
| No leg reaches `s ≥ 0.20`; **or** sweep legs show `s < 0` growing with cap (fixed-point direction confirmed); **or** the only movers are model elements (clip / unknown-input / per-gate map) | **`model-mismatch`** | measurement-only landing: `docs/results.md` legs + sharpened named residual in `docs/status.md`; no `crates/` change, no version bump |
| Sweep legs `s ≈ 0` (plateau) but an order/damping leg reaches `s ≥ 0.20` | **`iteration-scheme`** | Phase B on that leg — cap is not the lever, order/damping is |
| Sweep legs `s > 0` (cap truncation was hurting) | **`iteration-scheme`** | Phase B on the smallest qualifying cap **with convergence evidence** (`cyclic_unconverged` materially reduced) — unexpected given the 20k point; investigate before trusting |
| Legs diverge / non-deterministic / instrumentation corrupts the map | **stop** | fix instrumentation or record the leg as failed; do not verdict on corrupt data |

### Tie-breaks inside `iteration-scheme`

1. Largest `s` among qualifiers wins; `phase-b.md` §Selection rule
   applies the gcd-equivalence and runtime vetoes.
2. If B1 (cap raise) and a B2–B4 leg both qualify, prefer the one with
   the larger `s`; if within noise of each other, prefer B1 **only**
   when it also reduces `cyclic_unconverged` (convergence evidence),
   else prefer the smaller behavioral delta.
3. A leg that qualifies on `s` but leaves gcd not `cmp`-clean **and**
   not provably equivalent is disqualified unless it is the only
   qualifier — then the equivalence argument goes in `docs/results.md`.

### What would falsify each verdict

- `iteration-scheme` falsified if the shipped change's after-run `s`
  drops below 0.20 on re-measurement (same session, same build) —
  revert and re-verdict.
- `model-mismatch` falsified if a later ticket's model change moves
  `inst_feed_total_w` — the residual text must name the mechanism
  class precisely enough to be checkable.

## Outcome

**Verdict: `model-mismatch`** — measurement-only landing (2026-12-08,
docs/results.md entry of the same date). Every leg's `power --json`
was produced by two separate processes and is `cmp`-clean — the gcd L0
second process was a follow-up rerun on the same instrumented binary
(dump prefix `.dump3`); gcd S2048 control byte-identical.

Measured `s` values (gap = `ours_L0 − opensta` = 2.50252e-3 W):

| leg | `cyclic_unconverged` | ours `total_w` | `s` |
|---|---|---|---|
| L0 (512, topo-then-netid, α=1, `{0,0}`) | 5,922 | 1.689834e-2 | 0 |
| S1024 | 5,868 | 1.815321e-2 | −0.501 |
| S2048 | 5,859 | 1.908388e-2 | −0.873 |
| S8192 | 5,854 | 1.952900e-2 | −1.051 |
| O-seqfirst | 5,922 | 1.689611e-2 | +0.001 |
| O-netid | 5,939 | 1.729777e-2 | −0.160 |
| D05 (α=0.5, cap 512) | 5,981 | 1.529040e-2 | +0.643 |
| D05-S2048 (α=0.5, cap 2048) | 5,938 | 1.767490e-2 | −0.310 |
| I-keepfill | 5,904 | 2.612239e-2 | −3.686 |

Gate application:

- Sweep legs show `s < 0` **growing with cap** — the iterate rises
  away from OpenSTA (fixed-point direction confirmed; consistent
  with the 20k-sweep 1.9727e-2 W point). B1 disqualified.
- Order legs neutral-to-worse — B2 disqualified.
- D05 clears `s ≥ 0.20` but **fails the B3 discriminator**: the gain
  does not survive D05-S2048 (`s` → −0.310, still 5,938
  unconverged) — under-relaxation only samples an earlier point on
  the same rising trajectory. Cap-truncation cosmetics, not a
  scheme fix. B3 disqualified.
- I-keepfill strongly negative — B4 disqualified.
- O-jacobi / D025 conditional legs not run: their triggers did not
  fire (coupling direction irrelevant; damping falsified).

Attribution recorded in docs/results.md: one 6,061-node
sequential-feedback SCC holds 95.9 % of still-moving candidates and
99.9 % of the per-instance power divergence; the Combinational
group feed overshoots OpenSTA by +44.7 % (Sequential +5.9 %). The
iterates are consistent with a fixed point of the
`{prob_one, eff_toggles}` map ~+37 % above OpenSTA — an estimate
extrapolated from still-rising iterates (S8192 tail ratio 0.99983;
O-jacobi not run) — so the residual is a **model-semantics**
difference (seq-copy clip ratchet / independent-input
prob-sensitivity map / unknown-supplies-`{0,0}` rule), not an
iteration-scheme defect. Phase B does not run; no `crates/` change,
no version bump.

## Files

- `kurena/tasks/n7-cyclic-convergence/design/` — this document set.
- `docs/results.md` — leg numbers + verdict record.
- `docs/status.md` — residual text (both verdicts update it).
- `crates/grus-eda-core/src/activity.rs` — Phase B only.
- `Cargo.toml`, `Cargo.lock` — Phase B version bump only.
- `tests/designs/{gcd,picorv32}/` — Phase B feed-move artifact
  regeneration only.
