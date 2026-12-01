# steps — resume plan from the wip checkpoint

The first implement run timed out during measurement. Resume point:
`5c65084` ("kurena: wip checkpoint") on `kurena/drt-displacer-ripup`.
**Do not re-implement** — Steps 1–2 and most of Step 4 of the
original plan are already committed there (see `overview.md`
§Resume state). This file is the remaining-work plan; commits follow
the kurena convention and stage explicit paths only — never
`git add -A`.

## Step 0 — State assessment (done at planning time)

- HEAD = `5c65084`, working tree clean.
- `cargo check --workspace` green; the four new maze unit pins and
  the three `tests/drt.rs` displacer pins pass under
  `--profile verify` (spot-run at planning time).
- Leg inventory (`tests/designs/*/runs/drt-displacer/`, all
  gitignored):

| leg | state |
|---|---|
| gcd both-parties s0 | complete — unrouted=80, route_ms=28551, RSS=73,859,072 |
| gcd both-parties s4 | complete — unrouted=57, route_ms=6,430,681, RSS=67,895,296 |
| gcd displacer s0 | complete — unrouted=78, route_ms=30,372, RSS=78,856,192 |
| gcd displacer s4 | **killed mid iter-4** — log ends at elapsed=2386s, no `guided=` line, no DEF, process gone (partial `attempted` 269,181,141,114 and `iter_prov` 7165,5628,4622 already recorded) |
| picorv32 displacer s0 | complete — unrouted=2113, route_ms=22,305,435, RSS=767,377,408 |
| picorv32 displacer s4 | **still running detached** — iters 1–3 done at ~10.5 h; see Step 3 |
| picorv32 both-parties s0/s4 | not re-run — recorded baselines cited (byte-identical code path; s4 recorded infeasible in the v0.17.0 entry) |

## Step 1 — Re-run gcd displacer s4 (the only missing cell)

The checkpoint-era leg died with the driver (foreground
subprocess). Preserve the partial log, then re-run the identical
argv **detached** so another driver timeout cannot kill it.
Rebuild `target/release/grus-eda` first if any code changed since
the checkpoint (`cargo build --release -p grus-eda`) — the legs
must run the final binary:

```sh
cd <worktree>
mv tests/designs/gcd/runs/drt-displacer/gcd.displacer.s4.log \
   tests/designs/gcd/runs/drt-displacer/gcd.displacer.s4.killed-iter4.log
TLEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
LEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
nohup env GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 \
  target/release/grus-eda drt \
    --tlef "$TLEF" --lef "$LEF" \
    --def tests/designs/gcd/gcd.placed.def \
    --guide tests/designs/gcd/gcd.guide \
    --out-def tests/designs/gcd/runs/drt-displacer/gcd.drt.displacer.s4.def \
    --res-hist-step 4 --ripup-mode displacer --self-drc-tolerance 0 \
  > tests/designs/gcd/runs/drt-displacer/gcd.displacer.s4.log 2>&1 &
```

Expected ~1–2 h wall under current sibling-worktree contention
(both-parties s4 measured route_ms=6,430,681 ≈ 107 min; the killed
displacer leg reached iter 4 of 8 in ~40 min elapsed). Poll the log
for the `guided=` census line + `wrote routed DEF`; record EXIT
status to a `status.txt` like the picorv32 wrapper does.

On completion extract: `guided=`/`routed=`/`unrouted=`/`projected=`,
`iter_progress`, `iter_prov`, `route_ms`, `post_route rss=`,
`unrouted_kinds`/`unrouted_blockers`, `self_drc_verdict`, and the
unrouted **name diff** vs `gcd.drt.both-parties.s4.def`'s log
(`gcd.both-parties.s4.log` `  unrouted` lines).

## Step 2 — picorv32 s0 extraction (no run needed — leg complete)

`picorv32.displacer.s0.log` has the full census. Fill the results
table from it (values verified at planning time):

- `guided=6744 routed=4631 unrouted=2113 projected=134
  collisions=0 iterations=8 route_ms=22305435`
- `iter_progress=6744,4778,4517,4477,4474,4473,4473,4473`
- `iter_prov=378248,281254,272096,269072,268996,269303,269934,0`
- `post_route rss=767377408`; `unrouted_kinds
  NoPath=1966 Unattachable=1512`; `self_drc_verdict TOLERATED
  findings=3 tolerance=3`
