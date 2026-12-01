# resume — wip-checkpoint inventory and remaining plan

Review feedback on the previous run: the implement driver timed
out mid-run; `fd108d0 kurena: wip checkpoint` is the resume
point — the analysis must NOT restart. This file is the verified
inventory of what that commit already contains and the ordered
plan for what remains. `steps.md` is rewritten to match; the
other design files keep their rationale and gain status notes
where their future tense is now stale.

Verified against this worktree @ `fd108d0` (2026-12-01 ~11:00
JST, not assumed):

- `cargo check --workspace --all-targets` — clean
- `cargo clippy --workspace --all-targets -- -D warnings` — clean
- `cargo test -p grus-eda-core --lib drt::maze` — 38/38 green,
  including `test_cells_nonzero_read_write_agreement`
- `target/release/grus-eda` (mtime Dec 1 02:03) post-dates
  `maze.rs` (mtime 01:52) → the still-running picorv32 step-4 leg
  executes the committed source.

## 1. What `fd108d0` already contains — done, do not redo

- **`ResStats` + `PhaseStats` censuses** (`profile.md` §1–2 as
  designed): per-iteration `drt: res iter=N` deltas, `drt: res
  totals` at exit, cumulative `res pops=… ecalls=… gets=… att=…`
  + `phase w=… c=…` fields in both `drt:   net[…]` prints,
  `drt: mem iter=N` RSS lines, `cost_calls`/`cost_hits` reserved
  slots.
- **The profile legs and the pre-fix `docs/results.md` entry** —
  acceptance item 1 is satisfied: the split (wave read side vs
  `close_self_spacing` fixpoint) is recorded before the fix was
  chosen, and `/tmp/rescost/` timestamps prove the ordering
  (profile legs 23:41–01:58, fix binary built 02:03).
- **The chosen fix, implemented**: R2b (`ResHist.map`
  `HashMap`→`BTreeMap<ResKey,u32>`, `cells_nonzero()`
  range-scans stored cells only; read sites `edge_cost` ×3 +
  `try_pin_paint` ×2 switched; write side keeps full-grid
  `cells()`/`cells_sorted`) and R1 (`NetRun.cost_cache:
  HashMap<u32, Option<u32>>` consulted in `extend_once`).
- **The R2b unit pin** (`tests.md` §3): read/write agreement.

**Not in the commit** (the remaining work):

- `Cargo.toml` version bump — still `0.17.1`; the functional
  change is committed but the AGENTS §5 patch bump was not
  folded in. Owed as a follow-up (see §4).
- `docs/results.md` entry 2 (post-fix numbers + gate),
  `docs/e6-negotiation.md` / `docs/e6-drt.md` / `docs/status.md`
  updates.
- The verify-profile suite run.

## 2. Leg inventory — `/tmp/rescost/` (all walls host-contended)

The host ran ~10 sibling kurena legs concurrently (including
another picorv32 step-4 leg in `drt-displacer-ripup`); wall times
below are contended, counters/DEFs are not. Binary provenance:
pre-fix legs ran the instrumented-only build; `*fix` legs ran the
02:03 build = committed source.

| leg | arm | status | headline numbers |
|---|---|---|---|
| `gcd.s0` | step 0, pre-fix | complete 23:41 | `route_ms=10,272` unrouted=80 `iter_prov=7165×7,0` |
| `gcd.s4` | step 4, pre-fix | complete 00:21 (Leg A) | `route_ms=2,440,793` unrouted=57 — first post-merge step-4 |
| `pico.s0` | step 0, pre-fix (Leg B) | **stopped mid-iter-2** — last write 01:49, no process remains | iter-1 `search=2,474s`; partial counters already in results.md entry 1 — the "Leg B continues" line there is now stale, correct it in entry 2 |
| `pico.s4` | step 4, pre-fix (Leg C) | killed iter-2 @ ~38 min 01:58 | the profile: `gets=15.2B` partial, close-phase dominant |
| `gcd.s0fix` | step 0, post-fix | complete 02:05 | `route_ms=21,265` unrouted=80 |
| `gcd.s4fix` | step 4, post-fix | complete 03:30 | `route_ms=5,111,842` unrouted=57 `iter_prov=7165,6800,7003,8032,8354,8880,9788,0` |
| `pico.s0fix` | step 0, post-fix | complete 04:21 | `route_ms=8,194,127` unrouted=**2,137** (= frozen post-attach-probes ref) RSS `post_route=854,327,296` `iter_prov=378248×7,0` flat, 8 iters |
| `pico.s4fix` | step 4, post-fix | **RUNNING** — PID 20575, started 02:05 | iter-1 `search=924s commit=16.9s`; iter-2 `search=7,015s commit=11.0s bad=5,847 prov=405,914`; iter-3 in progress, silent since 06:25 |

