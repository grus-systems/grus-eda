# drt-s4-drc-regression: attribute why s4+displacer regresses DRC/antenna on aes+jpeg

`drt-s4-posture-eval` (v0.18.13/14) measured the opt-in posture
`--res-hist-step 4 --ripup-mode displacer` on all five routed
designs and returned per-design verdicts: picorv32/ibex improve
DRC, gcd is neutral, but **aes and jpeg regress on every
axis** — aes findings 3→9, antenna 205/214→235/266; jpeg
29→39 findings, antenna 377/550→417/618. That regression is
the stated reason both designs are `keep opt-in`, which caps
the shipped `--preset quality`'s applicability. Nobody has
attributed *why* the negotiation mechanisms (res-hist churn,
displacer rip-up, extension windows, clean-miss tree
extension) produce more violations on the two largest
designs.

This ticket runs Phase-A attribution on **aes first** (legs are
~30 min vs jpeg's hours) and only touches jpeg if aes yields a
mechanism that clearly transfers. Output: a named cause plus
either a bounded fix or a documented reason the posture stays
opt-in there.

## Phase A — attribution (required first)

1. Reuse the committed posture-pair DEFs from the eval
   (`tests/designs/aes/runs/drt-s4-posture-eval/` and the
   committed `.drc.*.log` extracts) — do **not** re-route
   unless the artifacts are gone. Run `grus-eda drc` on both
   DEFs if needed and diff findings **per rule, per net,
   per bbox**: which rules grew, whether new findings
   concentrate on nets that (a) routed only under s4,
   (b) were rip-up/re-queued during extension windows,
   (c) sit in specific regions/layers, or (d) are
   same-net intra-net artifacts vs true foreign spacing.
2. Antenna: same diff on antenna violating nets — do the
   new violations correlate with longer detours, more vias,
   or specific pin types introduced by the s4 trajectory?
3. Hypothesis list to test (pick what the data supports):
   - extension-window churn leaves partially-ripped routes
     that re-commit with worse local geometry;
   - displacer rip-up lets soft nets displace committed
     routes into tighter channels (spacing paid, antenna
     lengthened);
   - res-hist step-4 alters congestion memory enough to
     change layer/via choices on big designs;
   - the regression is diffuse route-quality drift, not a
     fixable mechanism → named residual.
4. Classify: **mechanism-attributable** (a specific
   mechanism's footprint is measurable in the diff) vs
   **diffuse** (violations spread with no signature).

## Phase B — bounded fix (conditional)

Only if Phase A names a mechanism: one bounded change
(e.g. antenna/spacing-aware cost term on extension-window
re-queues, window-scoped DRC guard, posture knob) with the
same measurement discipline. Otherwise record the named
residual and land measurement-only.

## Measurement

- aes s4+displacer vs default (primary); jpeg capped@2 pair
  only if Phase A motivates it (state the cost).
- picorv32 s4 non-regression (the posture's showcase must
  not lose its DRC gain).
- Report findings/antenna per rule+net diffs, unrouted
  nets/pins, `route_ms`, determinism.
- Long legs in main checkout `tests/designs/*/runs/` only.

## Hard constraints

- No change may regress picorv32/gcd posture numbers.
- If a fix ships: BothParties byte-identical unless Phase A
  proves the mechanism is posture-independent (justify).
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green.

## Files

- `crates/grus-eda-core/src/drt/*`, `crates/grus-eda/src/*`
  (only if Phase B ships)
- `crates/grus-eda-core/tests/drt.rs`
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`,
  `docs/e6-negotiation.md`
- `tests/designs/*/runs/` gitignored; commit `.log` extracts
- `Cargo.toml` only if version bump applies
