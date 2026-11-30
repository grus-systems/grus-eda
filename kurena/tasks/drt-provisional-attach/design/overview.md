# drt-provisional-attach — overview

Spec of record: `docs/e6-negotiation.md` §3.2–3.4 — Mechanism B of
the negotiated-congestion design (the doc header reads "rev 5";
`spec/goal.md` cites "rev 4" — the §3.2–3.4 text is the contract
and is what this design implements). Last of the three E6
negotiation tickets: `drt-attach-probes` (v0.16.2) and
`drt-res-hist` (v0.17.0, opt-in) are landed.

## Problem

`try_pin_paint` (`maze.rs` ~L3695) refuses every attach candidate
that touches *any* foreign mark — `fill_blocked` is the unconditional
verdict, "unlike `edge_cost`, emit never gets a soft pass". A attach
corridor sealed by one foreign `Net` is as final as `Obs`: the pin
dies `Unattachable` with no collision record and no re-queue, even
though rip-up could free the corridor next iteration.
`neg_attach_stub` is the largest single unrouted class on both
measured designs (picorv32: 1,230 of 2,544 negotiation pins at the
v0.16.1 probe census — stale since `drt-attach-probes` moved the
unrouted population without re-running the probe leg).

The wave already has the soft/hard contract this stage lacks:
`hit_verdict` prices foreign `Net`/`Pin` hits in soft
`OccMode::Enabled` iterations, `probe_collisions` records them at
commit, and `route_nets` re-queues both parties. Mechanism B gives
`try_pin_paint` the same contract — with two attach-specific
wrinkles the wave never needed: candidate *pooling* across the
`Proj`/`Access` classes (today's early-return `Proj`-loop-then-
`Access`-loop order would let a provisional `Proj` beat a clean
`Access`), and a tried-set discipline that keeps foreign-hit
evaluation from consuming retries.

## Mechanism decision

Per `docs/e6-negotiation.md` §3.2, implemented inside
`try_pin_paint` — no new scan machinery, no new commit path:

1. **Gate**: provisional attach exists only when
   `!hard && mode == OccMode::Enabled`. `route_one_net` already
   carries all four context values (`hist`, `hard`, `mode`,
   `res_hist`); `try_pin_paint` gains them as parameters. The hard
   iteration (`hard = true`) and `OccMode::Disabled` runs keep
   today's unconditional foreign-mark block — `Disabled` skips
   `probe_collisions` at commit, so a provisional attach there
   would commit unrecorded violations.
2. **Classification**: each candidate's occupancy hits split three
   ways — `Obs`/foreign-`ObsPin` → immovable refusal (hard skip,
   consumes its tried entry); foreign `Net`/`Pin` only →
   *provisional* candidate when the gate is open, inadmissible
   otherwise; neither → clean.
