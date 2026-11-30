# drt-provisional-attach: soft-pass attach negotiation

Design spec: `docs/e6-negotiation.md` §3.2–3.4 (rev 4) — Mechanism B.
Depends on `drt-attach-probes` (attach paints must emit probes or
provisional attaches commit silently) and `drt-res-hist` (candidate
scoring consumes `res_hist`).

`neg_attach_stub` is the largest single unrouted class on both
measured designs (picorv32: 1,230 of 2,544 negotiation pins):
`try_pin_paint` refuses every attach candidate touching *any*
foreign mark — "unlike `edge_cost`, emit never gets a soft pass" —
so a corridor sealed by one foreign net is as final as OBS, even
though rip-up could free it next iteration. The pin dies
`Unattachable` with no collision record and no re-queue.

## Required changes (per `docs/e6-negotiation.md` §3.2 — the doc is
the spec of record)

1. `try_pin_paint` gains `hard`, `mode`, the net's `hist`, and
   `&ResHist` through `route_one_net` (which already carries
   `hard`/`mode`/`hist` for the wave).
2. Provisional attach enabled **only when `!hard &&
   mode == OccMode::Enabled`**: `OccMode::Disabled` runs soft
   iterations but skips `probe_collisions`, so provisional attaches
   there would commit unrecorded violations — `Disabled` keeps
   today's unconditional foreign-mark block.
3. In soft enabled iterations: a candidate refused *only* by
   foreign `Net`/`Pin` hits becomes provisionally attachable —
   painted, probed, pin marked connected. `Obs`/`ObsPin` refusals
   remain hard skips.
4. **Pooled candidates**: gather every admissible untried `Proj`
   (shape × in-tree attach node, `x == cx || y == cy`,
   `mask.seg_allowed`) and `Access` (in-tree landing, untried arc)
   candidate into one list ordered lexicographically by
   `(k_foreign > 0, score, Proj-before-Access, original order)` —
   clean strictly precedes provisional regardless of score; the
   first candidate whose paint survives `close_self_spacing`
   connects.
5. Candidate score = full edge extra-cost formula on the
   candidate's foreign hits and covered cells:
   `(OCC_PENALTY + hist_net·HIST_STEP) · k_foreign +
   RES_HIST_STEP · Σ res_hist[shape_cells(candidate)]`,
   per-resource deduped.
6. **Tried-set discipline**: only immovable refusals
   (`Obs`/`ObsPin`) consume `tried_proj`/`tried_arc`; a candidate
   painted then rejected by `ClosureResult::Reject` consumes its
   try so the retry advances.
7. **Safety invariant**: every provisional attach records ≥1
   provisional `Collision` at commit via `probe_collisions`
   (depends on `drt-attach-probes`) — foreign `Net` hits → `prov`
   (both parties re-queue), foreign `Pin` hits → `prov_pins`
   (attaching wire net only). A provisional attach can never
   survive to emit unresolved.
8. Hard iteration unchanged: foreign marks block, no provisional
   attach, unresolved pins fail named. `stub_blocked` keeps its
   meaning for true seals; the foreign-blocked-notch
   `Unattachable` edge case stays named (§3.2).

## Explicitly out of scope

Attach-cost-aware wave steering (§3.4): the wave commits to the
first-reached attach node, so candidates behind a contested
corridor are never explored — recorded as follow-up work, not
silently assumed.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `try_pin_paint`,
  `route_one_net` signature chain, candidate pooling/ordering
- `crates/grus-eda-core/tests/drt.rs` — pins (ordering, gating,
  safety invariant)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`

Out of scope: wave-side attach steering; `neg_attach_port`
(topo-stage, different site); `geom_*` classes; `MAX_ITERS`.
