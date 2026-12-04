# docs — records to finish

The 2026-12-04 review memo requires five record items. This file
specifies each exactly. Every number below was verified against
the raw logs in the main checkout on 2026-12-04 — cite them, do
not re-derive.

## 1. `docs/results.md` — rewrite the 2026-12-04 entry tail

The entry `### 2026-12-04 — perf-drt-res-hist-mem: M1
attribution, two output-invariant fixes, post-fix leg` currently
ends with "Leg still in flight at write time", a "RAM floor
(provisional)", and "Untested: picorv32 iter-6+ census rows (in
flight)". Keep the M1 attribution and M0-parity sections; replace
that tail with:

**Post-fix picorv32 s4 leg — COMPLETED** (both fixes `0c39ffe` +
`6d6a531`, main checkout `tests/designs/picorv32/runs/
drt-res-hist-mem-fix2/`, same flags/samplers as M1):

- Final: `guided=6744 routed=5292 unrouted=1452 projected=146
  collisions=0 area_patches=15 area_residuals=0 iterations=8
  route_ms=7475236`; `drt: total 7475.283627042s` ≈ 2h04m.
- DEF `picorv32.drt.s4.mem.def`: 6,075,754 B, sha256
  `3804c7bf94a113a3a58192cd96a91ad7d3f1b653ccdfc2cde9594bf5ce46cb6c`
  — over the 1 MB commit threshold, so the digest + extract are
  the committed artifacts (AGENTS §2); the DEF stays in
  gitignored `runs/`.
- iter-6/7/8 `drt: mem` census rows (quote `search_end` +
  `commit_end`; iter-8 is the hard arm — `commit_end` only, no
  `search_end` row exists):
  - iter 6: `rss=11856642048` both phases; `outcomes=
    40613068 outcomes_r=3164/40557100 outcomes_f=124/55968`;
    commit_end `demand=25501296 prov=49745696 prov_pins=0
    displacers=255528`; `resmap=150322656`; `bad=3288`.
  - iter 7: `outcomes=42372188 outcomes_r=3032/42313804
    outcomes_f=134/58384`; commit_end `demand=25356856
    prov=42287024 displacers=242256`; `resmap=171691584`;
    `bad=3166`.
  - iter 8 (hard): `outcomes=0` (the hard arm records no
    provisionals); `resmap=190868160`; `bad=3018`;
    `post_route rss=11856642048 … routes=4781580
    residuals=323712`; `post_emit rss=11856642048
    net_geoms=5212976`.
  - Reading: `rss=` is `ru_maxrss` hi-water — flat at
    11,856,642,048 B (~11.9 GB) from iter-6 `search_end`
    through `post_emit`; every tracked field stays small
    (`resmap` ≤ 190 MB, `prov` ≤ ~50 MB, `outcomes` ≤ ~42 MB,
    `cache=` 443,951,332 constant, `attempt_hi` 217,516,920).
- Footprint-vs-RSS: vmmap `Physical footprint` peaked at
  **43.9 GB** during the iter-6/7 searches, held ~20–40 GB
  through iters 6–8, and read 9.3 GB at exit. The ~30 GB gap
  between the footprint peak and the 11.9 GB RSS hi-water is
  malloc retained-empty zones ("Malloc Small (empty)" ≈ 42 GB
  virtual at the last sample) plus swap — allocator-hoarded
  churn residue, not live routing state. **The leg completed on
  the 16 GB host via swap** — the acceptance completion
  branch, not a RAM floor. Residual driver (untracked by the
  census): per-attempt `NetRun`/search transients and the
  closure pair frontier on monster nets — iter-6 `drt: phases`
  shows `closure=5757.7s` of `route=6146.4s` with
  `cl_pairs=2838378295` pops (the seen-gate bounds
  re-generation; genuine frontier volume on `net[4980]`-class
  nets remains). Named residual, not a floor.
