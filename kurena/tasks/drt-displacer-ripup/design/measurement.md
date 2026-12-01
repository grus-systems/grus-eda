# measurement — A/B legs and evidence

Goal: step-0 **and** `--res-hist-step 4` on gcd + picorv32,
before/after tables in `docs/results.md`, plus the two named costs
(commit-order bias, stranded victims). "Before" = `BothParties`
(the shipped default, unchanged this ticket); "after" =
`Displacer` (and the `ResHistOnly` resolution where it differs).

**Resume note (2026-12-01, pass 3):** two implement runs have
landed the mechanism and drafted the entry; the review rejected
the draft for merging with IN FLIGHT cells while two legs still
run detached. Leg state below is actual at ~15:00 JST — do not
restart them; see `steps.md` for the poll-then-finalize plan and
the §3 criteria for completion vs genuine infeasibility.

## 1. What to measure

Per leg, per design, per mode:

| metric | source |
|---|---|
| unrouted census | `guided=`/`routed=`/`unrouted=` census line + `iter_progress` |
| `iter_prov` tail shape | `iter_stats` → `prov_collisions` per iteration (the `iter_prov=` census field) |
| `route_ms` | the `guided=` line's route-stage ms (same field `generate_drt_ours.sh` records) |
| peak RSS | `GRUS_DRT_MEM=1` `post_route rss=` line, or `/usr/bin/time -l` `maximum resident set size` |

Tail shape is the §2.4 trigger metric: the card fired on
`iter_prov` *rising* above the pre-change plateau under step-4.
Record the full `iter_prov` vector per leg, not just the last
entry — the question is whether displacer flattens the rise.

## 2. Leg matrix

`{gcd, picorv32} × {step0, step4} × {both-parties, displacer}` =
8 legs. `res-hist` mode is measured only where it differs from
`displacer` (step0 resolves to both-parties, so `res-hist` at step0
≡ `both-parties`; `res-hist` at step4 ≡ `displacer` — no separate
legs needed, the resolution is pinned in `tests.md` §3c).

Commands run the **release** binary directly (not the test suite —
picorv32 legs are `#[ignore]`d runtime measurements):

```sh
cargo build --release -p grus-eda
GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 \
  ./target/release/grus-eda drt \
    --tlef <tlef> --lef <lef> --def <placed.def> --guide <guide> \
    --out-def <out.routed.def> \
    --no-self-drc --res-hist-step <0|4> --ripup-mode <both-parties|displacer> \
    [--self-drc-tolerance <n> per generate_drt_ours.sh]
```

Per-design `--self-drc-tolerance`: picorv32 = 3, else 0 (same as
`generate_drt_ours.sh`). `--no-self-drc` for measurement legs (the
census/`iter_prov`/`route_ms`/RSS are what matter; self-DRC is a
separate gate run once at the end if a posture ships).

`generate_drt_ours.sh <design>` / `check_drt_ours.sh <design>` are
the committed wrappers for the *default* route — use them for the
`both-parties` step-0 leg so the recorded numbers come from the
committed script (E0-review rule: reference values from committed
scripts). The `displacer`/step-4 legs have no committed script —
run the binary directly and record the exact argv in
`docs/results.md`.

## 3. Runtime budget — actual leg states at resume (pass 3)

`workflow.toml` `timeout_sec = 7200` per subprocess; picorv32
step-0 legs ran ~6.2 h wall under heavy sibling-worktree
contention (gcd step-4 both-parties iteration searches reached
~1,754 s each). Legs run detached survive driver timeouts —
**all remaining legs must launch detached** (the gcd displacer s4
leg died precisely because it was a foreground subprocess of the
timed-out driver).

**Review-memo rules of record (2026-12-01):** do NOT restart the
in-flight legs; do NOT merge `docs/results.md` with IN FLIGHT
cells. Poll them to completion, then finalize the entry and
verdict with complete numbers. A leg that proves *genuinely
infeasible* is documented as the finding — partial `iter` vector
+ wall-time evidence + last completed iteration — which is the
honest result, not a placeholder.

| leg | state at resume | action |
|---|---|---|
| gcd bp s0 / s4, gcd disp s0 | complete, numbers in the drafted entry | none |
| gcd disp s4 | **re-run alive** (PID 46930, `nohup` 10:53 JST, argv identical to killed attempt — iters 1–3 reproduce it bit-for-bit in `bad`/`prov`). iters 1–4 done: `bad` 181→141→114→99, `prov` 7165→5628→4622→**5412** (iter-4 rise confirmed), iter-5 search in progress | **poll to completion** — `steps.md` Step 1 |
| picorv32 disp s0 | complete — unrouted=2113 (−24 vs 2137), `iter_prov` 378248,281254,272096,269072,268996,269303,269934,0, route_ms=22,305,435 (contended), RSS=767,377,408 | none — extracted into the draft entry already |
| picorv32 disp s4 | **alive** (PID 80724, since 00:17 JST, ~14.5 h wall). iters 1–3 done: `bad` 4778→4177→3802, `prov` 378248→329408→**386294** (rose at iter 3), `failed` 62→92→114, `search=` 1,715→15,905→5,644 s. Iter-4 search over bad=3802 in progress; pathological single-net searches (5,889 s, 9,631 s); log quiet since 09:40 but CPU advancing | **poll to completion** — `steps.md` Step 2; if it cannot finish in the session window, the partial vector + wall-time IS the finding |
| picorv32 bp s0 / s4 | not re-run — recorded baselines cited (byte-identical `BothParties` code path; s4 infeasible in v0.17.0) | none |

### Completion / infeasibility criteria

- **Complete**: the log shows the `guided=` census line +
  `wrote routed DEF` and the process has exited; `status.txt`
  (or an appended `EXIT=` line) records the exit status. Fill
  every table cell with measured numbers.
