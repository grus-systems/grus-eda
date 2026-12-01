# decision — posture criteria and open questions

This is the **pre-implementation** decision file: it fixes the
criteria the measurement card will apply and names the open
questions the design card should answer now. Unlike
`drt-res-hist`/`drt-provisional-attach` (post-hoc records), nothing
here is decided-by-outcome yet — the numbers don't exist.

## 1. Ship posture — criteria, not a choice (for the measurement card)

`wave_steer` ships `false` (opt-in) at implementation time —
`--wave-steer` is the discoverable knob, mirroring the
`RES_HIST_STEP` precedent. After the Step-4 legs, the card picks:

**Default-on** iff ALL hold (`measurement.md` §4 has the numbers
table to fill):

- picorv32 neg-class pins (`neg_attach_stub` + `neg_wave` +
  `neg_wave_obs_frontier` + `neg_wave_unattributed`) strictly fewer
  than 3,450, **or** unrouted nets < 2,137 with neg pins ≤ baseline;
- gcd unrouted not worse than 80 nets / 93 pins;
- picorv32 `route_ms` ≤ ~1.5× the unsteered baseline;
- `iter_prov` tail-3 not above the unsteered tail (the §2.4
  herd-oscillation trigger stays absent);
- `test_wave_steer_determinism` + `test_wave_steer_disabled_inert`
  green.

**Opt-in** (default stays `false`, flag + docs ship): any census
benefit that fails a cost bound, or benefit too small to justify a
default change — numbers recorded either way.

**Unmerged / negative result**: `route_ms` blowup (the res-hist
step-4 precedent — search-time regression, not per-call cost) with
no census benefit, or zero steer engagement (`steer_paid == 0`
everywhere ⇒ offers uniform ⇒ mechanism inert on real designs).
Report numbers; do not ship a default regression — spec goal §4.

If default-on lands, goldens regenerate via committed scripts and
probe literals re-pin from live runs (precedent:
`drt-provisional-attach`).

## 2. Open questions for the design card

1. **`ATTACH_BLOCK_PRICE = 1 << 16`** — first guess, bounded by
   "≫ any admissible attach score, ≪ saturating-dist overflow".
   Accept as-is, or ask for a sweep leg ({2^12, 2^16, 2^20}) on
   gcd before picorv32? Recommendation: ship 2^16, sweep only if
   gcd shows mis-ordering (steered wave consistently choosing
   blocked attach over feasible detours).
2. **`min` aggregate over member pins** (`model.md` §3) — vs `max`
   or per-pin targeting. `min` is the optimistic "cheapest pin this
   node can serve"; shared attach nodes are rare enough that the
   approximation is unlikely to bind. Accept, or require a
   `max`-variant A/B on gcd?
3. **Steering on the hard iteration** — the design steers all
   `Enabled` iterations including hard (offers go clean-only →
   `BLOCK` for foreign-contaminated attach — the direct
   `neg_attach_stub` attack). Alternative: soft-only steering,
   hard iteration unsteered (preserves today's hard-mode attach
   reachability exactly). Recommendation: steer hard too — the
   hard pass is where `neg_attach_stub` is decided; soft-only
   would leave the decisive pass blind. Flag if the card disagrees.
4. **Probe mirrors `wave_steer`** (`api.md` §6) — vs probe always
   unsteered (historical-literal comparability). Recommendation:
   mirror — honest isolation of the foreign-marks variable; literals
   re-pin anyway when the route moves.
5. **Scope of `attach_offer` reuse** — the function duplicates
   ~80 lines of `try_pin_paint` candidate evaluation (scan →
   verdict → mask → res_term → score). Alternative: extract a
   shared per-candidate scorer both call. Recommendation: duplicate
   first (the paint path has side effects — paint maps, tried-set
   inserts, stats — that make a shared abstraction awkward); if
   review flags the duplication, extract `score_attach_candidate`
   as a follow-up, not in this ticket.

## Card checklist (for the design card)

- [ ] Mechanism choice accepted: per-attach-node entrance price in
      `extend_once` (vs deferred best-target / NetAdj / NetTopo —
      rejections argued in `overview.md`).
- [ ] Cost model accepted: `attach_offer` = §3.2 formula mirror,
      `ATTACH_BLOCK_PRICE` last-resort, `min` member aggregate.
- [ ] Determinism argument accepted: per-attempt table, `u32`
      saturating arithmetic, no new tie-breaks.
- [ ] Disabled/step-0 inertness accepted: single `mode == Enabled`
      gate + `None`-offers path.
- [ ] Open questions §2 answered (or deferred with named owner).
- [ ] Measurement plan accepted: gcd foreground + picorv32
      detached, probe mirrored, thresholds pre-registered.
