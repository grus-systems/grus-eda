# decisions — open choices with defaults

Each item states the default the implement stage should take
and the evidence/rationale; deviate only with a recorded
reason in `run-record.md`.

## 1. picorv32 `--verify`: default NO

- Spec releases it: "`--verify` is NOT required — record which
  verify arms ran." Acceptance requires determinism evidence
  only as "gcd `--verify` byte-equal, or the reason it was not
  run recorded" — the required arm is gcd's.
- Cost: the v0.16.2 emit alone was `route_ms=2,755,283`
  (~46 min); `--verify` re-routes identically → ~1.5–2× wall
  plus build, against `workflow.toml`'s 7,200 s per-subprocess
  cap and the spec's "multi-hour detached leg" framing. The
  leg must be detached regardless; a verify pair doubles the
  window in which the run can be declared pending.
- Precedent: the v0.16.2 golden itself ran without `--verify`
  ("a second ~46 min route was not spent",
  `docs/e6-drt.md` §9); determinism stays pinned by
  `test_e2e_ours_def_deterministic_gcd` (byte-compare) and the
  serial/parallel identity tests.
- If the first emit's wall time comes in far under expectation
  AND the run window clearly affords it, a second manual emit
  into `runs/drt-ours/` scratch + `cmp` is permissible —
  record the choice either way. Do not block WP3 on it.

## 2. Measure our `drc::antenna` on both new DEFs: default YES

- `docs/e7-drc.md` §20's residual is specifically the
  `drc::antenna` surface on `picorv32.drt.ours` — "untested"
  means our checker never ran on that DEF. `check_drt_ours.sh`
  only exercises OpenROAD's `check_antennas`. Without the
  `grus-eda drc` leg there are no §20 "measured numbers" to
  write.
- Acceptance's "ours antenna net/pin violations vs OpenROAD
  committed numbers" is satisfied by recording both
  checkers — ours (`drc::antenna`) and OpenROAD
  (`check_antennas` in the JSON) — against the committed
  `drt.reference.json` variant numbers.
- Cost is minutes on the host release binary; outputs are
  gitignored `runs/` artifacts, so no golden/commit surface is
  added.

## 3. `PINNED_LEF_RESIDUALS` repin: in scope, same commit as JSON

- Acceptance: "if bytes differ … the committed file +
  dependent goldens are updated consistently." The pins in
  `tests/drt.rs` are dependent goldens — they assert the
  regenerated JSON's `lef_expressible` counts. Leaving them
  stale fails `cargo test --workspace --profile verify`,
  which acceptance requires green.
- "No router/DRC code changes" covers `src/`; a measured
  re-pin of test expectations is the artifact refresh itself.
- Guard rail: re-pinning is only legitimate after naming the
  mechanism per rule id (the existing comment style:
  `li.3` masked-layer / `met1.2` same-net pin-access X3). A
  new rule id or a changed mechanism is a correctness
  finding → record in results.md, and if it cannot be named,
  that is a stop-and-report, not a silent re-pin.
- Also refresh the already-stale comments citing the v0.12.9
  emit (`DEF sha 505baea2…`, `unrouted=2016` — the committed
  JSON has said `unrouted=2137` since v0.16.2) while touching
  the pins.

## 4. No new committed test/golden for picorv32 ours antenna

- The DEF is gitignored and costs a multi-hour emit; a
  `require()`d test would fail loudly on any checkout without
  it (against the seeded-worktree convention this is
  technically allowed — `picorv32.routed.def` tests already
  do — but the spec scopes this ticket to artifact + docs
  refresh and names no test file).
- The numbers are recorded in `docs/results.md` + §20; if a
  reviewer wants a pin, that is a follow-up ticket with its
  own reproduction story.

## 5. `docs/e6-drt.md` §9 touch-up: include, minimal

- Not in the spec Files list, but AGENTS.md lesson 8 ("keep
  `docs/` in step with the code") — §9 currently presents the
  v0.16.2 golden as current. One status clause + pointer, no
  narrative rewrite. Vetoable at review without affecting
  acceptance.

## 6. picorv32 `placed.def`: use the seeded artifact

- Present on disk (worktree_seed copies `tests/designs/`
  wholesale; mtime 2025-11-15, 1,738,906 B — same size the
  e6-drt-e2e-picorv32 emit leg recorded). Regenerating it via
  `picorv32/generate_ref.sh` is another container leg the spec
  does not ask for; the ours DEF is "at HEAD" in the sense the
  spec defines — HEAD router on the conventional placed
  input.
- Record its sha256 + mtime in `run-record.md` so a later
  reader can tell which placement the route used.

## 7. Commit granularity

- C1 gcd artifacts (+repin) / C2 picorv32 JSON (+repin) /
  C3 docs+run-record — matching the spec's "artifact + docs
  refresh" shape and keeping the multi-hour leg's output
  committable independently of the docs write-up.
- Conventional Commits, English, agent trailer per AGENTS.md
  §5; author identity unchanged.

## 8. Version bump: none expected

- Shipped output is unchanged (no `src/` edits); test-pin and
  golden refreshes do not bump `[workspace.package] version`.
  If a correctness finding forces a `src/` fix — which the
  spec forbids in this ticket — the bump question reopens;
  default stays none.
