# drt-attach-refusal-census — overview (rev 2: resume from wip)

Spec of record: `kurena/tasks/drt-attach-refusal-census/spec/{goal,acceptance}.md`.
Measurement-only task: attribute every `try_pin_paint` attach refusal
to a concrete per-pin reason, join it per-pin with the `drt::probe`
`RootCause` classification, and report whether attach-side headroom
remains on gcd and picorv32.

## Rev-2 status — this is a resume, not a restart

The first implementation session hit the 7200 s driver cap **after**
the work was essentially complete: wip checkpoint `189d6f8` (HEAD of
`kurena/drt-attach-refusal-census`) carries the full implementation,
all test pins, **both measurement legs' recorded output**, the
`docs/results.md` entry, the `e6-drt.md` paragraph, and the gcd
golden regeneration. The rejection memo's directives map to:

1. **Check what `results.md` already recorded and which legs
   remain** — done at planning time; inventory below. Both legs
   (gcd, picorv32) are recorded; no measurement leg remains.
2. **Commit partial results incrementally** — the wip is already one
   commit; any further edits land as small commits on top. No
   history rewrite (reset/rebase needs explicit permission).
3. **Finish remaining legs, run verify, re-card** — remaining work
   is verification + two optional small completions; all fit in one
   session with large margin.
4. **Named residual rather than blocking** — the picorv32 route
   digest non-recompute is already a named residual in the entry;
   the fallback policy is restated in `steps.md`.

## Wip inventory (verified at planning time, `git show 189d6f8`)

- `maze.rs` (+981): census types (`AttachCensus`, `AttachPinRecord`,
  `AttachPinOutcome`, `AttachRefusal`, `AttachSkips`, …), the
  `route_one_net`/`try_pin_paint` write sites, `fold_attach_census`,
  the `route_prepared` per-attempt maps + `bad`-order merge,
  `route_nests_with_progress` 3-tuple, the `GRUS_DRT_TIMING`
  `drt: attach-census` summary line, 9 `*_census_*` unit pins.
- `probe.rs` (+75): `AttachCrosstab` (incl. `refusal_pin_skips`) +
  `attach_crosstab`, throwaway census arg at its `route_one_net`
  call site.
- `tests/drt.rs` (+131): `RoutedLeg.attach`, `route_fresh` returns
  `(RouteDb, AttachCensus)`, `attach_crosstab_lines` print+assert
  helper, crosstab join inside `test_unrouted_probe_gcd` (literal
  pins) and `test_unrouted_probe_picorv32` (invariants only —
  deviation noted in `tests.md`), census equality asserts in
  `test_maze_determinism`/`test_rayon_route_determinism`.
- `main.rs` 3-tuple destructure; `drt.rs` census re-exports.
- `docs/e6-drt.md` instrumentation paragraph; `docs/results.md`
  complete dated entry (cross-tab, skip breakdown, verdict,
  byte-identity proof, what-ran, residuals).
- `gcd.drt.ours.reference.json`: `route_ms` 5651→12746 only — the
  memo's "golden regen is fine if only version/route_ms moved"
  case; routed DEF byte-identical (OURS-SHA recorded in the entry).

## What `results.md` already recorded (checked against acceptance)

- **Cross-tab, both designs**: gcd 93 `u.failed` pins —
  `neg_attach_stub→empty` 53, `neg_wave→not_attempted_pre_attach`
  36, `geom_pocket→not_attempted_pre_attach` 4. picorv32 3,489 —
  `neg_attach_stub→empty` 1,539, `neg_wave` 1,312,
  `geom_met3_bridge` 466, `geom_pocket` 73, `neg_wave_obs_frontier`
  51, `neg_wave_unattributed` 48.
- **Skip breakdown**: only `not_in_tree` and `foreign_gate_off`
  nonzero on both designs; `tried`/`immovable`/`mask_skip`/
  `nonadjacent`/`layer_mismatch`/`no_arc`/`no_proj_window`/
  `no_access` all 0 — `reject_exhausted` count 0 everywhere.
