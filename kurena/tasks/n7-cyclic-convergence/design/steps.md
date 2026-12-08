# Steps — implementation order

## Phase A (measurement only)

1. **Write the ephemeral instrumentation patch** to
   `crates/grus-eda-core/src/activity.rs` per `phase-a.md` §1.2:
   `GRUS_CYCLIC_DUMP` per-sweep log + candidate census + SCC census +
   `GRUS_CYCLIC_MAX_SWEEPS`/`ORDER`/`DAMP`/`INIT` overrides. Save as
   `/tmp/n7-cyclic-instr.patch`. `cargo build -p grus-eda` (debug).
2. **L0 baseline** on picorv32 and gcd (`measurement.md` §2): dump +
   `power --json` ×2 (`cmp` determinism). Record the per-sweep shape,
   census, SCC mix, and `inst_feed_total_w`.
3. **Sweep legs** S1024, S2048, S8192 on picorv32 (+ gcd control on
   S2048 only — gcd converges at 34 sweeps so cap legs are no-ops
   there; run S2048 once to prove it).
4. **Order legs** O-seqfirst, O-netid on picorv32.
5. **Damping legs** D05, then D05-S2048 (the discriminator) on
   picorv32. D025 only if D05 shows `s > 0.20` at 512.
6. **Init leg** I-keepfill on picorv32.
7. **Decomposition** `test_n7_power_decomposition -- --nocapture` on
   the L0 build (and on any build whose code path differs — the test
   recomputes `estimate_power`, so it reflects env overrides only if
   the test process sees them; env vars are process-local, so run the
   test with the same `GRUS_CYCLIC_*` env for per-leg group tables, or
   rely on `power --json` group totals for legs and the test only for
   L0 — decide and record which).
8. **Census post-pass** (`measurement.md` §4): join unconverged net
   ids to instance/pin/cell/function/topo/SCC; produce the §2 tables.
9. **Evaluate the verdict gate** (`decision.md`): compute `s` per leg,
   apply the pre-registered rules, record `iteration-scheme` or
   `model-mismatch`.
10. **Revert the patch**; `git status --short` must show no `crates/`
    changes. Record the revert in `docs/results.md`.

## Phase B (only on `iteration-scheme`)

11. Implement the single winning change from `phase-b.md` as real code
    (no env gate) in `activity.rs`.
12. `cargo build -p grus-eda`; re-run picorv32 + gcd `power --json`
    ×2 (`cmp`), `test_n7_power_decomposition`, and the microbench lib
    tests. Compute before/after `inst_feed_total_w` and `s`.
13. If the feed moved: regenerate the E8 ours artifacts
    (`phase-b.md` §Controls) with the release binary; run
    `cargo test -p grus-eda-core --test irdrop`.
14. If any golden moved: prove-red mutation → update golden → green
    (`verification.md`).
15. Version bump (patch) in `Cargo.toml` + `Cargo.lock`, same commit.
16. `docs/results.md` entry + `docs/status.md` N7 row (+ `roadmap.md`
    if needed); commit code+version+docs together.

## Measurement-only landing (on `model-mismatch`)

17. No `crates/` change. `docs/results.md` entry with all legs +
    verdict; `docs/status.md` N7 residual sharpened (candidates +
    mechanism class); design docs committed. Run the verify gates to
    prove the tree is clean.

## Files

- `kurena/tasks/n7-cyclic-convergence/design/` — this document set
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
