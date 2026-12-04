# steps — ordered implementation plan

Budget note: the picorv32 s4 leg is ~21 min per run and must run
TWICE (measure → pin → green-proof). Everything is ordered so a
driver timeout loses nothing: the long leg launches detached as
early as possible, and each completed unit commits immediately.

Preconditions: clean tree on the task branch; PDK present
(`pdk_root()`/`PDK_ROOT`); `tests/designs/*/runs/` seeded DEFs
present (they are — verified at planning: picorv32 s4 DEF sha256
matches the spec).

## Phase A — code (~15 min)

1. `tests/drt.rs`: add `GCD_S4_LEG`/`PICORV32_S4_LEG` OnceLocks
   (~1466), `s4_leg_for` helper (~1553), and the two
   `#[ignore]`d tests after `test_unrouted_probe_picorv32_steer`
   (~3209) per `legs.md` §2-§3 — known asserts only at first
   (unrouted counts, unguided + golden join, coverage/crosstab
   invariants), plus `println!`s for `route_ms`, `route_digest`,
   and the DEF emit block per `legs.md` §4 **without** its
   `assert_eq!` (println the xxh3 only). Literal-pin asserts —
   class counts, crosstab cells/skips, digest consts, DEF xxh3 —
   are added in Phase B/C after measurement; do not commit
   placeholder-`0` asserts.
2. `use xxhash_rust::xxh3::xxh3_64;` import.
3. `cargo test --release -p grus-eda-core --test drt --no-run`
   — must compile clean; fix before any leg runs.
4. `cargo clippy --workspace --all-targets -- -D warnings` on the
   test code early — cheap now, expensive later.

## Phase B — measurement (~50 min wall, mostly detached)

5. gcd measure (foreground, ~10 s):
   `cargo test --release -p grus-eda-core --test drt
   test_unrouted_probe_gcd_s4 -- --ignored --nocapture`.
   Harvest: class_counts, net_counts, crosstab cells/skips,
   `route_digest`, DEF path → `shasum -a 256` (expect
   `facb82e3…`), DEF xxh3, total pins, bridged-union count,
   `geom_met3_bridge` net count, `probe_ms`.
   - FIRST check: `attach_crosstab_lines` did not panic on
     `hard == true` or `census_missing` — if it did, STOP: that
     is a displacer-census semantics finding, root-cause before
     proceeding (do not weaken the assert silently).
6. Transcribe gcd literals; run gcd again → green; tee that
   output to `tests/designs/gcd/gcd.drt.unrouted-analysis.s4.log`
   (append the `shasum` line). Commit the gcd half if picorv32
   is still running (explicit paths only, never `git add -A`).
7. picorv32 measure — launch detached IMMEDIATELY after step 3's
   build (before or parallel with step 5), teeing to a scratch
   path (`/tmp/probe_picorv32_s4_measure.log` — the committed
   `.log` is reserved for the green run):
   `cargo test --release -p grus-eda-core --test drt
   test_unrouted_probe_picorv32_s4 -- --ignored --nocapture
   > /tmp/probe_picorv32_s4_measure.log 2>&1`
   Poll the log; expect ~17 min of silence (route) then the
   probe table. Harvest the same quantity set as gcd; verify
   DEF sha256 `3804c7bf…` and `unrouted=1452` hold (they are
   asserted — a failure here is a finding, not a re-pin).
8. Transcribe picorv32 literals; launch the green-proof re-run
   detached, teeing to the committed extract
   `tests/designs/picorv32/picorv32.drt.unrouted-analysis.s4.log`
   (~21 min). While it runs, draft the `docs/results.md` entry
   from the measure-run numbers (mark the entry's run references
   to the green log).

## Phase C — docs + verify (~30 min)

9. `docs/results.md` entry + `docs/e6-drt.md` amendment per
   `docs.md` — tables from measured values only; every number in
   the entry must trace to a `.log` line or an asserted pin.
10. When the picorv32 green run finishes: confirm `test result:
    ok`, the `.log` holds the full green output, append the
    `shasum` line; commit tests + logs + docs (split code/docs
    commits per house style — `test:`/`docs:` prefixes,
    Conventional Commits, agent trailer).
11. `cargo test --workspace --profile verify` — green.
12. `cargo clippy --workspace --all-targets -- -D warnings` —
    clean.
13. Final self-check against `spec/acceptance.md` line by line;
    state explicitly what ran vs what did not.

## Fallbacks

- **picorv32 measure run diverges from the recorded s4 anchors**
  (unrouted ≠ 1452 or DEF sha ≠ `3804c7bf…`): the assert fails
  with actuals printed — treat as a route regression finding,
  NOT a re-pin. Compare `route_digest` against nothing (it is
  new) but diff the emitted DEF path's `shasum` vs the seeded
  `runs/drt-res-hist-mem-fix2/picorv32.drt.s4.mem.def`; name the
  residual in `docs/results.md` and flag it in the commit.
- **Session timeout mid-leg**: the detached test process may be
  orphaned inside the worktree (kurena#39 class). Before any
  long wait, ensure the last commit contains compilable code;
  on resume, check `pgrep -f test_unrouted_probe` and the `.log`
  tail before re-launching (a second concurrent picorv32 route
  would double memory — kill the orphan first if the worktree
  is being reused; `kill` is permitted, `--force` git ops are
  not).
- **`probe.rs` gap discovered**: only if classification cannot
  express an s4-observed case; must stay observational (no
  `route_db`/occupancy input changes). Expected: none.
