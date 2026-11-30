# measurement — A/B legs and evidence

Goal: step-0 **and** `--res-hist-step 4` on gcd + picorv32,
before/after tables in `docs/results.md`, plus the two named costs
(commit-order bias, stranded victims). "Before" = `BothParties`
(the shipped default, unchanged this ticket); "after" =
`Displacer` (and the `ResHistOnly` resolution where it differs).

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

## 3. Runtime budget

`workflow.toml` `timeout_sec = 7200` per subprocess; picorv32
step-0 legs run ~46–68 min each under contention, step-4 was
infeasible (>55 min iteration-2 search). Plan:

- **gcd legs** (4): seconds-to-minutes each — run inline.
- **picorv32 step-0 both/displacer** (2): ~1–1.5 h each — run
  detached (`kurena`/`nohup`), collect stderr census + `post_route
  rss=` on completion.
- **picorv32 step-4 both/displacer** (2): previously infeasible —
  attempt with a hard timeout; if iteration-2 search exceeds the
  budget again, record "infeasible at step 4" honestly for **both**
  modes (the comparison is then step-0-only for picorv32, and the
  step-4 evidence is gcd + the recorded infeasibility). Do not
  claim a step-4 picorv32 number that was not measured.

Total worst case ~4–5 h of picorv32 routing; run legs in parallel
where memory allows (each is single-process rayon; RSS is the
constraint — check `post_route rss=` from prior legs before
parallelizing two picorv32 runs).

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

## 5. Recording

`docs/results.md` dated entry (append at end, matching existing
format):

- Header: date, task `drt-displacer-ripup`, designs, modes.
- Before/after table per design × step: unrouted, `iter_prov`
  vector, `route_ms`, peak RSS — `both-parties` vs `displacer`.
- Commit-order-bias and stranded-victim verdict paragraphs (the
  §4 checks, with the actual net names / counts).
- Ship-posture recommendation feeding `decision.md`.
- Exact argv per leg + what ran vs untested (E0 rule 9).

`docs/e6-negotiation.md` §2.4 gets a one-line pointer to the
results entry once numbers exist (`docs.md`).

## Files

- `docs/results.md` (the dated entry — written after legs run)
- `docs/e6-negotiation.md` (§2.4 pointer — `docs.md`)
- `kurena/tasks/drt-displacer-ripup/design/measurement.md` (this file)
