# steps — commit plan and verification

One feature, landed as three commits: mechanism+unit pins, integration
pins+digest moves, docs+goldens+numbers. Version bump rides commit 1
(functional change, AGENTS §5).

## Commit 1 — `feat:` ResHist mechanism

`model.md` + `api.md` in full: consts, `ResKey`/`ResHist`/`cells`,
`MazeConfig.res_hist_step`, `edge_cost`/`extend_once`/`route_one_net`/
`probe_collisions`/`record_hits`/`route_prepared` changes,
`probe.rs` + `main.rs` propagation, `--res-hist-step` CLI arg,
`Cargo.toml` 0.16.1 → 0.17.0, maze.rs internal unit pins from
`tests.md` §1.

Verify before commit:

- `cargo test --workspace --profile verify` — green. Expect
  `GCD_ROUTE_DIGEST` to fail **here** if Enabled routing already
  diverges — that is the mechanism working; do NOT re-pin in this
  commit (pins land in commit 2 with their capture runs named).
  If the digest does *not* move, proceed — commit 2's step-off
  divergence test decides whether that's a finding.
- `cargo clippy --workspace --all-targets -- -D warnings` — clean.
- `cargo build --release -p grus-eda` — needed for commit-3 legs.

If verify-profile runtime is prohibitive mid-work, the focused loop
is `cargo test -p grus-eda-core --lib drt::maze` (internal pins) +
`cargo test -p grus-eda-core --test drt test_maze_census` — but the
workflow pair must pass before commit.

## Commit 2 — `test:` integration pins and digest re-pins

`tests.md` §2–3: `GCD_OCC_OFF_DIGEST` capture (pre-change base via
`git worktree`/stash — do this **before** commit 1 lands if not
already captured; the base tree is the ticket's merge-base),
`GCD_ROUTE_DIGEST` re-pin with run named in comment, step-off
divergence test, `ResHist` Sync assertion.

Verify: same workflow pair; the new tests must be green, and the
prove-it-red break-check (`tests.md` §1) is run and recorded in the
commit body.

## Commit 3 — `docs:` measurement record and goldens

Run `measurement.md` in order — K2 sweep legs are the long pole
(picorv32 ×4 detached); gcd legs and the determinism spot-check fill
the waits. Then:

- `docs/results.md` dated entry per `docs.md`
- `docs/e6-drt.md` §7 + `docs/status.md` per `docs.md`
- golden regen per `measurement.md` §6 — **only after** the chosen
  step is final (sweep may move `RES_HIST_STEP`; if it does, that is
  a small `fix:`/`feat:` amend or a follow-up commit *before* this
  one — goldens must reflect shipped constants)
- `kurena/tasks/drt-res-hist/design/` docs are already committed
  with the pipeline (they ride whichever commit lands them — keep
  them out of the code commits' diffs if the pipeline stages them
  separately; they are artifacts, not product code)

Verify: workflow pair + `check_drt_ours.sh gcd` green; entry numbers
transcribed from actual run logs — never synthesized (E0 rules).

## Failure paths

- **Digest doesn't move on gcd AND divergence test can't be made to
  fail**: the mechanism may be inert on available fixtures — check
  `res_hist.pricing()` is actually reached (iter-2+ `edge_cost`
  calls with nonempty map). If truly inert, that's a design defect
  to report, not a test to weaken.
- **K2 sweep shows step=4 best but commit-1 already pinned goldens
  at 8**: reorder — land the constant change first, regen after.
  Plan order in steps assumes sweep happens before commit 3.
- **`commit=` regression >2×**: apply `measurement.md` §5 fallback
  (a) before reporting; (b)/(c) are reviewer-decision items named
  in results.md.
- **Plateau rises**: §2.4 escalation — report, do not ship the
  mechanism silently; results.md names the displacer as next step.
