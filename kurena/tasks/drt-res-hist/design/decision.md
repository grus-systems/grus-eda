# decision — card outcomes and integration decisions

The card answered all three questions. This file records the outcomes
and the two decisions this revision adds (dev-merge, quantum
disposition). Nothing here is an open question — the re-card presents
verify results and the implemented posture, not options.

## 1. Ship posture — option B, disabled-by-default (DECIDED)

Evidence of record (`docs/results.md` 2026-11-30 entry,
`measurement.md`): gcd K2 sweep chose step 4 (unrouted 80 → 57,
bad-set still descending) but `route_ms` roughly doubled and the
`iter_prov` tail rose above the pre-change plateau; picorv32 step-4
was infeasible at iteration 2 (`commit=` 7.7× base, search >55 min
vs base 255 s). A default-on step regresses picorv32 routing from
feasible to infeasible — unacceptable as a default.

Implementation contract:

- `res_hist_step` defaults to `0` at **both** default sites —
  `MazeConfig::default()` and `--res-hist-step` — via a shared
  `RES_HIST_STEP_DEFAULT` const so they cannot drift.
- `RES_HIST_STEP = 4` remains the K2 sweep pick, discoverable: pub
  const doc, CLI help text, `docs/e6-drt.md`, `docs/results.md`.
- `test_res_hist_step_divergence` compares the explicit enabled step
  (`RES_HIST_STEP`) vs explicit `0` — it already does; the docstring
  is updated because "the production step" stops being true.
- The step-0 Enabled route must reproduce the pre-res-hist baseline
  **by run**: on the merged tree the baseline is dev@`013c6cd`'s
  pinned values (`tests.md` §5), since attach-probes moved the
  pre-res-hist pins after this branch was cut.

## 2. `e6-negotiation.md` §2.4 escalation — accepted, follow-up (DECIDED)

The recorded gcd after-tail rising above the before-plateau is the
herd-oscillation signal §2.4 names as the displacer-rip-up trigger.
Accepted as recorded. The displacer rip-up (~50-line `bad`-construction
change plus tests, per §2.4) is **named as follow-up scope in
`docs/results.md`** — not implemented in this ticket. The picorv32
after-tail stays unknown (legs infeasible); if a future feasible leg
shows a rising tail the same trigger applies.

## 3. Residuals — accepted (DECIDED)

- `picorv32.drt.ours.reference.json` and the `#[ignore]`d
  `test_unrouted_probe_picorv32` literals: deferred class (same as
  the v0.16.1 golden staleness). Post-merge the reference.json takes
  dev's attach-probes version (records unrouted 2137); the literals
  stay the v0.16.1 measurement on both branches — stale-but-labeled,
  since neither side re-ran the ~57 min probe leg. The picorv32
  route leg itself is not re-run this ticket.
- picorv32 K2 sweep legs {4, 8, 16, 32}: recorded infeasible —
  carried as a named residual, not silently dropped.
- Review mediums: picorv32-infeasible is resolved by posture B;
  split-pitch quantum → §5 below.

## 4. Dev-merge integration (new decision)

`dev` gained `drt-attach-probes` (v0.16.2) after this branch was cut.
`goal.md`'s "lands after `drt-attach-probes`" is now a merge step:
merge `dev` into the branch **before** the posture flip so the
step-0 re-capture measures the shipping tree, and so
`EdgeProbe::Rect` (attach/closure fills) feeds `demand(h)` per
spec §2.2's every-foreign-Hit rule. `merge.md` is the resolution
contract; `kurena approve` then merges cleanly.

## 5. Quantum disposition (new decision)

The review medium: `ResHist::new` takes the min positive diff over
the **merged** `tracks_x ++ tracks_y` lists; on split-pitch layers
interleaved grids quantize far below either axis pitch (~60 DBU vs
340 on li1-scale pitches), multiplying cells — a plausible
contributor to the picorv32 `commit=` 7.7×.

**Fix it here**: per-axis quantum (`model.md` §2) is contained —
`ResHist::new`, the `q` selection in `cells`, doc text, and at most
one small unit pin. It changes only opt-in (step > 0) cell geometry;
the shipped step-0 route cannot move. **Escape**: if the change grows
beyond `ResHist::new`/`cells`/docs/pins, do not force it — name it
as follow-up scope in `docs/results.md` with the medium's evidence.
Either way the disposition is recorded; it is never silently left.

## Card checklist (for the re-card)

- [ ] Posture B implemented: default `0` at both sites, `4` discoverable.
- [ ] Step-0 re-capture proven by run against dev's baseline values.
- [ ] gcd routed DEF byte-identical to dev's committed golden.
- [ ] `EdgeProbe::Rect` demand coverage present post-merge.
- [ ] §2.4 displacer + residuals named in `docs/results.md`.
- [ ] Quantum disposition recorded (fixed or follow-up).
- [ ] Verify trio results attached (`test-workspace`, `clippy`,
      `sta-regression`).
