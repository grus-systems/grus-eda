# steps — implementation order, verification, commits (rev 2)

Scope: the post-review fix-up on top of landed `39e4065`. Two
commits: (1) `AttachStats` instrumentation + the ordering pin +
stats assertions, (2) docs revisions with the measured census.
No BEFORE baseline is needed — the counters did not exist before;
the census legs run once, post-change, and `prov_committed == 0`
is the prediction to confirm (`stats.md` §1, `overview.md` "What
the census must answer").

Preconditions: HEAD = `39e4065` (mechanism landed, verify green);
working tree clean except `kurena/tasks/drt-provisional-attach/
design/`; `dev` = `c2862b6`. Do not reset, rebase, or `git add -A`.

## Step 1 — Instrumentation + pins (commit 1)

Per `stats.md` and `tests.md`:

1. `AttachStats` struct + `AddAssign`/`add` (~L230, next to
   `IterStat`).
2. `try_pin_paint`: `stats`/`foreign` params; count sites —
   `foreign_pooled` after sort, `prov_painted` + `*foreign` on the
   pooled-paint path; total `*foreign` contract on all returns.
3. `route_one_net`: `stats` param; `elem_foreign` vec; `Some(e)`
   arm writes both; `Reject` arm counts `prov_rejected` + resets;
   `prov_committed` counted on the `Routed` path only (after the
   `stub_blocked` early return).
4. `route_prepared`: per-iteration `attach_iter`; hard arm passes
   `&mut` directly; soft arm per-attempt `st` in the outcomes
   tuple + serial fold; `drt: attach iter={it} …` line inside the
   existing `if timing` block (soft iters only, matching
   `drt: iter`).
5. `probe.rs`: `AttachStats` import + throwaway arg.
6. Test call sites (~L6094, ~L7258, ~L7875, ~L7932): mechanical
   `&mut AttachStats::default()`; `fx_paint` internal locals;
   `test_provisional_attach_records_collision` stats assertions.
7. New pin `test_try_pin_paint_provisional_k_foreign_ordering`
   per `tests.md` §1 — run the prove-it-red flip (sort key without
   `score`) during development, restore, note in commit message.
8. `cargo test --workspace --profile verify` — expect **zero**
   digest/literal/golden movement (observational diff); any move
   is a bug, not a re-pin.
9. `cargo clippy --workspace --all-targets -- -D warnings`.
10. Commit 1: mechanism-neutral instrumentation + pins —
    conventional message (`feat:`/`chore:` per repo log style),
    explicit paths, agent trailer. No `Cargo.toml` bump (unmerged
    branch, `v0.17.1` unshipped, no functional change — rationale
    in the body).

## Step 2 — Census measurement

11. gcd (foreground, fast): `GRUS_DRT_TIMING=1 cargo test
    --profile verify -p grus-eda-core --test drt
    test_maze_census` — capture the `drt: attach` lines, sum the
    four counters across soft iters; also `test_unrouted_probe_gcd`
    for completeness (its route leg prints the same lines).
12. picorv32 (hours — detached, release binary):
    `cargo test --release -p grus-eda-core --test drt
    test_maze_census_picorv32 -- --ignored --nocapture` with
    `GRUS_DRT_TIMING=1` (add `GRUS_DRT_MEM=1` only if RSS is being
    re-reported — not required this round). Record summed
    `foreign_pooled`/`prov_painted`/`prov_rejected`/
    `prov_committed` + the per-iter lines if informative.
    **The probe leg is not re-run**: probe occupancy carries no
    `Net`/`Pin` marks ⇒ counters are structurally 0 there, and the
    route digest is unchanged ⇒ the probe decomposition recorded
    in `docs/results.md` still stands.
13. Cross-check: `prov_committed` must be 0 on both designs
    (flat `iter_prov` ⇒ invariant held). Nonzero ⇒ stop, that is
    a mechanism bug — report, do not reword.

## Step 3 — Docs (commit 2)

Per `docs.md` — all edits land in the existing 2026-11-30
`docs/results.md` entry (unmerged branch, revise in place; do
not append a second entry for the same ticket):

14. `docs/results.md`: rewrite the headline claim and the
    `neg_attach_stub` residue paragraph to the precise form;
    insert the attach-census numbers per design; update the
    Residuals paragraph (the "not separately instrumented" sentence
    is now stale — replace with the measured population verdict
    per `overview.md`'s three cases).
15. `docs/e6-drt.md`: the three missing updates — constants-table
    note, probe-paragraph occupancy-marks sentence, unrouted
    `Unattachable` parenthetical. Then re-check every `docs.md`
    e6-drt.md bullet against the file (the rev-1 miss was an
    unverified checklist — verify, don't assume).
16. `crates/grus-eda-core/tests/drt.rs`: doc-comment reword per
    `tests.md` §3 with the measured census numbers.
17. `docs/status.md`: read the v0.17.1 entry — update only if it
    repeats the overclaim or the "not instrumented" residual;
    otherwise untouched.
18. Commit 2: `docs:` — explicit paths.

## Step 4 — Final verify

19. `cargo test --workspace --profile verify`
20. `cargo clippy --workspace --all-targets -- -D warnings`
21. `tests/designs/generate_drt_ours.sh gcd` +
    `check_drt_ours.sh gcd` — expect empty `git diff` (proof the
    observational diff moved nothing); record the run in
    `docs/results.md` "What ran".

`max_verify_attempts = 3` bounds the self-fix loop. Triage:
implementation bug → fix code; stale literal → cannot happen
(route is byte-identical — a moved literal IS a bug); environment
→ report.
