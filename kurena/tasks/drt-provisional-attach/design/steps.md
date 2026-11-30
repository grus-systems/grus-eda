# steps — implementation order, verification, commits

Three commits: (1) mechanism + unit pins + version bump (+ any
forced re-pins/goldens if routed output moves — the e2e
determinism test would otherwise fail), (2) docs + `results.md`.
Measurement legs bracket the implementation: BEFORE numbers must
be captured on the base commit *before* source edits land.

Pre-change baseline (this worktree, `c2862b6` = dev merge of
`drt-res-hist` v0.17.0): gcd `unrouted=80` nets / 93 probe pins
(53 `neg_attach_stub` / 36 `neg_wave` / 4 `geom_pocket` at the
v0.16.1-era literals — refresh at step 0), `GCD_ROUTE_DIGEST =
0xb5e6912dae8f0634`, `GCD_OCC_OFF_DIGEST = 0xb774792adf87d13e`.

## Step 0 — Preconditions and BEFORE baseline

- HEAD contains the committed design docs; working tree clean
  except `kurena/tasks/drt-provisional-attach/design/`.
- `dev` = `c2862b6` (`drt-res-hist` merged, v0.17.0).
- Do not reset, rebase, or `git add -A`.

**BEFORE measurement (must precede step 1):**

1. `cargo build --release -p grus-eda-core --tests` — the release
   test binary is the base-commit artifact; later source edits
   cannot contaminate a running binary.
2. gcd legs (fast, foreground): `cargo test --profile verify -p
   grus-eda-core --test drt test_maze_census` and
   `test_unrouted_probe_gcd` — record unrouted census, class
   counts, `route_ms`; `GRUS_DRT_MEM=1` for peak RSS.
3. picorv32 probe leg (hours — detached):
   `cargo test --release -p grus-eda-core --test drt
   test_unrouted_probe_picorv32 -- --ignored --nocapture` on the
   just-built binary. **Stale-assert caveat**: the leg's pinned
   literals (`rep.nets.len() == 1731`, pins `== 3083`) predate
   `drt-attach-probes` (unrouted is now ~2137) — `probe_report_
   lines` prints the full decomposition *before* the asserts fire,
   so the printed table is the measurement and the trailing assert
   failure is expected, not a bug. Record `neg_attach_stub` count
   + negotiation share + full class table for `docs/results.md`.
   If it cannot finish inside the ticket window, record the
   partial/last-known values with the staleness labeled —
   acceptance requires the *attempt* and an honest record, not a
   fabricated number.

## Step 1 — Mechanism (commit 1, part A)

Per `model.md`:

1. `AttachVerdict`/`attach_verdict` helper (§3) — three-way
   classification mirroring `fill_blocked`/`hit_verdict`.
2. `AttachCand` struct (§2) + gather rewrite of `try_pin_paint`:
   Proj gather (filters → adjacency → `scan_stub` → classify →
   `seg_allowed` → pool), Access gather (filters → `pair.default`
   → scans → classify → pool), immovable `tried_arc.insert` (new).
3. Score computation (§4): `occ_term` + gated `res_term` over
   `stub_committed_rect`/via-rect cells, deduped — mirror
   `edge_cost` L1325–1334.
4. Sort `(foreign > 0, score, class, seq)`, paint winner with
   today's paint blocks verbatim (§5).
5. Signature: `try_pin_paint` gains `hist`/`hard`/`mode`/
   `res_hist`; the `'outer` call site passes them (§1).
6. Doc comments: `try_pin_paint`'s header doc rewritten for the
   pooled/provisional contract; `AttachElem` doc gains the
   provisional note.
7. `Cargo.toml` `[workspace.package]` 0.17.0 → 0.17.1 (same
   commit, AGENTS.md §5).

## Step 2 — Unit pins (commit 1, part B)

Per `tests.md` §1 — `test_attach_verdict_classes`,
`test_attach_candidate_ordering` (incl. the inflated-clean
prove-it-red), `test_attach_gating`,
`test_attach_tried_set_discipline`,
`test_provisional_attach_records_collision`. Run each red-check
listed in `tests.md` §4 during development (flip the sort key,
drop the gate, drop the `tried_arc` insert) and restore.

## Step 3 — Verify + re-pin triage (commit 1, part C)

8. `cargo test --workspace --profile verify` — expected moves:
   `GCD_ROUTE_DIGEST`, `test_unrouted_probe_gcd` literals,
   `test_maze_census` counts, possibly `test_res_hist_step_
   divergence` digests, e2e golden tests. Triage each: legitimate
   move (provisional attach changed the route) vs bug. **
   `GCD_OCC_OFF_DIGEST` moving is always a bug** — `Disabled`
   must be byte-identical.
9. Re-pin moved literals to measured values; regenerate goldens:
   `tests/designs/generate_drt_ours.sh gcd` then
   `check_drt_ours.sh gcd`; `git diff` the routed DEF and record
   the delta class in the commit message/results entry.
10. `cargo clippy --workspace --all-targets -- -D warnings`.
11. Commit 1: `feat:` — mechanism + pins + version bump +
    forced re-pins/goldens, explicit paths only.

## Step 4 — AFTER measurement

12. picorv32 probe leg on the new tree (same ignored test,
    release profile) — the before/after pair for
    `neg_attach_stub`; record class table + negotiation share.
    The leg's stale literals (`1731`/`3083`) are re-captured from
    this run per step 14 — that is the re-capture the acceptance
    asks for; the BEFORE values live in `docs/results.md` only
    (they describe the pre-change tree).
13. gcd + picorv32 census/`route_ms`/peak RSS (`GRUS_DRT_MEM=1`)
    and `GRUS_DRT_TIMING=1` hard-iteration wall time — the
    serial-arm watch item from spec §5.3.
14. picorv32 literal re-pins (`tests/drt.rs` ignored-leg asserts)
    land as a small `test:` commit **only** when the AFTER run
    produced the numbers; if the leg is infeasible in the window
    the literals stay stale-and-labeled in `docs/results.md`
    (the `drt-res-hist` precedent) — never hand-write them.

## Step 5 — Docs (commit 2)

Per `docs.md`:

15. `docs/results.md` dated entry — before/after probe
    decomposition, census, `route_ms`, RSS, hard-iter wall time,
    digest/golden moves, residual classes named, verify output.
16. `docs/e6-drt.md` §7 — attach paragraph + Mechanism B
    paragraph + probe-paragraph note.
17. `docs/status.md` — `Last updated` header (v0.17.1) + E6 row
    residual wording.
18. `docs/e6-negotiation.md` — status header: mechanisms A
    (opt-in), B, and the probe prerequisite landed; §2.4
    displacer fallback and §3.4 wave steering remain the named
    follow-ups.
19. Commit 2: `docs:`.

## Step 6 — Final verify

20. `cargo test --workspace --profile verify`
21. `cargo clippy --workspace --all-targets -- -D warnings`
(`sta-regression` is not in this ticket's `## Verify` — the DRT
change does not touch the STA path; if selected anyway, environment
failure is reported, not marked verified.)

`max_verify_attempts = 3` bounds the self-fix loop. Triage per
step 3's rules: implementation bug → fix code; stale literal →
re-capture through committed scripts only; environment → report.
