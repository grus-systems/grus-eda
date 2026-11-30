# steps — implementation order, verification, commits

Two commits: (1) census instrumentation + unit/integration pins,
(2) measurement legs + `docs/results.md` entry. No BEFORE baseline
exists — the census is new; the census legs run once, post-change,
and the byte-identity pins (`GCD_ROUTE_DIGEST`,
`GCD_OCC_OFF_DIGEST`, `iter_prov`/`iter_progress` literals, goldens)
are the "nothing moved" proof.

Preconditions: clean tree except `kurena/tasks/drt-attach-refusal-census/`;
record `git rev-parse HEAD` and `git status` in the first commit
message context if the branch moved. Do not reset, rebase, or
`git add -A`.

## Step 1 — Types + plumbing (commit 1a, may fold into 1)

1. `maze.rs`: census types per `model.md` §1 — `AttachCensus`,
   `AttachPinRecord`, `AttachPinOutcome`, `AttachElemKind`,
   `AttachRefusal`, `AttachAbsent`, `AttachSkips` (+ `name()` /
   `counts()`), `pub(crate) AttachAttemptCensus` alias +
   `AttachPinTally`, private `fold_attach_census`.
2. `route_one_net`: new `census` param; eager `NotAttempted` mark
   after `let m`; `Reject`-arm `reject` increments.
3. `try_pin_paint`: new `census` param; `tally` fetch; skip-site
   splits + histogram increments; outcome writes on all three
   return paths; `tally.immovable` increments at both
   `Immovable` arms.
4. `route_prepared`: `attach_census` map; hard arm + soft arm
   per-attempt maps + folds; `(RouteDb, AttachCensus)` return;
   `GRUS_DRT_TIMING` summary line.
5. `route_nests_with_progress` → 3-tuple; `route_nets` `.1`;
   `main.rs` destructure; `route_prepared` test caller
   destructure; `probe.rs` import + throwaway arg.
6. `maze.rs` `mod tests` call sites (~L6181, ~L7346, ~L8013,
   ~L8078) + `fx_paint` census param — mechanical.
7. `cargo test --workspace --profile verify` — expect **zero**
   digest/literal/golden movement; any move is a bug.
8. `cargo clippy --workspace --all-targets -- -D warnings`.

## Step 2 — Unit + integration pins (commit 1b or same commit)

Per `tests.md`:

9. `maze.rs` unit pins: `try_pin_paint`-level outcome/histogram
   pins via `fx_paint`; `route_one_net`-level `NotAttempted` /
   `RejectExhausted` / last-wins pins; the
   `skips.tried + skips.immovable == consumed_*` invariant assert.
10. `tests/drt.rs`: `RoutedLeg.attach` via
    `route_nests_with_progress`; `test_attach_census_gcd` (crosstab
    print + coverage/`hard`-flag/neg_attach_stub literal asserts);
    `test_unrouted_probe_picorv32` extended with the same join
    (ignored leg).
11. Prove-it-red per `tests.md` §5 — record the flip in the commit
    message (E0 rule 7).
12. Re-run step 7–8.

Commit message(s): conventional (`feat:`/`chore:` per repo log),
explicit paths, agent trailer; note "no `Cargo.toml` bump —
unmerged branch, instrumentation + tests only, no functional
change" (same rationale as `drt-provisional-attach`).

## Step 3 — Measurement legs

13. **gcd** (foreground, fast):
    `GRUS_DRT_TIMING=1 cargo test --profile verify -p grus-eda-core
    --test drt test_attach_census_gcd -- --nocapture` — capture the
    crosstab + skip-breakdown prints and the `drt: attach-census`
    summary line. Also `test_maze_census` for the digest/iter
    literals (should be untouched).
14. **picorv32** (hours — detached, release):
    `cargo test --release -p grus-eda-core --test drt
    test_unrouted_probe_picorv32 -- --ignored --nocapture` with
    `GRUS_DRT_TIMING=1` — the shared leg routes once (~46 min),
    probe ~4 min; the crosstab prints at the end. One leg is
    enough unless the design needs A/B.
15. Cross-checks before writing results:
    - `census_missing == 0` on both designs.
    - every joined record `hard == true` (unrouted nets' last
      attempt is always the hard iter).
    - `prov_committed == 0` still (Mechanism B inert — the
      `drt: attach` lines confirm).
    - gcd/picorv32 `neg_attach_stub` row fractions sum to the row
      total; per-reason fractions computed for `docs.md`.

## Step 4 — Docs (commit 2)

16. `docs/results.md` dated entry per `docs.md` — cross-tab,
    per-reason `neg_attach_stub` fractions, explicit verdict +
    named follow-up ticket(s) or "exhausted".
17. `docs/e6-drt.md` — the instrumentation paragraph (if kept).
18. `tests/drt.rs` doc comments — update the probe-test comments
    to reference the census join where they discuss
    `neg_attach_stub`.
19. Commit 2: `docs:` — explicit paths.

## Step 5 — Final verify

20. `cargo test --workspace --profile verify`
21. `cargo clippy --workspace --all-targets -- -D warnings`
22. `tests/designs/generate_drt_ours.sh gcd` +
    `check_drt_ours.sh gcd` — expect empty `git diff`; record the
    run in `docs/results.md` "What ran".

`max_verify_attempts = 3` bounds the self-fix loop. Triage:
implementation bug → fix code; stale literal → cannot happen
(route is byte-identical — a moved literal IS a bug); environment
→ report.