3. **Pooling**: every admissible untried `Proj` (shape × in-tree
   attach node, `x == cx || y == cy`, `mask.seg_allowed`) and
   `Access` (in-tree landing, default via pair, untried arc)
   candidate gathers into one list sorted by
   `(k_foreign > 0, score, Proj-before-Access, original order)` —
   clean strictly precedes provisional regardless of score;
   `Proj` wins score ties (today's preference). The first
   candidate painted is the one `close_self_spacing` judges; a
   `ClosureResult::Reject` consumes its try and the `'outer`
   retry advances to the next-best candidate.
4. **Score**: the full edge extra-cost formula on the candidate's
   foreign hits and covered cells —
   `(OCC_PENALTY + hist·HIST_STEP) · k_foreign +
   res_hist.step · Σ res_hist[cell]`, per-resource deduped,
   gated `!hard && Enabled && res_hist.pricing()` exactly like
   `edge_cost`. `shape_cells` = the committed rects
   (`stub_committed_rect` for stubs, placed via rects + upper stub
   for `Access`) — never the un-endcapped `exempt_obs` paint.
5. **Tried-set discipline**: only immovable refusals consume
   `tried_proj`/`tried_arc` (`tried_arc` insertion on
   `Obs`/`ObsPin` is new — today the `Access` loop only
   `continue`s). Foreign-hit evaluation consumes none;
   `ClosureResult::Reject` consumes the painted candidate's try
   through the existing `AttachElem` arm.
6. **Safety invariant** (depends on `drt-attach-probes`, landed):
   every provisional attach emits the same `EdgeProbe`s a clean
   attach would, so `probe_collisions` at commit records ≥1
   `prov`/`prov_pins` `Collision` — foreign `Net` → both parties
   re-queue, foreign `Pin` → the attaching wire net only. A
   provisional attach can never reach emit unresolved: negotiation
   clears it, or the hard iteration blocks it and the pin lands in
   the unrouted report named.

Rejected alternatives:

- **Sequential loops kept, provisional flag per candidate.** A
  provisional `Proj` would beat a clean `Access` by enumeration
  order — the spec's pooling requirement exists precisely to
  forbid this.
- **Provisional attach under `Disabled`.** `probe_collisions` is
  skipped there; violations would commit unrecorded and
  un-re-queued, breaking both byte-identity and the §3.3
  invariant.
- **Reusing `hit_verdict` for classification.** Its
  `Disabled → Some(0)` arm prices foreign hits as free — correct
  for the wave (no negotiable marks matter) but wrong for attach,
  where `Disabled` must keep the hard block. Attach needs its own
  three-way verdict.
- **Attach-cost-aware wave steering** (§3.4). The wave commits to
  the first-reached attach node, so candidates behind a contested
  corridor are never explored — recorded as follow-up work, not
  silently assumed.

## Honesty contract

- Gate is exactly `!hard && mode == OccMode::Enabled`;
  `OccMode::Disabled` and the hard iteration are byte-identical to
  pre-change behavior — `GCD_OCC_OFF_DIGEST` and the routed-DEF
  golden must not move for reasons this change introduces.
- Clean candidates strictly precede provisional ones across the
  pooled list — prove-it-red: a clean candidate whose
  `res_hist` score is inflated past every provisional score still
  wins.
- `Proj` wins score ties; among provisionals the lower
  `k_foreign`/score wins.
- Every provisional attach produces ≥1 `prov`/`prov_pins`
  collision at commit — pinned by replaying `probe_collisions`
  over a `route_one_net` `Routed` outcome's probes.
- Tried-set discipline pinned at `try_pin_paint` level:
  immovable refusals consume, foreign evaluation does not,
  `Reject` advances.
- `neg_attach_stub` re-measured via `drt::probe` on picorv32
  before/after; unrouted census, `route_ms`, peak RSS, and
  hard-iteration wall time recorded on gcd + picorv32; new
  residual classes named, not smoothed.
- Probe semantics unchanged: `probe_unrouted`'s occupancy carries
  no `Net`/`Pin` marks (`premark_marks(.., io_pin_marks = false)`)
  so `k_foreign` is always 0 there — provisional attach never
  engages and probe `route_one_net` output is byte-identical.
  Class-count movement comes only from the changed unrouted input
  set.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `try_pin_paint`
  restructure (gather/classify/score/sort/paint), candidate
  struct, unit pins in `mod tests`.
- `crates/grus-eda-core/tests/drt.rs` — digest re-pins, census and
  probe-literal updates that move.
- `Cargo.toml` — `[workspace.package]` 0.17.0 → 0.17.1 (AGENTS.md
  §5; spec `## Files` omits it but the bump is mandatory).
- `tests/designs/gcd/gcd.drt.ours.routed.def` +
  `gcd.drt.ours.reference.json` — regenerated via the committed
  scripts **iff** the gcd route moves (expected: provisional
  attaches change soft-iteration outcomes).
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`,
  `docs/e6-negotiation.md` (implementation-status header).

Out of scope: wave-side attach steering (§3.4); `neg_attach_port`
(topo-stage, different site); `geom_*` classes; `MAX_ITERS`;
`patch_net_min_area`; fill-level negotiation (`close_self_spacing`
keeps `fill_blocked`'s unconditional verdict — the foreign-blocked
notch `Unattachable` edge case stays named per §3.2).
