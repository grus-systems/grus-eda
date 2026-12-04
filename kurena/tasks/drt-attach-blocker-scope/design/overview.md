# drt-attach-blocker-scope — Overview

> Quality ticket: the routing output is **expected to change** on
> `displacer` postures (the opt-in s4 legs); `BothParties` postures
> must stay byte-identical. `drt-neg-attach-stub` (v0.18.8) shipped
> the attach-blocker rip-up extension: on the hard iteration, every
> `Refused` pin's `AttachCensus.blockers` set — the foreign `Net`
> owners recorded during that pin's offer evaluation — unions into
> a one-shot re-queue of `ATTACH_EXT_SOFT_ITERS` (3) soft iterations
> plus a new hard. The blocker sets are over-broad by construction:
> `collect_foreign_owners` records owners on **every** `Foreign`
> verdict across **every** node of the pin's offer row, including
> nodes that classify `OFFER_CLEAN` (a clean sibling exists, so the
> node cannot be the wall) and nodes the wave never grew into
> (`try_pin_paint` skips them `not_in_tree` before any occupancy
> scan — those marks were never evaluated as walls for that pin).
> This ticket narrows the re-queue set to the owners that can
> actually wall a refused pin, and re-measures.

## What exists (verified against code on this HEAD)

- `route_one_net` (`crates/grus-eda-core/src/drt/maze.rs` ~4428):
  seed → wave (`extend_once` + `absorb_taps` until every attachable
  pin is `connected`) → extraction loop (`try_pin_paint` per
  connected pin) → `NetOutcome`. `run.in_tree` is **final only
  after the wave dies** — it is partial while offers are built.
- `attach_offers` (~4574): built once per attempt when
  `wave_steer && mode == OccMode::Enabled` (true on every measured
  posture, soft and hard iterations alike). The tuple is
  `(Vec<Vec<AttachOffer>>, Vec<AttachBlockers>)`: `offers[pi][k]`
  is parallel to `topo.attach[pi][k]`, but the paired `blk` is
  **per-pin** — one `AttachBlockers` accumulated across all of the
  pin's offer nodes via the `&mut b` passed to each
  `attach_offer` call (~4584–4610).
- `attach_offer` (~5395): evaluates ONE node `v` for pin `pi` —
  the `try_pin_paint` candidate evaluation restricted to `v`, with
  `v` treated as in-tree. Returns `AttachOffer { price, cls }`;
  `cls ∈ {OFFER_CLEAN, OFFER_FOREIGN, OFFER_IMMOVABLE, OFFER_NONE}`
  with precedence clean > foreign > immovable > none (~5579). On
  every `AttachVerdict::Foreign` it calls
  `collect_foreign_owners(hits, own, blk)` (~5462 Proj arm,
  ~5537 Access arm) — **before** the `!prov_enabled` early
  `continue`, so hard-iteration (gate-off) verdicts collect too.
  That is load-bearing: the census is last-attempt-wins and a
  refused pin's last attempt IS the hard one.
- Post-wave attribution (~4869): once `run.in_tree` is final, the
  fold counts offer classes per node (with the `in_tree` split for
  `OFFER_CLEAN`) and copies `blk[pi]` wholesale into the attempt
  tally: `blk_net`/`blk_pin` counts plus `blk_nets` (the owner set
  itself). `fold_attach_census` (~619) moves `blk_nets` into
  `AttachCensus.blockers[pin]` (~673), last-attempt-wins.
- `AttachCensus.blockers` (~404) has exactly one consumer: the
  attach-blocker rip-up extension in `route_nets` (~8203), gated
  `!attach_ext_done && displacer` — `Displacer`/`ResHistOnly`
  postures only. It reads `rec.iter == it && rec.hard &&
  Refused` pins' blocker sets, resolves `NetId`s through `net_idx`,
  retains committed routes, and re-queues them. `blk_pin` (io-port
  `Pin` owners) is census-display only — the extension never reads
  it.
- `try_pin_paint` (~5621): the extraction-time evaluator. Skip
  order puts **`not_in_tree` (~5694/~5781) before any occupancy
  scan** — a node outside the tree is never a candidate, so foreign
  marks on it cannot wall this pin's attach. `OFFER_CLEAN` nodes
  always yield ≥1 clean candidate that pools ahead of every
  foreign one (clean sorts first regardless of score); a `Refused`
  pin gets past such a node only via `ClosureResult::Reject`
  consuming the try — a self-spacing outcome foreign marks cannot
  influence.