- Name diff vs baseline `ours_router/unrouted` in
  `picorv32.drt.ours.reference.json` (2137 names): **60 nets routed
  under displacer that were unrouted under both-parties; 36 newly
  unrouted; net −24.** This two-way churn is the stranded-victim /
  commit-order-bias signature at scale — record the counts and the
  diff method in `docs/results.md` (names are `_NNNNN_` DEF
  spellings; a full 36-name list is not required, counts + method
  suffice per `measurement.md` §4).
- Baseline peak RSS was never recorded (no `GRUS_DRT_MEM` baseline
  log extant) — write "not recorded" rather than inventing a
  number. `route_ms` comparison carries the contention caveat
  already in the entry header.

## Step 3 — picorv32 s4 policy (observe, do not block)

The displacer s4 leg is still running detached (started
2026-12-01 00:17 JST; at planning time ~10.5 h in, iters 1–3
complete). **Do not kill it and do not start a second leg** — it is
the only step-4 picorv32 displacer evidence in existence.

- Poll `picorv32.displacer.s4.log` for `drt: iter N bad=` lines at
  results-finalize time.
- If it completes before the entry is finalized: fill the final
  cells like any other leg.
- If still running: record the last completed iteration vector +
  elapsed wall time + "in flight at write time — leg left running
  detached; final cells updatable" — the same convention the
  checkpoint entry already uses and the v0.17.0 entry used for
  infeasible legs. The partial vector is itself verdict evidence:
  `prov` went 378248 → 329408 → **386294** (rose at iter 3) while
  `bad` fell 4778 → 4177 → 3802 — under displacer+step-4 the
  picorv32 collision tail is not yet monotone-descending. Record
  that honestly; do not smooth it.

## Step 4 — Complete `docs/results.md` and commit

Fill every IN FLIGHT cell in the 2026-12-01 entry; add the
picorv32 s0 name-diff paragraph; state the commit-order-bias and
stranded-victim verdicts per `measurement.md` §4; write the
ship-posture recommendation per `decision.md` (the emerging shape:
gcd clean win, picorv32 s0 net −24 with 36 stranded regressions,
picorv32 s4 partial tail still rising — always-on's "no measured
regression anywhere" bar is likely unmet; flag or res-hist-only
are the live candidates). Update the "What ran" paragraph: name
the killed gcd leg + its detached re-run, the picorv32 s4 state at
write time, and the spot-verify runs.

Commit (kurena convention, intermediate commit per the resume
feedback): the results-entry completion as
`kurena: implement drt-displacer-ripup` — stage
`docs/results.md` explicitly. If Step 1's leg is still running at
this point, commit the entry with the s4 cell marked in-flight and
amend/follow-up-commit when it lands — do not hold the commit
hostage to a multi-hour leg.

## Step 5 — Full verify (to completion)

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Both green on the final tree before re-card — the feedback
requires verify run to completion, not inherited from the
checkpoint's claim. `timeout_sec = 7200` covers the suite; the
verify-profile drt tests alone measured ~2,196 s dev / less under
verify on this host, and sibling worktrees contend.

## Step 6 — Re-card

Present `kurena show drt-displacer-ripup` + the completed
`docs/results.md` entry + `decision.md`'s posture recommendation.
The card picks the ship posture; a default flip (if approved) is a
follow-up commit — `ResHistOnly` cannot move the step-0 digest by
construction, `Displacer`-always-on would re-pin via the committed
scripts.

## Files touched per step

| step | files |
|---|---|
| 1 | `tests/designs/gcd/runs/drt-displacer/` (gitignored logs/DEFs — no commit) |
| 2 | (none — extraction only) |
| 3 | (none — observation only) |
| 4 | `docs/results.md` |
| 5 | (none — verify) |
| 6 | (none — card) |

## Files

- `kurena/tasks/drt-displacer-ripup/design/steps.md` (this file)
- `docs/results.md`
- `tests/designs/gcd/runs/drt-displacer/` (gitignored — leg artifacts)
- `tests/designs/picorv32/runs/drt-displacer/` (gitignored — leg artifacts)