### Output-identity proofs already run (record the sha256s)

```
gcd.s0.def    == gcd.s0fix.def    sha256=9e58a68489b78a03…
gcd.s4.def    == gcd.s4fix.def    sha256=d03c397a60a7a6e4…
gcd.s0fix.def == tests/designs/gcd/gcd.drt.ours.routed.def  (golden)
```

Step-0 AND step-4 gcd routed DEFs are byte-identical pre-fix vs
post-fix, and post-fix step-0 equals the committed golden — the
R2b+R1 fix is empirically output-invariant on both step values,
and step-0 identity is proven at DEF level without touching
goldens.

### Read-side effect already visible in counters

- gcd step-4 totals: `gets` 1,300,838,254 → 22,002,120 (~59×);
  `keys_edge` 1,849,259,555 → 31,893,464 (~58×); `cells_edge`
  243,077,837 → 27,107,779 (~9×). `pops` identical (15,511,608)
  and `cost_calls` 106,928,231 ≈ pre-fix `ecalls` 106,928,419
  with `cost_hits` 94,264,443 (~88%) — the wave explores exactly
  the same space; only the per-edge price collapsed, consistent
  with the byte-identical DEFs.
- picorv32 step-4 iter-2 **completed** (pre-fix: killed at 38 min
  mid-iteration): `gets` 339,735,085 for the whole iter vs
  15.2B in a 38-min partial pre-fix.
- `cost_hits/cost_calls` ≈ 96% on picorv32 iter-1 (step-0 too) —
  the memo removes ~26× of `edge_cost` evaluations; step-0 iter-1
  `search` 2,474s → 922s vs the killed pre-fix leg (contended
  walls — record honestly).
- picorv32 step-4 iter-2 `bad` 6,261→5,847, `prov`
  378,248→405,914 — the mechanism still diverts nets at scale.

### The gate outlook (decision.md — expected, data decides)