- Probe side (`src/drt/probe.rs` `attach_crosstab` ~678): reads
  `rec.blk_net`/`rec.blk_pin` **counts** for the `offer-blk`
  crosstab lines — never `blk_nets`, never `AttachCensus.blockers`.
  The narrowed sets therefore shrink the printed `blk_net`/`blk_pin`
  totals on every posture that builds the table; no route decision
  reads them under `BothParties`.

## The defect

Phase-A attribution (`drt-neg-attach-stub`, `docs/results.md`
2026-12-04) showed every `neg_attach_stub` pin's dominant offer
class was `clean_miss` — clean offers on nodes the wave never grew
into — while in-tree candidates evaluated `Foreign` and named `Net`
blockers. But `blk` does not distinguish *where* a foreign verdict
fired: it unions owners across the pin's **entire** offer row —
out-of-tree nodes of every class (marks `try_pin_paint` skips
`not_in_tree` before scanning) and in-tree `OFFER_CLEAN` nodes
(foreign candidates that pool behind a clean sibling and can
never be the wall). The extension then re-queues nets that wall
nothing the refused pin evaluated — wasted rip-up budget that can
itself fail a previously-clean blocker route (the named regression
risk of the extension).

The committed s4 extracts quantify the inflation: on picorv32 s4
the 588 refused `neg_attach_stub` pins saw 1,476 `clean_miss`
(out-of-tree clean) offer nodes against 2,481 `foreign` nodes —
and **`clean_tree = 0` / `tried = 0`**: every clean offer was
out-of-tree and no refused pin's hard attempt painted a candidate,
so every in-tree evaluated candidate was `foreign_gate_off`-walled. The
owners behind those skips are the measured wall; everything else
in `blk` is noise the extension currently rips up anyway.

## The criterion (decision)

A foreign owner enters `AttachCensus.blockers[pin]` — and
`tally.blk_net`/`blk_pin`/`blk_nets` — **iff** it was recorded on a
`Foreign` verdict at offer node `v ∈ topo.attach[pi]` such that:

1. `run.in_tree[v]` at the post-wave fold (the same set
   `try_pin_paint` admits), **and**
2. `offers[pi][k].cls != OFFER_CLEAN` where `k` indexes `v`
   (equivalently `cls == OFFER_FOREIGN` for any node that
   contributed owners — foreign > immovable > none in the
   precedence, and only clean/foreign nodes ever produce foreign
   verdicts).

`model.md` §4 argues why this still covers every wall a refused pin
hits; `steps.md` gives the data-flow change. The short version:
`blk` becomes **per-(pin, node)** inside `attach_offers`, and the
existing post-wave fold — where `in_tree` and `cls` are both
final — unions only the kept nodes' sets.

