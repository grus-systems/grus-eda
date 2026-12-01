# steps — poll legs to completion, then finalize

Pass-3 plan after the review rejection. Resume point: `dde9e32`
on `kurena/drt-displacer-ripup` — mechanism, pins, CLI, mechanism
docs, and the `docs/results.md` **draft** are all committed.
**Do not re-implement, do not relaunch either leg, do not merge
with `IN FLIGHT` cells.** Commits follow the kurena convention
and stage explicit paths only — never `git add -A`.

## Step 0 — State assessment (done at planning time)

- HEAD = `dde9e32`, working tree clean.
- Leg inventory (`tests/designs/*/runs/drt-displacer/`, all
  gitignored):

| leg | state at planning (~15:00 JST) |
|---|---|
| gcd both-parties s0 / s4 | complete — numbers in the draft entry |
| gcd displacer s0 | complete — unrouted=78, route_ms=30,372, RSS=78,856,192 |
| gcd displacer s4 | **alive** — re-run `nohup` 10:53 JST; iters 1–4 done (`bad` 181→141→114→99, `prov` 7165→5628→4622→5412), iter-5 search in progress |
| picorv32 displacer s0 | complete — unrouted=2113, route_ms=22,305,435, RSS=767,377,408 |
| picorv32 displacer s4 | **alive** — since 00:17 JST (~14.5 h); iters 1–3 done (`bad` 4778→4177→3802, `prov` 378248→329408→386294), iter-4 search in progress |
| picorv32 both-parties s0 / s4 | not re-run — recorded baselines cited (byte-identical code path; s4 recorded infeasible in v0.17.0) |

PIDs at planning time: gcd s4 = 46930, picorv32 s4 = 80724 —
re-resolve by `pgrep -f "grus-eda drt"` + log path, PIDs may
change across reboots (they won't, but don't hardcode).

## Step 1 — Poll gcd displacer s4 to completion

This leg is closest to done (iter 5 of 8, `bad=99` and shrinking).
Poll on a ~15–30 min cadence — `sleep` between checks inside one
shell call is fine; do not busy-loop.

```sh
# liveness + progress in one shot
pgrep -fl "gcd.drt.displacer.s4.def" ; \
  tail -5 tests/designs/gcd/runs/drt-displacer/gcd.displacer.s4.log ; \
  grep -c "iter .* bad=" tests/designs/gcd/runs/drt-displacer/gcd.displacer.s4.log
```

- **Completion signal**: `guided=` census line + `wrote routed
  DEF` in the log, process gone. Then append the exit status to
  `status.txt` beside the log in the existing format
  (`gcd s4 EXIT=0` — see `picorv32/runs/drt-displacer/status.txt`).
- **Death without census**: process gone, no `guided=` line —
  capture `tail -50` of the log as crash evidence; the leg joins
  the "genuinely infeasible" branch (`measurement.md` §3).
- **Long quiet stretches are normal**: iter-4's search took
  5,228 s mostly on one net (`net[248]` = 5,227 s); iters 5–7
  can each take ~1–2 h under sibling-worktree contention. A quiet
  log + advancing CPU time = alive.

On completion extract the full cell set (same list as the old
Step 1): `guided=`/`routed=`/`unrouted=`/`projected=`,
`iter_progress`, `iter_prov`, `route_ms`, `post_route rss=`,
`unrouted_kinds`/`unrouted_blockers`, `self_drc_verdict`, and
the unrouted name diff vs `gcd.both-parties.s4.log`'s
`  unrouted` lines.

## Step 2 — Poll picorv32 displacer s4 (bounded)

Iter-4 search over `bad=3802` is in progress at ~14.5 h wall;
per-iteration searches have run 1,715 s / 15,905 s / 5,644 s and
single nets have hit 9,631 s. Remaining iters 5–7 + final make a
same-session finish uncertain — **poll alongside Step 1 on the
same cadence; do not block Step 3 on it indefinitely.**

