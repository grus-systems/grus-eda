# steps — ordered work packages and commit plan

Phase A is measurement-only; Phase B is conditional on
decision.md §1.3/§2. Commands run from the worktree root
(`/Users/q0tzly/dev/github.com/grus-systems/grus-eda/.kurena/wt/drt-router-quality-scoping`).
`RUN` = `tests/designs/picorv32/runs/drt-quality-scoping`;
`E7WT` = the e7-antenna-refresh sibling worktree (probes.md);
`PDK_ROOT` default `~/.ciel`.

## WP0 — pre-flight + artifact bootstrap (no commit)

Per probes.md: verify `picorv32.routed.def` sha256_16 ==
`9f5bf14bee45454a`; verify + copy the sibling ours DEF (sha256
must == `cc96fe38a035446d542d8337a4f5f5306a65714f0a9a4b55e0c8a9c974f89dc8`,
5,380,125 B) and `runs/drt-ours/picorv32.drt.ours.log` into
`$RUN/sibling/`. Mismatch → emit fallback
(`generate_drt_ours.sh picorv32` detached ~12 min, then
`check_drt_ours.sh picorv32`); sha still differing → stop
(route drift). Verify decomposition inputs (`picorv32.guide`,
`picorv32.placed.def`, the three reference JSONs, the s4
`NW|` extract, TLEF/LEF). `cargo build --release -p
grus-eda`. No docker needed.

## WP1 — census script + legs C1–C7 ×2 (commit C1: script)

1. Write `tests/designs/route_quality_census.py` per legs.md
   §L1+L2 — `antenna_decompose` imports, DEF census, C1–C7
   aggregations, pin-point/HPWL parsers, detour table, C2
   integrity anchors.
2. Prove it can fail (AGENTS lesson 7): feed the oroute DEF as
   `--ours-def` once → integrity anchors must abort; restore.
   Also break one wirelength anchor deliberately → abort;
   restore.
3. gcd smoke on the committed pair.
4. picorv32 legs of record ×2 → `cmp` `census.picorv32.run{1,2}`
   `.json`/`.md`.
5. Record runtimes.

## WP2 — test-side dumps + leg runs (commit C2: test code)

1. Add `test_quality_scoping_census_picorv32{,_s4}` + the
   `IS|`/`CQ|`/`PQ|`/`PQW|`/`PW|` print helpers to
   `crates/grus-eda-core/tests/drt.rs` per legs.md §L3b/L4 —
   read-only folds over `leg.route`/`leg.attach`/`leg.join`/
   `leg.db`; doc comments in sibling style (posture argv,
   exact run command, `--exact`-filter note, what each line
   means, the `commit_iter` last-attempt caveat).
2. `cargo test --workspace --profile verify` + clippy green
   (the new tests are `#[ignore]`d — they must not run in the
   default suite).
3. Detached legs: default posture (~12 min route + ~4 min probe
   + dumps), then s4 posture (~52 min total — the committed
   postb1 log records `finished in 3136.17s`, route_ms
   3,079,742) — sequential to avoid rayon contention;
   `/usr/bin/time -l` each.
4. Cross-validate: s4 `route_digest` ==
   `PICORV32_S4_ROUTE_DIGEST`; default `route_digest` recorded +
   pinned post-measure (legs.md §route_digest anchors); s4 `PW|`
   wall reads == committed `NW|` columns on sampled pins;
   `IS|` aggregates == committed `iter_progress`/`iter_prov`.
   Any divergence → determinism finding, stop.

## WP3 — trajectory legs + rip-up/floor tables (commit C3: script + results)

1. `grus-eda drt --max-iters {1,2,4} --no-self-drc` ×2 runs
   each, detached (~45 min total — legs.md L3c) →
   `iter<N>.run{1,2}.{def,log}`; `cmp` DEF pairs.
2. `route_quality_census.py --single-def` per trajectory DEF →
   `census.iter<N>.run<R>.json`; build the always-routed join +
   wirelength/met2+ trajectory table.
3. `floor_spotcheck.py` ×2 per frame (s4 primary sample from the
   committed `NW|` log; default analog from the `PW|` dump) →
   `cmp` `spot.*.run{1,2}`.
4. Assemble C7 commit-iteration layer census + rip-up
   participation + trajectory corroboration + spot-check
   tally into `design/run-record.md` tables.

## WP4 — verdict (in run-record.md; commit C4)

1. Apply decision.md §1.3 to the measured class tests:
   record each PASS/FAIL + effect size, the dominance outcome.
2. Write the four hypothesis verdict lines (decision.md §1.4)
   with numbers.
3. **Gate**: `mechanism-named:<class>` → WP5; else → WP6
   measurement-only.

## WP5 — Phase B (conditional; commit C5)

Only on `mechanism-named` AND a bounded candidate surviving
phase-b.md's disqualifiers (decision.md §2). Sequence per
phase-b.md "Phase B probe legs": implement →
`generate_drt_ours.sh picorv32` detached →
`check_drt_ours.sh picorv32` (committed JSON regenerated —
expected diff only) → census re-run on the new DEF → metric
moves as predicted → prove-red → version bump in the same
commit → full gate. Any invariant breach → revert, record the
failed arm in run-record.md, land measurement-only.

## WP6 — docs + gate (commit C6)

Per docs.md: `docs/results.md` dated entry (ours vs OpenROAD
numbers per axis, class-test table, verdict, Phase-B outcome,
runtimes), `docs/e6-drt.md` outcome section, `docs/status.md`
E6 row + item 1 + Last-updated prepend; `design/run-record.md`
completed (commands, wall times, sha256s, sampled-pin list,
verify arms, deviations). Then `cargo test --workspace
--profile verify` + `cargo clippy --workspace --all-targets --
-D warnings`.

## Commit plan

| # | contents | trigger |
|---|---|---|
| C1 | `tests/designs/route_quality_census.py` | WP1 script + prove-red + cmp-clean runs |
| C2 | `crates/grus-eda-core/tests/drt.rs` dump tests | WP2 test code green (ignored legs not run in suite) |
| C3 | `tests/designs/floor_spotcheck.py` + leg artifacts consumed | WP3 classifier + spot tables cmp-clean |
| C4 | `design/run-record.md` (verdict + tables + hypothesis lines) | WP4 verdict recorded |
| C5 | Phase B diff (conditional) — `crates/` fix + version bump + regenerated goldens | only on `mechanism-named` + bounded fix |
| C6 | `docs/results.md`, `docs/e6-drt.md`, `docs/status.md` | all numbers final |

Measurement-only path = C1+C2+C3+C4+C6 (no `crates/` `src/`
change, no version bump, committed goldens untouched; the C2
test-file change is test-side and carries no bump per the
`drt-jpeg-residual-census` precedent).

## Failure / stall protocol

- Emit fallback needed and picorv32 route exceeds window →
  ours-side legs pending with repro commands; land oroute-side
  tables + pending note; never fabricate.
- Script `cmp` divergence → determinism finding; stop before
  committing tables.
- Census integrity anchor fails (wirelength/via vs committed
  `def_metrics`/`variants` references, violating sets vs
  `antenna_per_net`, unrouted vs `ours_router.unrouted`) →
  parser/drift finding; stop, record.
- Test-leg route divergence (digest/assert) → determinism
  finding; stop.
- s4 leg cannot complete in window → leg 4 lands on the
  default-posture analog sample only, limitation recorded;
  never a silent scope shrink.
- Phase B invariant breach → revert to measurement-only;
  failed arm recorded in run-record.md.
- Permission-needed operations: none expected (no installs,
  no billable ops, no push, no container) — batch any surprise
  into the final list.
