# Steps — implementation order

One commit per logical unit (repo rule: commit as soon as a unit is
complete and green). Phase A is docs+data only — no version bump.

## Phase A (trajectory census, measurement only)

1. **Tree state**: `git status` clean; `git log --oneline -3`
   sanity. Design docs (this set) already committed by the pipeline.
   `picorv32.placed.def` present (gitignored, seeded).
2. **Instrumented build**: `git apply /tmp/n7ag-instr.patch` (verify
   with `git apply --check` first; reconstruct per
   `instrumentation.md` §1 if absent), add the `.traj.tsv` hunk per
   `instrumentation.md` §2, `git diff > /tmp/n7it-instr.patch`,
   `cargo build -p grus-eda` (debug).
3. **Output-invariance proof**: unpatched vs patched `power --json`
   `cmp` on picorv32 **and** gcd (patched run with
   `GRUS_MODEL_DUMP` set so the traj hunk is active). Any diff → the
   hunk is not read-only; fix before proceeding.
4. **Legs** per `measurement.md` §2: picorv32 L0, S1024, S2048;
   gcd G0. Two processes per leg; `cmp` every artifact pair
   (`.json`, `.traj.tsv`, `.census.tsv`, `.nets.tsv`,
   `.summary.txt`).
5. **Consistency gates** per `measurement.md` §3: L0 census scalars,
   traj prefix-consistency across legs, L0 finals ==
   `picorv32.activity.ours.tsv`. Any failure → stop and fix.
6. **Trajectory table**: run the join heredoc
   (`measurement.md` §4) → write `design/trajectory.tsv`; run the
   classification heredoc (`measurement.md` §5) → write
   `design/classification.md`. Review ~5 rows by hand against the
   raw dumps.
7. **Verdict**: apply `preregistration.md` §6 to the rollup; record
   `iteration-semantics` / `fixed-point-gap` / `mixed` (+ the
   density-only qualifier if applicable) in `classification.md`.
8. **Docs**: `docs/results.md` entry (legs, gates, runtimes,
   aggregates, verdict, join commands verbatim); `docs/status.md`
   N7 row updated to the outcome.
9. **Revert**: `git apply -R /tmp/n7it-instr.patch`; `git status
   --short` must show **no `crates/` changes** (unless Phase B is
   entered). Commit design data + docs.
10. **Gates**: `cargo test --workspace --profile verify`;
    `cargo clippy --workspace --all-targets -- -D warnings`.

## Phase B (only on `iteration-semantics`/`mixed`+mechanism)

11. Run the evaluation legs (`phase-b.md`) on the still-patched
    binary; pick the winner per the selection rule.
12. If a winner qualifies (`s ≥ 0.20`, all vetoes pass): implement it
    as real code in `activity.rs` (no env gate); rebuild **unpatched**
    (revert instrumentation first — the shipped change must not
    depend on it).
13. Re-run picorv32 + gcd `power --json` ×2 (`cmp`), recompute `s`
    same-session; run `test_n7_power_decomposition`,
    `cargo test -p grus-eda-core --lib power`,
    `cargo test -p grus-eda-core --test irdrop`.
14. Feed moved → regenerate E8 ours artifacts with the release
    binary (`phase-b.md` §Landing); golden moved → prove-red
    mutation → re-pin → green.
15. Version bump (patch) in `Cargo.toml` + `Cargo.lock`, same commit
    as code+docs.
16. `docs/results.md` + `docs/status.md` (+ `roadmap.md` if needed);
    commit code+version+docs together.

## Measurement-only landing (`fixed-point-gap` / no qualifier)

17. No `crates/` change, no version bump. `docs/results.md` entry +
    sharpened named residual in `docs/status.md`; design docs
    committed. Run the verify gates to prove the tree is clean.

## Files

- `kurena/tasks/n7-cyclic-iterate/design/` — this document set +
  `trajectory.tsv` + `classification.md` (verdict recorded there).
- `crates/grus-eda-core/src/activity.rs` — ephemeral patch (reverted)
  then the single Phase-B change.
- `crates/grus-eda-core/tests/` — golden re-pins with prove-red,
  Phase B only.
- `tests/designs/gcd/`, `tests/designs/picorv32/` — regenerated E8
  ours artifacts, Phase-B feed-move only.
- `Cargo.toml`, `Cargo.lock` — Phase-B version bump only.
- `docs/results.md` — always. `docs/status.md` — always.
  `docs/roadmap.md` — only if its text changes.
