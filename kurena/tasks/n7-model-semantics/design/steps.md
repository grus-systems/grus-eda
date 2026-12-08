# Steps — implementation order

## Phase A (measurement only)

1. **Tree-drift check + patch**: `git diff 47e668f..HEAD -- crates/`
   (expect empty — record). Write the ephemeral `GRUS_*` patch to
   `crates/grus-eda-core/src/activity.rs` per `phase-a.md` §1
   (knobs + census + jacobi + conditional comb probe); save as
   `/tmp/n7-model-instr.patch`. `cargo build -p grus-eda` (debug).
2. **L0 baseline** on picorv32 and gcd (`measurement.md` §2): dump +
   census + `power --json` ×2 (`cmp`). Verify the consistency gate:
   `cyclic_unconverged = 5,922`, `still_moving = 5,922`, giant SCC
   6,061 members, `ours_base ≈ 1.689834e-2`. Mismatch → stop.
3. **Read the census**: `clip_bound_evals`, `candidates_reading_unknown`
   splits, giant-SCC membership — decides the A-unknown skip and
   frames the clip legs' expected null/non-null.
4. **Required model legs** on picorv32 (+ gcd control each):
   A-clip-off, A-clip-k8, A-jacobi.
5. **A-unknown legs** (iff census readers > 0): A-unknown-fair,
   A-unknown-seed (+ gcd each).
6. **Persistence discriminators**: for every leg with `s(512) ≥
   0.20`, run V-`<name>`-S2048 (+ gcd); borderline `0.10 ≤ s(2048) <
   0.20` → V-`<name>`-S8192. Optional S2048 for `s(512) ≤ −0.20`
   legs (max 2, exploratory).
7. **Evaluate the verdict gate** (`decision.md`): compute `s` per leg,
   apply persistence + gcd + runtime rules, record `element-named` or
   `model-mismatch-deepened`.
8. **A-comb probe** (iff step 7 leaves the gap unexplained):
   `GRUS_MODEL_COMB=1` leg on picorv32 — C1 census + C2
   exact-enumeration (+ gcd control for the power run).
9. **Decomposition** `test_n7_power_decomposition -- --nocapture` on
   the L0 build (per-leg group tables come from each leg's JSON
   `groups`; the test is required for L0 and any build whose code
   path differs).
10. **Revert the patch**; `git status --short` must show no `crates/`
    changes. Record the revert in `docs/results.md`.

## Phase B (only on `element-named`)

11. Implement the selected variant from `phase-b.md` as real code (no
    env gate) in `activity.rs`.
12. `cargo build -p grus-eda`; re-run picorv32 + gcd `power --json`
    ×2 (`cmp`), `test_n7_power_decomposition`, and the microbench lib
    tests. Compute before/after `inst_feed_total_w` and `s`; confirm
    `s ≥ 0.20` at cap 512.
13. If the feed moved: regenerate the E8 ours artifacts
    (`phase-b.md` §Controls) with the release binary; run
    `cargo test -p grus-eda-core --test irdrop`.
14. If any golden moved: prove-red mutation → update golden → green
    (`verification.md`).
15. Version bump (patch) in `Cargo.toml` + `Cargo.lock`, same commit.
16. `docs/results.md` entry + `docs/status.md` N7 row (+ `roadmap.md`
    if needed); commit code+version+docs together.

## Measurement-only landing (on `model-mismatch-deepened`)

17. No `crates/` change. `docs/results.md` entry with all legs +
    verdict; `docs/status.md` N7 residual sharpened (surviving
    element(s) + `s` values + next discriminating measurement);
    design docs committed. Run the verify gates to prove the tree is
    clean.

## Files

- `kurena/tasks/n7-model-semantics/design/` — this document set
  (verdict recorded in `decision.md`).
- `crates/grus-eda-core/src/activity.rs` — ephemeral patch (reverted)
  then the single Phase-B change.
- `crates/grus-eda-core/src/power.rs` — Phase B only if a diagnostic
  is unavoidable.
- `crates/grus-eda-core/tests/` — golden re-pins with prove-red, Phase
  B only.
- `tests/designs/gcd/`, `tests/designs/picorv32/` — regenerated E8
  ours artifacts, Phase B feed-move only.
- `Cargo.toml`, `Cargo.lock` — Phase B version bump only.
- `docs/results.md` — always. `docs/status.md` — always (residual
  text). `docs/roadmap.md` — only if N8 text changes.