- **Completion**: same signals as Step 1 — fill every cell.
- **Still running at finalize**: this is the memo's "genuinely
  infeasible" branch *if* it cannot finish within the session —
  record the last completed `iter N bad=/prov=/failed=/search=`
  vector, cumulative wall time at write time, the per-iter
  search-time progression, and "still running detached at write
  time — leg left running; final cells updatable in a follow-up
  entry." That is a finding with evidence, not an `IN FLIGHT`
  placeholder.
- **Do not kill it.** It is the only step-4 picorv32 displacer
  evidence in existence; leaving it running costs nothing and a
  later entry can pick up the final cells.

Bounded-window guidance: finalize the entry once (a) gcd s4 has
completed or hit the infeasible branch, AND (b) picorv32 s4 has
either completed or the session's remaining work (entry finalize
+ verify ~1–2 h) leaves no realistic completion window — i.e.
evaluate picorv32 s4's iter-4 progress rate vs the 3,802-net bad
set before deciding. If iter 4 completes and the tail is clearly
converging (bad collapsing, prov descending), extending the poll
is justified; if it is still mid-iter-4 with hours of search
left, document partial.

## Step 3 — Finalize `docs/results.md` (the only code-tree edit)

Fill every cell in the 2026-12-01 entry:

- Replace **all** `IN FLIGHT` tokens — each cell becomes a
  measured number, `infeasible` + evidence pointer, or a labeled
  partial vector (`iters k/8 complete — still running at write
  time, X h elapsed`).
- Update the headline, gcd s4 table, picorv32 s4 table, the
  commit-order-bias / stranded-victim verdict, and the
  ship-posture recommendation with the final numbers.
- **State non-convergence explicitly if confirmed**: both s4
  legs currently show a mid-tail `prov` rise (gcd iter-4
  4622→5412; picorv32 iter-3 329,408→386,294). If the completed
  vectors show the tail never converges, the verdict must say
  the §2.4 trigger symptom is *not* resolved by the displacer
  rule — with the full vectors — and the recommendation follows
  `decision.md`'s non-convergence branch (expected: **flag**).
- Update "What ran": each leg's final state (completed /
  still-running-partial / crashed), wall times, the killed gcd
  attempt + detached re-run, spot-verify runs.

## Step 4 — Commit the finalized entry

`kurena: implement drt-displacer-ripup` — stage `docs/results.md`
explicitly. One commit; the entry is the deliverable.

## Step 5 — Full verify (to completion, after docs finalize)

Per the memo, verify runs **after** the docs land:

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Both green on the final tree before re-card — run to completion,
not inherited from the checkpoint's claim. `timeout_sec = 7200`
covers the suite; sibling worktrees contend, so budget for it.
If verify surfaces a failure, fix forward in a follow-up commit —
the mechanism code is unchanged since `5c65084`, so a failure
would be environmental or a pre-existing flake; say which.

## Step 6 — Re-card

Present `kurena show drt-displacer-ripup` + the finalized
`docs/results.md` entry + `decision.md`'s posture recommendation.
The card picks the ship posture; a default flip (if approved) is
a follow-up commit — `ResHistOnly` cannot move the step-0 digest
by construction, `Displacer`-always-on would re-pin via the
committed scripts. A still-running picorv32 s4 leg may complete
after merge — note in the card that its final cells are
updatable in a follow-up entry.

## Files touched per step

| step | files |
|---|---|
| 1–2 | `tests/designs/{gcd,picorv32}/runs/drt-displacer/` (gitignored logs/DEFs/status — no commit) |
| 3–4 | `docs/results.md` |
| 5 | (none — verify) |
| 6 | (none — card) |

## Files

- `kurena/tasks/drt-displacer-ripup/design/steps.md` (this file)
- `docs/results.md`
- `tests/designs/gcd/runs/drt-displacer/` (gitignored — leg artifacts)
- `tests/designs/picorv32/runs/drt-displacer/` (gitignored — leg artifacts)
