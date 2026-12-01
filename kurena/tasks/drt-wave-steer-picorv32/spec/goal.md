# drt-wave-steer-picorv32: picorv32 legs + tuning sweep

`drt-wave-steer` (§3.4 attach-cost-aware wave steering) merged
**opt-in** (`--wave-steer`, default off) on gcd-only evidence —
the picorv32 measurement leg was honestly disclosed as not run
(route_ms extrapolation ⇒ hours). `drt-attach-refusal-census`
then showed every `neg_attach_stub` pin (picorv32 1,539) refuses
with an *empty* candidate list — attach-side is exhausted; the
residue is tree/wave reach (`neg_wave` 1,312) plus hard-iter
foreign gating. Wave steering is therefore the highest-value
remaining DRT mechanism, and its picorv32 evidence is the
gating unknown.

## Scope

1. **Measure the missing leg.** Run picorv32 DRT with
   `--wave-steer` on vs off (A/B, same base): unrouted census,
   `route_ms`, `iter_prov`/`iter_progress` tails, peak RSS,
   `drt::probe` re-run for negotiation-share delta. picorv32
   legs take hours — **run them detached/backgrounded and
   commit each completed leg's artifacts (census JSON, probe
   output, results.md entries) incrementally** so a driver
   timeout never loses finished work.
2. **Tune within the existing mechanism.** If the A/B shows
   signal, sweep the exposed knobs (`ATTACH_BLOCK_PRICE` /
   offer prices per `docs/e6-negotiation.md` §3.4 and the
   design docs) on gcd first, then confirm the pick on
   picorv32. Do not implement new mechanism variants in this
   ticket — bounded/capped surcharge and windowed steering are
   named follow-ups, not this scope.
3. **Posture decision.** Record in the task decision doc
   whether evidence supports default-on, stays opt-in, or is a
   negative result. Default stays off unless the picorv32
   numbers clearly justify flipping it.

## Files

- `crates/grus-eda-core/src/drt/` (knob plumbing only if the
  sweep needs it — prefer config/CLI surface)
- `tests/designs/picorv32/` artifacts via committed scripts
  (goldens regenerated only if output legitimately moves)
- `docs/e6-negotiation.md`, `docs/results.md`