- **Genuinely infeasible**: (a) the process exits without a
  `guided=` line (crash/OOM — capture the log tail as evidence),
  or (b) at finalize time it is still mid-iteration after the
  bounded poll window in `steps.md` — record the last completed
  `iter N bad=/prov=/failed=/search=` vector, cumulative wall
  time, per-iteration search times, and "still running detached
  at write time — final cells updatable in a follow-up entry."
  Every table cell then carries the partial vector or an explicit
  `iter k/m complete` marker — never the literal `IN FLIGHT`.
- **Silence is not death**: per-net `net[..../N]` lines only print
  on completion and single searches have hit 9,631 s; a quiet log
  with an advancing PID/CPU-time is a live leg. Check `ps` before
  declaring anything dead.

The picorv32 s4 both-parties leg stays "infeasible" as recorded;
the displacer s4 leg's vector — complete or partial-with-evidence
— is the only step-4 picorv32 displacer evidence that exists.
Do not claim a completed step-4 picorv32 number that was not
measured, and do not leave a cell blank or marked `IN FLIGHT`.

## 4. Evidence for the two named costs

### Commit-order bias

`bad` order = `join.nets` index order (the `BTreeSet<usize>` →
`Vec` sort). Under `Displacer`, the earlier committer in `bad`
order wins every contested resource it commits before the later
committer probes. Check:

- `iter_progress` `attempted` sequence is non-increasing under
  `Displacer` (the `bad[i+1] ⊆ bad[i]` property) — if it ever
  *rises*, a kept net was pulled back in, which `Displacer` forbids;
  a rise is a bug, not data.
- Compare unrouted **sets** (names), not just counts: does
  displacer systematically strand the same nets (the earlier
  committers that win by order) vs both-parties spreading the
  re-queue? Record which net names differ.

### Stranded victims

A kept net (earlier committer or prior-iteration survivor) is never
re-evaluated — its marks stay in `occ` even if a later displacer's
next route would have fit better elsewhere. Check:

- Unrouted count delta `both → displacer` per design/step. A
  *regression* (displacer unrouted > both unrouted) is the
  victim-stranding signature e6 §2.4 predicts.
- `iter_prov` tail: if displacer reduces `prov_collisions` per
  iteration but unrouted stays flat or rises, the collisions moved
  from "both parties re-queue and maybe both fail" to "one party
  keeps a suboptimal route and the other keeps failing" — that is
  the honest-negative signal.
- gcd step-4 is the cleanest read (small, fast, has a prov tail);
  picorv32 step-0 is the scale check.

**Preliminary evidence already in hand (recorded, not final):**

- gcd s0: unrouted 80 → 78, exactly two nets flipped
  (`req_msg[28]`, `resp_msg[0]`), **zero regressions** — clean.
- picorv32 s0: unrouted 2137 → 2113 (net −24) but the name diff is
  two-way: **60 rescued / 36 newly unrouted** — the first
  stranded-victim signature at scale. `iter_prov` descends
  378248 → ~269–272k then sits on a new plateau ~29 % below the
  both-parties flat 378248 (last three iters
  269072→268996→269303→269934 — a mild late rise, record it).
  `bad` collapses 4778 → 4473 then plateaus — a persistent
  ~4,473-net collision herd remains under displacer.
- gcd s4 (re-run, iters 1–4 of 8): `prov` 7165→5628→4622→**5412** —
  descended 35 % into iter 3 then **rose 17 % at iter 4** while
  `bad` kept shrinking 181→141→114→99 and `failed` climbed
  4→5→8→10. Same non-monotone signature as picorv32 s4.
- picorv32 s4 (iters 1–3 of 8): `prov` 378248 → 329408 →
  **386294** — rose at iter 3 while `bad` fell 4778→4177→3802;
  `failed` climbs 62→92→114. Both-parties s4 was already recorded
  infeasible, so this vector may be the only step-4 picorv32
  evidence the ticket gets.

**Non-convergence watch:** both step-4 displacer legs now show a
`prov` rise mid-tail. If the remaining iterations confirm the
tail never converges (no descent to ~0 / plateau below the
both-parties rise), the §2.4 trigger symptom is *not* resolved by
the displacer rule — that is the honest-negative branch in
`decision.md`, and the results entry must say so with the full
vectors, not smooth it.

## 5. Recording

`docs/results.md` dated entry (append at end, matching existing
format — the 2026-12-01 entry already exists as a draft; this
step *finalizes* it):

- Header: date, task `drt-displacer-ripup`, designs, modes.
- Before/after table per design × step: unrouted, `iter_prov`
  vector, `route_ms`, peak RSS — `both-parties` vs `displacer`.
- **No `IN FLIGHT` cells at merge.** Every cell is a measured
  number, an explicit `infeasible` (with the §3 evidence), or a
  partial vector labeled `iters k/m complete, still running at
  write time` — the rejected draft's literal `IN FLIGHT` tokens
  must all be replaced.
- Commit-order-bias and stranded-victim verdict paragraphs (the
  §4 checks, with the actual net names / counts).
- Ship-posture recommendation feeding `decision.md` — including
  the explicit non-convergence statement if the step-4 tails
  confirm it (§4 watch).
- Exact argv per leg + what ran vs untested (E0 rule 9), naming
  the killed gcd attempt, its detached re-run, and each leg's
  final state (completed / still-running-partial / crashed).

`docs/e6-negotiation.md` §2.4 gets a one-line pointer to the
results entry once numbers exist (`docs.md`).

## Files

- `docs/results.md` (the dated entry — written after legs run)
- `docs/e6-negotiation.md` (§2.4 pointer — `docs.md`)
- `kurena/tasks/drt-displacer-ripup/design/measurement.md` (this file)
