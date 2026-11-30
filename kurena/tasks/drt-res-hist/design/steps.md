# steps — continuation, verification, and re-card

This is the remaining plan after wip checkpoint `0686813`. The
mechanism, pins, measurements, docs, and gcd goldens are already
committed. Do **not** redo measurements; do **not** implement the
ship-posture change or the §2.4 displacer before the card decision.

## Step 0 — Preconditions

- Confirm HEAD contains `0686813` (plus any committed design-doc
  revision) and the working tree has no unexpected code changes —
  only the `kurena/tasks/drt-res-hist/design/` artifacts may differ.
  Do not reset, rebase, or `git add -A`.
- Treat `docs/results.md`'s 2026-11-30 `drt-res-hist` entry as the
  measurement of record (`measurement.md`).

## Step 1 — Verify the checkpoint

Run the workflow commands in `workflow.toml` order:

1. `cargo test --workspace --profile verify`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --release -p grus-eda-core sta` (`sta-regression`,
   `runner = "eda"`)

Rules:

- `test-workspace` is the long pole; let it finish. `max_verify_attempts
  = 3` bounds the self-fix loop.
- `sta-regression` needs the `eda` host capability (release build +
  OpenSTA/OpenROAD via the cached LibreLane container). If it fails on
  environment (container/PDK/artifacts missing), capture the exact
  error and report it — do not mark the ticket verified and do not
  silently skip.
- Do not rerun `grus-eda drt` sweep/base legs or
  `generate_drt_ours.sh`/`check_drt_ours.sh` for measurement. The only
  exceptions are the contingent re-captures in Step 4.

## Step 2 — Failure triage

For every verify failure, name the root cause before touching a pin:

- **Implementation bug** (Disabled-invariance, determinism,
  `demand(h)`/`cells` arithmetic, hard-mode read/update leak): fix
  `crates/grus-eda-core/src/drt/maze.rs` minimally; add or adjust a
  pin only if the fix needs one. `GCD_OCC_OFF_DIGEST` failing is
  always this class — the Disabled route must stay byte-identical.
- **Stale literal after a legitimate change** (only possible if a
  verify fix changes route output): re-capture through the committed
  scripts/tests, update the literal, and name the run in the comment —
  the `GCD_ROUTE_DIGEST` comment convention. Never hand-edit a digest
  or golden number.
- **Environment/infra** (missing PDK, seeded `tests/designs/`
  artifacts, Docker/Colima, `sta` container): report the exact
  failure; do not convert it into a code change.
- **Unrelated pre-existing failure**: verify against the merge-base
  before claiming it is unrelated; if it reproduces there, record it
  in `docs/results.md` as a residual and do not fix it in this ticket.

If a fix changes routed output, regenerate only the affected committed
artifact via `tests/designs/generate_drt_ours.sh <design>` +
`check_drt_ours.sh <design>` and re-run the focused test that failed.

## Step 3 — Commit fixes

- One logical fix per commit, Conventional Commits in English, staged
  by explicit path (never `git add -A`), with the agent trailer.
- Version stays `0.17.0` unless the card splits the posture change
  into a separate releasable unit; a posture flip inside this
  unmerged feature does not need a second bump.
- If verify is green with no changes, make no commit — the checkpoint
  is already the implementation.

## Step 4 — Re-card

Present `kurena show drt-res-hist` output with:

- verify results (all three commands, pass/fail, and any fixes),
- the measurement-of-record pointer (`docs/results.md` 2026-11-30
  entry),
- `decision.md` §1 ship posture and §2 §2.4 escalation, verbatim as
  the open questions.

Do not resolve either silently. In particular:

- Do not implement the displacer rip-up (`e6-negotiation.md` §2.4) —
  it is follow-up scope.
- Do not change `RES_HIST_STEP`, `MazeConfig::default()`, or
  `--res-hist-step`'s default before the card decides `decision.md`
  §1.

## Step 5 — Contingent post-decision paths

Only after the card approves:

- **Keep `RES_HIST_STEP = 4` default**: no code change. Append the
  recorded ship-posture decision to `docs/results.md` (and a clause in
  `docs/status.md` if the residual wording changes). Accept that the
  gcd `iter_prov` tail rise and the picorv32 infeasibility are the
  named residuals.
- **Disabled-by-default**: make the disabled default explicit and
  consistent — `MazeConfig::default().res_hist_step`,
  `--res-hist-step` default, and the const/default relationship must
  agree; keep the K2 pick `4` discoverable for opt-in and for
  `test_res_hist_step_divergence` (which must compare an enabled step
  vs `0`, not default-vs-`0` if the default becomes `0`). Then
  re-capture the gcd Enabled step-0 route digest/probe literals/golden
  through the committed scripts — expected to return to the
  pre-res-hist base, but prove it, do not assume — and re-run verify.
  picorv32 remains deferred unless a feasible leg exists.
- **Coarser quantum / cost cap**: do not implement in this ticket.
  File it as follow-up scope with the picorv32 infeasibility evidence;
  any cap/quantum change needs its own sweep before it can be a ship
  posture.

## Files

Same superset as `overview.md` §Files — Step 5 may narrow or widen it
only after the card decision:

- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/src/drt/probe.rs`
- `crates/grus-eda-core/tests/drt.rs`
- `crates/grus-eda/src/main.rs`
- `Cargo.toml`
- `Cargo.lock`
- `docs/results.md`
- `docs/e6-drt.md`
- `docs/status.md`
- `tests/designs/gcd/gcd.drt.ours.reference.json`
- `tests/designs/gcd/gcd.drt.ours.routed.def`
- `tests/designs/picorv32/picorv32.drt.ours.reference.json`
- `kurena/tasks/drt-res-hist/design/`