- **Verdict**: attach-side negotiation exhausted for
  `neg_attach_stub`; residue is tree/wave reach (`not_in_tree`,
  dominant ~75 % of summed skips) + hard-iter foreign gating
  (`foreign_gate_off` ~25 %). Named follow-ups already exist as
  tickets (`drt-displacer-ripup`, `drt-wave-steer` — designs on
  dev).
- **Byte-identity**: gcd DEF byte-identical + digest/iter literals
  pinned; picorv32 digest not recomputed — named residual (the
  ~92 min `test_maze_determinism_picorv32` leg was not run; the
  unrouted population matched pinned literals exactly, which is
  route-derived).
- **What ran** claims workspace verify + clippy green — **treat as
  unverified**: the session timed out, so the fresh runs in
  `steps.md` are the confirmation, not a formality.

## What remains

1. Confirm `cargo test --workspace --profile verify` green
   (planning-stage spot check: `cargo test -p grus-eda-core
   --profile verify` fully green — 587 lib + 18 drc + 43 drt + 2
   irdrop; workspace adds the `grus-eda` bin tests).
2. `cargo clippy --workspace --all-targets -- -D warnings`.
3. Optional completions (`steps.md` Phase C): picorv32 census
   literal pins transcribed from the recorded leg; `status.md`
   Last-updated prepend (flagged, droppable).
4. Cheap print-confirmation leg for gcd; commit; re-card.

## Budget reasoning — why nothing big remains

The rejected plan assumed implementation + a ~46–90 min picorv32
leg + verify in one 7200 s session. The wip already paid the
picorv32 cost (5,227.63 s contended leg, completed and recorded).
Remaining work is ~30–45 min of verification — no leg needs
re-running. Per the memo, a leg that cannot complete in-session
becomes a named residual with partial data; the only such leg
(picorv32 digest recompute, ~92 min) is already named in the
entry and stays residual — it is not acceptance-blocking
(byte-identity for picorv32 rests on the observational-only
construction plus the route-derived probe literals matching).

## Deviations from rev-1 design (as-built, accepted)

- The crosstab lives inside `test_unrouted_probe_{gcd,picorv32}`
  (rev-1 `tests.md` sketched a separate `test_attach_census_gcd`)
  — one shared leg per design, census free on the tuple.
- `AttachCrosstab.refusal_pin_skips` exists (rev-1 `api.md`
  anticipated it as "added at implementation").
- picorv32 census **cell literals are unpinned** — rev-2 `tests.md`
  specs adding them from the recorded values.
- `docs/status.md` untouched — rev-2 `docs.md` offers an optional
  Last-updated prepend, flagged for the card.

## Honesty contract (unchanged)

- **Observational only** — census written, never read by routing;
  not in `RouteDb`, not in `route_digest`.
- **Byte-identical routed output** — digests, `iter_prov`,
  `iter_progress`, goldens; `GCD_OCC_OFF_DIGEST` holds.
- **Deterministic** — serial `bad`-order fold; pinned by
  `test_rayon_route_determinism` (threads 1/8/repeat) and
  `test_maze_determinism` (`leg.attach == route_fresh`).
- **Coverage total** — `census_missing == 0` asserted on both
  designs.
- **No version bump** — instrumentation + tests + docs only.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — done in wip; touch only
  if verify exposes a defect.
- `crates/grus-eda-core/src/drt/probe.rs` — done in wip.
- `crates/grus-eda/src/main.rs` — done in wip (spec `## Files`
  gap, already flagged).
- `crates/grus-eda-core/tests/drt.rs` — done in wip; rev-2 adds
  the picorv32 census literal pins (`tests.md` §4b).
- `docs/results.md` — entry exists; amend only if a fresh run
  contradicts a recorded claim.
- `docs/e6-drt.md` — done in wip.
- `docs/status.md` — optional, flagged (`docs.md` §2).

Out of scope (unchanged): any routing-behavior change; the
follow-up mechanism tickets the verdict names; picorv32 digest
recompute (named residual).
