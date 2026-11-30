# steps — resume from wip `189d6f8`

Rev-2: the implementation and both measurement legs are already
committed in the wip checkpoint. This plan is verification-first;
every phase is ordered so a timeout loses nothing — each edit is
committed the moment it lands.

Preconditions: `git log --oneline -3` shows `189d6f8 kurena: wip
checkpoint` at/near HEAD on `kurena/drt-attach-refusal-census`;
`git status` clean. **Do not** reset, rebase, amend, or
`git add -A`; new work goes in new commits on top of the wip.

Budget: the whole plan is ~30–45 min of wall time (verify dominates).
The 7200 s cap is not a constraint for anything below — and nothing
below re-runs a picorv32 leg.

## Phase A — state assessment (~2 min)

1. Confirm HEAD/tree per preconditions; `cargo check --workspace
   --all-targets` (expect clean — verified at planning).
2. Read the tail of the `drt-attach-refusal-census` entry in
   `docs/results.md` — confirm it ends with the **Residuals /
   follow-ups** paragraph (i.e., the entry was fully written before
   the timeout, not truncated). If truncated, complete it from the
   recorded tables before anything else and commit.

## Phase B — acceptance verify (~25 min, run first so a defect
## surfaces early)

3. `cargo test --workspace --profile verify` — must be green. This
   is the acceptance gate; the entry's "What ran" claim is treated
   as unverified until this passes.
   - Planning-stage evidence it will pass:
     `cargo test -p grus-eda-core --profile verify` ran green at
     planning time (587 lib + 18 drc + 43 drt + 2 irdrop; the 4
     ignored legs incl. both picorv32 legs stay ignored).
   - If a census-related test fails: fix the code, commit the fix
     immediately, re-run the failing scope, then the full gate.
4. `cargo clippy --workspace --all-targets -- -D warnings` — clean.
   (The entry recorded the `--profile verify` variant; run the
   acceptance form. If it flags pre-existing unrelated lints,
   check whether they reproduce on the merge-base before touching
   them — do not widen scope.)

## Phase C — optional completions (each its own commit; skip any
## that threaten the session budget — they are not acceptance items)

5. **picorv32 census literal pins** (`tests.md` §4b): add the
   recorded cell/skip asserts to `test_unrouted_probe_picorv32`.
   Values are transcribed from the committed `results.md` entry —
   do **not** re-run the leg to "confirm" (87 min contended; the
   literals guard future regressions, they do not re-measure).
   Commit as `test:` with explicit path.
6. **`docs/status.md` Last-updated prepend** (`docs.md` §2):
   optional convention parity; one paragraph, flagged for the
   card. Drop it if the diff feels disproportionate.

Commit Phase C edits **immediately** — do not batch them behind
Phase D.

## Phase D — print confirmation (~2 min)

7. `cargo test -p grus-eda-core --test drt --profile verify
   test_unrouted_probe_gcd -- --nocapture` — the `== gcd attach
   crosstab ==` block must reproduce the entry's numbers (53/36/4
   cells; `foreign_gate_off=105`, `not_in_tree=319`, `tried=0`,
   `immovable=0`). If any number moved, a routing input changed —
   stop and investigate before carding; do not edit the entry to
   match.

## Phase E — close out

8. `git status` clean; every change committed with explicit paths
   and the agent trailer. Conventional subjects (`test:`, `docs:`,
   `fix:` as applicable).
9. If `docs/results.md` needs a "What ran" touch-up (e.g., the
   fresh verify counts differ from the recorded claim, or Phase C
   added pins), amend the entry in the same commit as the change
   it describes — never a separate docs-only commit for a
   contradiction fix.
10. Re-card. The card presents: wip implementation + verification
    evidence + the named residuals already in the entry.

## Explicitly NOT doing

- **No picorv32 leg re-run.** The probe leg (~50–90 min) and
  `test_maze_determinism_picorv32` (~92 min, two routes) do not fit
  safely beside verify+clippy, and the data is already recorded.
  The digest residual stays named in `results.md` — per the memo,
  a leg that cannot complete in-session is a named residual, not a
  blocker.
- **No golden leg re-run.** `generate_drt_ours.sh gcd` +
  `check_drt_ours.sh gcd` were already run and recorded
  (byte-identical DEF, `route_ms`-only json diff). Re-running only
  rewrites `route_ms` wall-clock noise into the committed json.
- **No prove-it-red re-run.** Already performed and recorded in
  the entry (the `immovable == 0` conjunct flip and the
  `foreign_gate_off` increment drop both went red, reverted). Only
  re-do it if Phase B forces a code change to the census logic.
- **No version bump, no `Cargo.toml`/`Cargo.lock` touch** —
  unchanged rationale (instrumentation + tests + docs on an
  unmerged branch).
- **No history rewrite** of the wip checkpoint.

## Fallback — if verify cannot complete in-session

Commit whatever Phase C edits exist plus a `docs/results.md`
amendment naming the unrun gate as a residual (which command,
where it stopped, partial output if any), then card anyway. The
memo's rule: partial measurement results committed incrementally +
named residual beats blocking forever. Do **not** mark acceptance
items done that were not run.
