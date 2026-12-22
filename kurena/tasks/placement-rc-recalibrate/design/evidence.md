# placement-rc-recalibrate — before/after evidence design

All evidence is gathered **before** the constant flip, from
gitignored `runs/` artifacts — the flip commit then only needs to
cite numbers already measured. Two anchors validate the pipeline:
the `pd-shipped` STA leg must reproduce the committed
placement-rc-model residuals bit-for-bit, and the join counts must
hit the committed anchors.

## Pre-flip sequence

Run from the worktree root; release binary required
(`cargo build --release -p grus-eda` and
`cargo test --release -p grus-eda-core --no-run` for the emitters).

1. `cargo test --release -p grus-eda-core placement_tree_probe_dump
   -- --ignored --nocapture`
   → `estimate.{gcd,picorv32,jpeg}.jsonl` + `.meta.json`.
   `w_pf`/`c_pf` are α/κ-free — output is identical pre/post flip.
2. `python3 tests/designs/emit_placement_tree_probe.py join gcd`
   `join picorv32` `join jpeg --surface ours`
   `join jpeg --surface ref`
   → `joined.*.jsonl` + `.summary.json`. Hard gates: cap_join
   269 / 6,744 / 46,568 (jpeg gated on `ours`; `ref` cross-checks).
   Missing inputs fail loudly with regeneration hints (placed
   DEFs via `generate_ref.sh`, jpeg surfaces via the sibling
   `jpeg-guide-accuracy-probe` worktree — both present here).
3. `python3 tests/designs/emit_placement_tree_probe.py calibrate`
   → `calibration.json` ×3 + `calibration.grid.jsonl`.
   Reproduces the committed winners ((1.04, 5.7e-5) @ 0.1383 for
   pd); any drift means the joined inputs differ — stop and
   diagnose, do not proceed.
4. `sweep` box + fine with `--promote` (sweep.md) → refined winner
   in `calibration.json`'s `pd` entry.
5. `cargo test --release -p grus-eda-core
   placement_tree_probe_emit -- --ignored --nocapture`
   → `<d>.pd.placement.spef` (refined winner),
   `<d>.pd-shipped.placement.spef` (old `CALIBRATED`), plus the
   rsmt SPEFs (unused — emit is unconditional). **Must run before
   the flip**: `pd-shipped` reads Rust `CALIBRATED`.
6. `python3 tests/designs/emit_placement_tree_probe.py sta gcd
   pd-shipped` and `sta gcd pd`; same pair for `picorv32`
   → `sta.<d>.<ctor>.json` (per-endpoint `est − routed` slack
   deltas; `--spef`-mode STA is binary-independent).
7. `python3 tests/designs/emit_placement_tree_probe.py report`
   → Q1/Q2 markdown. Q2's `pd` column = refined winner (promoted
   `calibration.json`), `pd@shipped` = old constants (script
   mirror, still pre-flip) — the before/after cap-spread table
   falls out directly.

## Shard table requirements (`docs/results/2026-12.md` entry)

Acceptance demands the refined sweep table and explicit
before/after evidence. The entry carries:

- **Refined sweep**: both grid invocations verbatim (bounds,
  steps, point counts, runtime), the winner `(α*, κ*)`, its
  committed-score value, and the top-10 table per pass — enough
  to audit the argmin and any flat-valley margin.
- **Cap-ratio spread before/after** (report Q2, per case-surface):
  `pd@new` vs `pd@old` columns — n, median, p10, p90, max,
  p90/median. jpeg.ours and jpeg.ref are both reported; jpeg's
  clock-class tail caveat from the prior entry carries over.
- **STA slack before/after** (sta phase, gcd + picorv32):
  `delta_max_slack_ns` median/mean/p90 for `pd-shipped` vs `pd`,
  plus min_slack summary. Expected shape from the prior entry's
  own-fit column: picorv32 median ~0.261 → ~0.145 ns; gcd both
  within noise. `pd-shipped` must reproduce 0.008755 / 0.261224 —
  a mismatch means the emit path drifted, stop and diagnose.
- **jpeg/gcd non-regression statement**: explicit per-case
  verdict — jpeg on cap-ratio metrics only (no STA leg exists;
  say so), gcd on both axes.
- **Anchor/provenance block**: join counts, calibrate reproduction
  (0.1383 / runner-ups), input file stamps (the probe already
  records sha256 in summaries), runtime notes, what was not run
  (same exclusions as prior entries).

## Guardrail → ship decision

Compare `pd@new` vs `pd@old` per case-surface and the STA deltas:

- picorv32 slack median improves materially toward ~0.145 ns
  (pre-registered criterion 1).
- jpeg.ours / jpeg.ref / gcd show no regression beyond noise on
  cap-ratio median/total/spread and gcd slack (criterion 2).
- If the score-argmin breaches the guardrail, apply sweep.md's
  winner rule — constrained argmin or shard-justified divergence;
  the shard records which and why.

Post-flip sanity (cheap, optional but recommended): re-run
`report` — `pd` and `pd@shipped` columns should now be identical
(the script mirror was updated to the shipped constants),
confirming mirror sync.
