# drt-met1-underuse — steps

Ordered work packages. Each is one commit (per AGENTS.md §6 sizing:
this ticket is measurement-heavy; code additions are the census
script + test dumps only unless Phase B ships).

## WP0 — artifact bootstrap (no commit)

- Verify/copy ours DEF + log from sibling worktree (sha gates per
  probes.md §1); sha-verify oroute DEF.
- Emit aes ours-side baseline DEF (needed for arm deltas) —
  detached if slow.
- `git status` clean except `kurena/tasks/drt-met1-underuse/`.

## WP1 — census script + DEF-side tables (commit 1: `test:`/`feat:` script)

- `tests/designs/met1_underuse_census.py`: TRACKS parser, LEF
  `SIZE` parser, channel track-length supply (die + guide-box
  bounded), demand split (stub vs through), tile saturation,
  entry-layer census, met1 segment-shape census, `--single-def`
  mode, integrity gates vs committed references.
- Run picorv32 ours+oroute tables ×2 cmp-clean; gcd tables.
- Commit script + (gitignored outputs stay out).

## WP2 — router-side dumps (commit 2: `test:`)

- `crates/grus-eda-core/tests/drt.rs`: `#[ignore]`d dump tests —
  `MA|` attach-layer, `GN|` graph node census, `GV|` via-edge
  census; gcd + picorv32 legs in one cargo invocation.
- Run, capture dumps to `runs/drt-met1-underuse/`; commit test
  code only.

## WP3 — cost audit (fold into commit 3 with legs results)

- `edge_cost` + topology audit table (legs.md L3) — code reading,
  no file changes; table lands in run-record.

## WP4 — counterfactual probes (no commit — artifacts gitignored)

- Guide-variant generation (G-strip, G-boost) for gcd/aes/
  picorv32; emits detached; census each arm.
- C-cost patch arms on gcd+aes; patch diff + revert evidence in
  run-record; `git status` clean for `crates/` after.
- picorv32 arm(s) if budget allows.

## WP5 — verdict + docs (commit 3: `docs:`)

- Compute five metrics, apply decision.md §2, write verdict +
  hypothesis lines.
- `run-record.md` complete (tables, commands, shas, patch diffs,
  runtimes, pending items with repro).
- `docs/results.md` dated entry; `docs/e6-drt.md` layer-allocation
  subsection; `docs/status.md` line.
- Commit docs + run-record.

## WP6 — Phase B (conditional, separate commit)

- Only on `mechanism-named` + bounded site + invariants feasible.
- Fix + version bump + pins/reference regen + docs delta, one
  commit; prove-red where goldens move.

## Stop conditions (any → halt, record, surface)

- sha/anchor mismatch; census integrity gate fail; test-leg
  determinism divergence; probe patch accidentally staged;
  runtime budget exceeded (drop picorv32 arms to pending).
