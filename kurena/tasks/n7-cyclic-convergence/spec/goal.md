# n7-cyclic-convergence: attribute and fix the picorv32 cyclic-activity overshoot

`perf-activity-cyclic` (v0.18.4) retired the cyclic-phase wall
time (~15.3 s → ~1.1 s) but froze the iterate at the 512-sweep
cap — and named the residual explicitly: picorv32
`inst_feed_total_w` ours **1.689834e-2 W** vs OpenSTA
**1.439582e-2 W**, a **−17.4 %** delta (ours above), with
**5,922 `cyclic_unconverged`** candidates at the cap.

The profile (`docs/results.md` 2026-12-04 entry) shows the
iterate is *not* oscillating — `max_rel_dd` decays
1.0 → 9.5e-3 and `mean_rel_dd` 9.9e-2 → 1.6e-3, still ~4
orders above the 1e-9 change-test floor, decaying too slowly
for any safe early bound. `dirty_next/live ≈ 0.93` — nearly
the whole live set rewrites every sweep. 6,538 live
candidates (4,973 comb / 1,565 seq), 23 topo levels,
62 unique expr shapes. The gcd control converges in 34
sweeps.

The question this ticket answers: **is the sweep-512 iterate
the wrong fixed point** (convergence scheme/ordering issue —
fixable) **or the right fixed point of a different model**
(activity semantics differ from OpenSTA's — needs model
work, likely out of scope)?

## Phase A — attribution (required first)

1. Characterize the non-convergence: per-sweep delta series,
   whether the iterate is monotone-decaying, oscillating in
   a subset, or plateaued; identify *which* candidates stay
   dirty (the 5,922 — comb vs seq, which topo levels, whether
   they form SCCs/cycles in the activity graph).
2. Compare iteration semantics against the OpenSTA-measured
   outputs we have (golden `inst_feed_total_w`, per-instance
   power CSVs from `generate_irdrop_ref.sh` / N7 fixtures) —
   without reading OpenSTA source (GPL boundary). Determine
   whether OpenSTA's feed is consistent with *fewer* sweeps,
   a different update order (levelized vs our order), damping,
   or a different activity model entirely (e.g. how
   `internal_power`/`switching` contributions enter the feed).
3. Test cheap hypotheses on picorv32 (bounded, output-
   measuring): sweep-count sweep (512 → 1024/2048 — does the
   delta shrink toward OpenSTA or plateau?); update-order
   variants (topo-level order vs current); damping/averaging
   (x_{k+1} = α·new + (1−α)·old). Each is a measurement leg,
   not a commit — record numbers in the design doc.
4. Verdict gate: **model-mismatch** (no iteration tweak
   closes the gap → named residual, measurement-only) vs
   **iteration-scheme** (a bounded change closes a
   meaningful share → Phase B).

## Phase B — bounded fix (conditional)

Only if Phase A names an iteration-scheme cause: one bounded
change (sweep cap raise with convergence evidence, order fix,
or damping) that moves `inst_feed_total_w` toward the OpenSTA
feed **without** regressing gcd (34-sweep control must stay
bit-identical or provably equivalent) or the IR-drop per-pin
bounds (E8 gate: strict `max(5%, 1 mV)` on all four maps).

## Measurement

- picorv32 `power --json` `inst_feed_total_w` vs OpenSTA
  1.439582e-2 W (primary); `cyclic_unconverged` count;
  sweep wall-time must not regress meaningfully (the
  v0.18.4 win is banked — a slower-but-accurate iterate needs
  explicit justification).
- gcd control: `inst_feed_total_w` delta +0.5 % must not
  regress; DEF/JSON determinism byte-identical where the
  model is unchanged.
- E8 IR-drop `irdrop.rs` gate must stay green (the feed feeds
  the mesh solve — accuracy changes propagate).

## Hard constraints

- OpenSTA is GPL — **no source reading**; use golden outputs
  and published descriptions only.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green; golden re-pins need prove-red.
- Determinism: identical JSON across 2 processes.
- Version bump per repo rules if routing/power output changes.

## Files

- `crates/grus-eda-core/src/activity.rs`, `power.rs` (fix)
- `crates/grus-eda-core/tests/` (goldens, N7 decomposition test)
- `docs/results.md`, `docs/status.md`, `docs/e8-irdrop.md` or
  the power doc of record (find it — likely `docs/e9` or a
  power section; design doc names it)
- `Cargo.toml` if version bump applies
