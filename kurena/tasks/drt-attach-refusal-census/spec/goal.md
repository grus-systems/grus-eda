# drt-attach-refusal-census: attribute attach refusals per pin

`docs/e6-negotiation.md` Mechanism B (`drt-provisional-attach`) landed
verified-but-inert: foreign-carrying attach candidates pool
(`foreign_pooled` 6 on gcd / 66 on picorv32 over soft iters) yet a
clean candidate always wins the sort, so `prov_painted=0` and routed
output is byte-identical. The `neg_attach_stub` residue — the
largest negotiation class (picorv32: 1,539 pins / 1,344 nets of the
3,489 probed; negotiation share 84.6%) — is therefore NOT explained
by a missing attach soft-pass. Its pins' real-run attach refusals
resolve some other way, and today nothing counts *which* way.

This task is measurement only: attribute every attach refusal to a
concrete reason, joined per-pin with the `drt::probe` root-cause
classification, and report whether attach-side headroom remains.

## What is already known (do not re-measure)

- `AttachStats` (`maze.rs`) counts per-call *events*:
  `foreign_pooled / prov_painted / prov_rejected / prov_committed`,
  printed as `drt: attach iter=N ...` under `GRUS_DRT_TIMING`.
  Aggregates only — no per-pin attribution, no refusal reasons.
- `drt::probe` (`probe.rs`) classifies each unrouted pin post-hoc:
  `NegAttachStub` = real `Unattachable` + probe `Connected` +
  `pin ∈ stub_outside_cover` (extraction-stage refusal).
- `try_pin_paint` terminal failure modes (return `None`):
  - `cands` empty — every candidate skipped: non-adjacent node,
    `tried_proj`/`tried_arc` consume, `attach_verdict::Immovable`
    (consumes), `Foreign` under `!prov_enabled` (hard iter /
    `OccMode::Disabled`), `mask.seg_allowed` fail, missing
    `pair.default`.
  - every pooled candidate `Reject`ed by `close_self_spacing`
    (tried-set consumes until exhaustion).
- A pin may be retried across soft iters and the serial hard iter;
  the outcome that matters is the LAST call's (the state the probe
  sees).

## Scope

1. **Per-pin refusal census.** Record, for every pin `try_pin_paint`
   is invoked on, the terminal outcome of its LAST call: attached
   (elem kind), or refused with a reason. Reasons must distinguish
   at minimum: `empty` with a skip-reason breakdown
   (`immovable`, `foreign_gate_off`, `mask_skip`, `tried`,
   `nonadjacent`, `no_arc`/`no_proj_window` as applicable), and
   `reject_exhausted` (close_self_spacing Reject on all candidates).
   A pinned last-call-wins map is fine (pin count is ~13k — trivial
   memory); define "last" precisely (final soft iter vs hard iter —
   the hard iter runs `prov_enabled=false`, so gate-off skips there
   are a different population than soft-iter ones; record iter kind
   or keep separate counters).
2. **Join with probe classes.** Emit the cross-tab: probe
   `RootCause` × attach refusal reason, for pins of nets unrouted at
   route end. The join key is (net, pin) — the probe already iterates
   exactly this set. Prefer integrating into the probe/census output
   path over a side file; whatever shape, the printed table must be
   reproducible from committed scripts/commands.
3. **Measure on gcd + picorv32** with the same legs as the
   provisional-attach entry (`GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1`,
   release binaries where the prior entry used them; picorv32 route
   is ~46 min — budget accordingly, one leg each is enough unless
   the design needs A/B).
4. **Verdict.** `docs/results.md` dated entry must answer: of the
   `neg_attach_stub` pins, what fraction refuse for each reason;
   does any reason correspond to a mechanism that could still be
   built (e.g., immovable-obs escape, Reject-exhaustion retry
   policy), or is the residue geometric/access-side? Name the
   follow-up ticket(s) the data supports, or state plainly that
   attach-side negotiation is exhausted.

## Hard constraints

- **Observational only.** Census data must never be read by a routing
  decision, never change occupancy/cost/sort order, and never be
  serialized into `RouteDb` output. `AttachStats` is the precedent.
- **Byte-identical routed output.** digests, `iter_prov`,
  `iter_progress`, goldens unchanged; `GCD_OCC_OFF_DIGEST` holds.
- Determinism preserved (fixed thread count ⇒ identical census).
- If per-pin storage threatens the parallel search structure, a
  per-iter aggregate with pin-class granularity is an acceptable
  fallback ONLY if the spec's cross-tab is still answerable — say so
  explicitly in results.md if you take it.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (census instrumentation)
- `crates/grus-eda-core/src/drt/probe.rs` (join/output, if needed)
- `crates/grus-eda-core/src/drt/` census print site(s)
- `crates/grus-eda-core/tests/drt.rs` (pins for the census logic)
- `docs/results.md` dated entry (cross-tab + verdict)