This is the spec's "documented equivalent": `collect_foreign_owners`
still records into the per-node scratch *during* `attach_offer`
(it cannot know `in_tree`/`cls` yet — `cls` is computed at the
same call's end and `in_tree` is partial pre-wave), but owners on
`OFFER_CLEAN` or out-of-tree nodes never survive the fold — they
never enter `AttachPinTally.blk_*`, `AttachCensus.blockers`, the
crosstab counts, or the re-queue set. The measured blocker counts
(`offer-blk blk_net`/`blk_pin` lines, `blk_nets` set sizes) are
exactly the kept sets, before vs after.

## Decisions

1. **Scope at the census fold, not inside `attach_offer`.**
   `run.in_tree` is partial while offers are built (pre-wave) and
   final only after the wave dies; `attach_offer` cannot see the
   final tree. Per-node `AttachBlockers` are carried alongside the
   offers and merged at ~4869 where both `in_tree` and `cls` are
   known. `attach_offer`'s signature and `collect_foreign_owners`
   are unchanged — `blk` just accumulates one node's owners instead
   of the pin row's.
2. **Narrow `blk_net`/`blk_pin`/`blk_nets` together.** The counts
   and the set must stay consistent (the crosstab prints the counts;
   the extension reads the set through the fold). All three get the
   same kept-node union — a documented equivalent of the spec's
   "owners only" wording, and the only self-consistent choice.
3. **Keep collecting under `hard`.** Foreign verdicts on the hard
   iteration still record owners — the refused pin's last attempt
   is the hard one, and narrowing (not disabling) is what the
   extension consumes. The `!prov_enabled` gate placement is
   untouched.
4. **Extension site unchanged.** `route_nets` ~8203 keeps reading
   `attach_census.blockers`; it simply receives a narrower set.
   `displacer` gating, `ATTACH_EXT_SOFT_ITERS`, cap arithmetic, and
   rip-up mechanics are untouched.
5. **Measurement**: picorv32 s4 + gcd s4 re-measure (primary —
   the postures where the extension fires), picorv32
   steered-default + gcd default non-regression (routes must stay
   byte-identical; only observational `offer-blk` lines move),
   determinism double-run, `grus-eda drc` findings + antenna
   counts on pre/post s4 DEFs, `.log` extracts committed per
   convention, `docs/results.md` before/after entry.

## Hard constraints carried from the spec

- Determinism: double-run byte-identical DEF on ≥1 posture.
- Unrouted nets **and** pins must not increase vs the v0.18.8
  post-fix numbers on the measured postures (picorv32 s4: 1,094
  nets / 2,732 pins; gcd s4: 30 nets).
- No new DRC/antenna findings vs the same posture pre-change.
- `BothParties` postures byte-identical (route digests + DEF xxh3
  hold; the extension never reads the census there).
- `test_unrouted_probe_*` legs keep passing — s4 literals are
  re-measured and re-pinned where the route legitimately moved;
  default-posture literals must not move at all.
- Long legs: baseline legs run in the **main checkout** `runs/`
  dirs (pre-change `dev`, survives merge); post-change legs run
  **attended in the worktree** — `approve = "on_pass"` deletes the
  worktree at merge, so no leg may still be in flight (kurena#39).
- `cargo test --workspace --profile verify` + clippy
  `-D warnings`.

## Risks

- **Under-coverage → unrouted regression.** If a refused pin's
  true wall sits only on an out-of-tree node (indirect wave
  re-pricing benefit, not a direct wall) the narrowed set could
  fail to re-queue a net whose marks would have helped. The
  `OFFER_CLEAN` exclusion has a named edge case (model.md §4.2):
  a `reject_exhausted` pin's foreign fallback candidates on an
  in-tree clean node — absent from the measured population
  (`clean_tree = 0`, `tried = 0` on both s4 legs). The
  four-posture measurement is the gate; acceptance pins
  unrouted-not-increase on both s4 postures.
- **`blk` granularity is per-node, not per-candidate.** Within a
  kept `OFFER_FOREIGN` node, `attach_offer` evaluates candidates
  `try_pin_paint` might skip (tried-set consumption, shape-level
  differences). Residual over-inclusion is bounded to one node's
  owner set — documented, spec-sanctioned granularity.
- **Memory estimate churn.** `attach_offers_bytes` (~3938)
  budgets one `AttachBlockers` + two `BTreeSet<u32>` estimates per
  pin; per-node sets multiply the `AttachBlockers` struct count by
  `topo.attach[pi].len()`. The estimate must be updated in step and
  stays a `~` proxy (the `drt: mem` census column).
- **picorv32 legs are ~20–35 min each** — measure runs launch
  detached with output teed to scratch; committed `.log`s come
  from green-proof runs.
- **Strict-pin early return.** `attach_offer` returns
  `OFFER_CLEAN`/price 0 for `strict.contains(&v)` before any scan
  (~5416) — strict nodes never contribute owners, mirroring
  `try_pin_paint`'s Strict attach (a strict node in-tree means
  Attached, never Refused). Access-only landing nodes still
  evaluate fully, so strict-pin access walls stay covered —
  unchanged from v0.18.8.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (per-node blocker sets in
  `attach_offers`, fold-site union, census field docs, memory
  estimate, unit-test helper)
- `crates/grus-eda-core/tests/drt.rs` (re-pinned s4 literals,
  offer-blk before/after recording)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `Cargo.toml` (workspace version bump, same commit)
- `tests/designs/gcd/*.drt.attach-blocker-scope.*.log`,
  `tests/designs/picorv32/*.drt.attach-blocker-scope.*.log`
  (committed extracts, `.log` convention)