- Comparison: steered-default leg CS
  (`tests/designs/picorv32/picorv32.drt.closure-cost.cs.log`)
  routed the same `guided=6744` with `unrouted=1814
  iterations=8 route_ms=1140737` — this leg's unrouted 1452 is
  **−19.9 %** (routed +362). State the caveat: CS is the
  shipped default posture (wave-steer on, default rip-up,
  res-hist off) vs this leg's `--res-hist-step 4
  --ripup-mode displacer` — the delta prices the posture, not
  an isolated variable; `route_ms` 7,475,236 vs 1,140,737
  (~6.6×) means s4+displacer is a quality lever, not a
  wall-time win.
- Intermediate leg (one sentence): the post-fix-1 leg
  (`runs/drt-res-hist-mem-postfix/`, `0c39ffe` only) completed
  iters 1–4 and was killed in the iter-5 search — vmmap peak
  31.3 GB — the measurement that named the `LayerPieces`
  re-generation term and motivated `6d6a531`.
- Counter semantics (memo item 4 — state explicitly): "output-
  invariant / work counters identical" means the
  routing-decision counters are identical — DEF sha256, unrouted
  census, `drt: res iter=`/`drt: res totals` (byte-identical on
  gcd across all three legs AND on picorv32 iters 1–5 vs the M1
  leg), `drt: iter` non-time counters, and every `drt: phases`
  counter **except `cl_pairs`**. `cl_pairs` (the printed name
  of the `cl_pair_evals` field — pair pops evaluated)
  legitimately dropped because it counts the churn fix B
  eliminated: gcd iter-2 1,960,181→688,049; picorv32 iter-1
  307,410→114,443, iter-5 2,672,175,719→714,837,755.
  `cl_fills`/`cl_rejects`/`cl_fixr`/`cl_fpr`/`cl_voids`/
  `cl_solid`, `pq_pops`/`deaths`/`paint`/`rounds`, `ec_memo_*`
  are all identical. `cl_seen_skips`/`cl_notch_pairs`/
  `cl_try_fills`/`cl_pieces` are internal `PhaseStats` fields
  that are never printed. The `6d6a531` commit message's gate
  claim ("every `drt: res iter=` work counter and every
  `drt: iter` non-time counter identical") is literally
  accurate — `cl_pairs` lives on `drt: phases`/`drt: hard`
  lines — and its body already discloses the observational
  counters; this paragraph is the correction of record so the
  entry is not misread as "every counter identical". No commit
  amendment — the history stays as committed.
- "What was run" tail: replace the in-flight caveats with —
  legs completed as above; extracts committed; parity argument
  = gcd DEF sha256 + identical counters through picorv32
  iter-5 (no pre-fix picorv32 DEF exists — M1 was killed before
  emit; state that honestly); `cargo test --workspace
  --profile verify` + clippy green on the final tree.

Also: the 2026-12-03 entry's "picorv32 M1 attribution leg
launched detached … results pending" gets a "(completed — see
the 2026-12-04 entry)" pointer.

## 2. Committed extracts

`tests/designs/picorv32/picorv32.drt.res-hist-mem.{m1,postfix}.log`
— new files, extracted in the **main checkout** from the raw
`route.log`s (gitignored `runs/`):

- `m1` ← `tests/designs/picorv32/runs/drt-res-hist-mem/route.log`
  (pre-fix attribution leg).
- `postfix` ← `tests/designs/picorv32/runs/drt-res-hist-mem-fix2/route.log`
  (the completed post-fix leg — the record the results entry
  describes; the intermediate fix-A-only leg
  `runs/drt-res-hist-mem-postfix/` gets no committed extract,
  its numbers are cited in results.md from the raw log).

Keep ONLY: `drt: mem` (all points), `drt: res` (iter + totals),
`drt: phases`, `drt: iter N bad=` summaries (NOT the
`nets X/Y` progress lines), `drt: hard done` + `drt: hard top`,
and the emit block (`== drt emit`, `guided=`,
`self_drc_verdict`, `wrote routed DEF`, `drt: total`).
Suggested filter:

```
grep -E '^(drt: (mem|res|phases|iter [0-9]+ bad=|hard)|== drt emit|guided=|self_drc_verdict|wrote routed DEF|drt: total)' \
  tests/designs/picorv32/runs/<dir>/route.log \
  > tests/designs/picorv32/picorv32.drt.res-hist-mem.<tag>.log
```

Sanity: the postfix extract ends with the emit block +
`drt: total 7475.283627042s`; the m1 extract has no `guided=`
line (killed in iter-6 search). Expected size is hundreds of
lines each — if the filter leaks `drt:   net[…]` lines or
progress spam, tighten it before committing.

## 3. `docs/e6-drt.md` §7 — extend the `GRUS_DRT_MEM` paragraph

The "Resident footprint" paragraph (~L1067–1102) still describes
only the pre-v0.18.5 census. Append (don't rewrite) coverage of
the shipped fields: the `phase=search_end`/`commit_end` split
on `drt: mem iter=`; `bad=`; `outcomes=`/`outcomes_r=`/
`outcomes_f=`; `attempt_hi_run=` beside `attempt_hi`; `cache=`;
`resmap=`/`demand=`/`prov=`/`prov_pins=`/`displacers=` as
`btree_est` estimates; the resident-length fields (`res_of`/
`hist`/`unrouted`/`topos`/`attach_census`/`iter_stats`); the
throttled `drt: mem commit i/N` rows; `map_est=` on `drt: res`;
and the `mem.rs` helpers behind them (`btree_est`,
`netrun_bytes`). Tie the fields to the two fixes already
documented inline (the `cells_sorted`/`intersect_sorted` write
path ~L821, the `LayerPieces` seen gate ~L906) and close with
the post-fix measured bound: picorv32 s4 iter-8 census reached,
peak phys_footprint 43.9 GB transient vs 11.9 GB RSS hi-water,
unrouted 1452 vs steered 1814 — the footprint residual is
allocator-retained churn on monster nets, named not fixed.

## 4. `docs/status.md` — correct the posture line

The `Last updated: 2026-12-04 (v0.18.5 perf-drt-res-hist-mem …)`
entry currently ends "…iter-6 parallel-search retain set still
exceeds 16 GB RAM (>40 GB transient, census-untracked
outcome/attempt content), RAM floor documented in
`docs/results.md` 2026-12-04". Replace that clause with the
completion record (iter-8 census reached on the 16 GB host via
swap; peak phys_footprint 43.9 GB vs RSS hi-water 11.9 GB;
unrouted 1452 vs steered-default 1814). Keep the entry's
existing one-parenthetical style.

## 5. Commit/message conventions

- `docs:` commit carries `docs/results.md` + `docs/e6-drt.md` +
  `docs/status.md` + both picorv32 extracts together — the
  extracts are the evidence the entry cites (same-commit rule).
- `test:` commit carries the `maze.rs` test-module pin
  separately.
- No version bump: no functional change lands in this closeout
  (0.18.5 already covers the ticket's code changes).
- Agent trailer per AGENTS §5; Conventional Commits, English.