`pico.s4fix` elapsed is already ~8.8 h vs step-0 `route_ms`
8,194 s → >3.8× and still in iter-3. The ~3× bound is
exceeded on wall already; even CPU-search-time misses (iter-2
`search=7,015s` alone ≈ step-0's whole-route search sum). Barring
a miracle finish, the gate is **honest negative**:
`RES_HIST_STEP_DEFAULT = 0` stands. The named residual is the
`close_self_spacing` fixpoint on res-altered routes (phase `c`
dominated the killed pre-fix window and remains large post-fix)
— out of this ticket's read-side scope, feeds the
`drt-displacer-ripup` line. Record which gate condition failed
with numbers; do not flip silently.

## 3. The running leg — policy

`pico.s4fix` (PID 20575) is **detached from any driver** — it
survives kurena invocations and writes `/tmp/rescost/
pico.s4fix.log`. Do not restart it; its binary == HEAD.

- Take **one `sample <pid> 60 -file /tmp/rescost/pico.s4fix.s3.txt`**
  during iter-3 for the record — find the pid via
  `pgrep -f 'rescost/pico.s4fix'` (20575 at inventory time; the
  pre-fix samples live beside it; expect
  `close_self_spacing`/`BTreeMap` insert frames — name inlining
  residue honestly per `profile.md` §3).
- Harvest on whichever comes first: (a) it completes → full
  census/`iter_prov` tail/`post_route` RSS; (b) iter-3 completes
  → clean `drt: res iter=3` delta + kill at the iter boundary;
  (c) **hard cap: elapsed 12 h total** (~3 h from inventory time)
  → kill, record partial cumulative counters from the last
  `net[…]` print (the kill-safe channel already exists).
- Rationale: the bound is already exceeded, so extra runtime buys
  only evidence completeness — never a different gate outcome.
  Iter-3 completion is preferred over the cap because it yields a
  clean per-iteration delta; the cap exists so the ticket cannot
  be held hostage by one straggler net (net[4980] alone took
  6,779 s and the net after it has been silent for hours).
- While it runs, do §4/§5 — it uses ~1 thread now (serial
  close-dominated stretch), verify-suite contention is acceptable.

## 4. Remaining steps, in order (each = one commit where code/docs change)

1. **Version bump** — `Cargo.toml` `[workspace.package]`
   `0.17.1 → 0.17.2` (patch; functional change already in
   `fd108d0`). Standalone `chore:` commit; message notes it
   covers the res-hist read-cost work — the bump could not ride
   the checkpoint retroactively.
2. **Verify suite** — `cargo test --workspace --profile verify`
   (the long pole; dev drt tests alone ~2,200 s, budget
   `timeout_sec=7200` per invocation) and re-run
   `cargo clippy --workspace --all-targets -- -D warnings`.
   If red: fix in `fix:`/`test:` commits, re-run. Green →
   proceed. (`sta-regression` is not selected by this spec.)
3. **Harvest + docs** — poll/kill `pico.s4fix` per §3, then:
   - `docs/results.md` **entry 2**: post-fix table (all §2 legs),
     DEF sha256 identity proofs, counter deltas, gate outcome
     (expected: bound failed → default 0 stands, condition
     named), step-0 identity confirmation, "not run" notes
     (Leg D sweep not needed — cost model did not move; Leg E
     determinism spot-check skippable — R1 is per-attempt,
     R2b stays behind `&ResHist`; record the skip reason).
     Also correct the stale "Leg B continues" line from entry 1.
   - `docs/e6-negotiation.md` §2/§6: no knobs moved
     (`RES_HIST_QUANTUM`/`STEP`/`CAP`/`STEP_DEFAULT` unchanged) —
     at most a pointer sentence; verify nothing claims the old
     `HashMap` read path.
   - `docs/e6-drt.md` §7: res-hist paragraph — read path now
     enumerates nonzero `BTreeMap` cells (`cells_nonzero`) +
     per-attempt `edge_cost` memo; posture line stays
     `RES_HIST_STEP_DEFAULT = 0` unless the card says otherwise.
   - `docs/status.md`: res-hist residual line — post-merge
     step-4 measured, read-side cost reduced ~50–1000× by
     counters, picorv32 step-4 still over bound on
     `close_self_spacing`-dominated wall; residual named.
   - One `docs:` commit, explicit paths.
4. **Final verify re-run** if step 3 touched only docs — clippy
   is cached-cheap; the test suite need not re-run for doc-only
   diffs (state that honestly). If any code moved in step 2's
   fixes, the suite already re-ran there.
5. **Re-card** — `kurena show drt-res-hist-read-cost`; present
   the gate data. Default flip is NOT expected (bound missed);
   if the completed leg somehow meets ~3× AND evidence is good,
   the flip becomes a decision card — never a silent commit.

## 5. Hard constraints carried forward (unchanged)

- Step-0 byte-identical — already DEF-proven for gcd; verify
  suite pins cover the rest. Any further code change must keep
  it that way.
- Determinism/thread-independence — `&ResHist` read-only in
  `par_iter`; `cost_cache` is per-attempt; `test_rayon_route_
  determinism`/`test_maze_determinism` green.
- Honest negatives are deliverables: a killed/partial leg is
  labelled partial; contended walls are labelled contended;
  never round a leg up to "completed".

## Files

- `Cargo.toml` (version bump)
- `docs/results.md`, `docs/e6-negotiation.md`, `docs/e6-drt.md`,
  `docs/status.md`
- `crates/grus-eda-core/src/drt/maze.rs` (only if verify goes red)
- `kurena/tasks/drt-res-hist-read-cost/` (this file + status
  notes in sibling design docs)

## 6. Implementation-session status (2026-12-01 ~11:40 JST)

Second implement run, per `steps.md` R0–R4. State at handoff:

- **R1 done (uncommitted)**: `Cargo.toml` + `Cargo.lock`
  `0.17.1 → 0.17.2`.
- **R2 done**: `cargo clippy --workspace --all-targets --
  -D warnings` clean; `cargo test --workspace --profile verify`
  **all green** — 8 bin + 579 lib + 18 drc + 43 drt + 2 irdrop,
  0 failed (6 ignored, same set as dev); `test_res_hist_step_
  divergence` passed (~33 min under load).
- **R3 docs written**: `docs/results.md` entry 2 (post-fix table,
  counter deltas, DEF sha256 proofs, gate outcome, not-run
  notes), entry-1 stale "Leg B continues" line corrected,
  `docs/e6-negotiation.md` §2.2/§2.5/§6 K3 row updated to the
  landed `BTreeMap`+`cells_nonzero` store, `docs/e6-drt.md` §7
  res-hist paragraph updated, `docs/status.md` head + E6 row
  updated. No knobs moved.
- **Leg `pico.s4fix` RESOLVED**: iter-3 completed 11:32 JST
  (`search=25,649s`, `bad` 5,847→5,660, `prov` 405,914→510,285);
  killed ~3 min into iter-4 at the boundary per §3(b) — PID
  20575 terminated ~11:33 JST, ~9 h 28 m elapsed, no DEF emitted.
  Iter-3 `sample` → `/tmp/rescost/pico.s4fix.s3.txt` (~81% of
  samples `route_one_net`→`BTreeMap::insert` under
  `close_self_spacing`). Gate: **honest negative** — ~4.2× the
  step-0 wall bound; cumulative `search=` through iter-3 ≈4.1×
  the step-0 entire-route wall. results.md entry 2 records the
  final leg table + kill-of-record counters.
- **Gate**: `RES_HIST_STEP_DEFAULT = 0` stands — bound condition
  failed; residual = `close_self_spacing` fixpoint on
  res-altered routes (feeds `drt-displacer-ripup`).
