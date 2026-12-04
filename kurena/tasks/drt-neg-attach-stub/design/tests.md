# drt-neg-attach-stub — Tests

## Phase A — attribution legs (output-invariant)

The four existing probe legs are the measurement surface; Phase A
adds print/assert coverage for the new census fields without
changing any route.

- `test_unrouted_probe_gcd_s4` / `test_unrouted_probe_picorv32_s4`
  (`#[ignore]`d release legs, `tests/drt.rs` ~3265/~3394): after
  `attach_crosstab_lines`, print the offer-class split +
  blocker-kind + trajectory lines for `neg_attach_stub` pins.
  Assertions to add (values pinned after the measure run):
  - every `neg_attach_stub` record carries nonzero offer/blocker
    fields where the table existed (sanity: `offer_clean +
    offer_foreign + offer_immovable + offer_none > 0` on hard
    records with a nonempty attach set);
  - `clean_in_tree == 0` on every `Refused` pin (consistency —
    a clean in-tree candidate would have pooled);
  - outcome-trajectory counters sum to the pin's attempt count.
- `test_unrouted_probe_gcd` / `test_unrouted_probe_picorv32`
  (steered-default, `BothParties`): same lines — the attribution
  must reproduce on the default posture too (941→1,077 pins there).
- **Invariance proof**: all existing pins hold —
  `GCD_S4_ROUTE_DIGEST`, `PICORV32_S4_ROUTE_DIGEST`,
  `GCD_ROUTE_DIGEST`, picorv32 default digest, DEF xxh3 pins,
  unrouted/class literals. Any movement is a Phase-A bug.
- Maze unit tests (~11850–12050) updated for `AttachOffer` /
  `attach_surcharge_table` shapes; add a case asserting `cls`
  flags track verdicts (clean/foreign/immovable mix on a fixture).

## Phase B — fix legs

- **Re-pin s4 literals**: `test_unrouted_probe_{gcd,picorv32}_s4`
  class counts, crosstab cells/skips, `unrouted` totals,
  bridged-union census, `GCD_S4_ROUTE_DIGEST`,
  `PICORV32_S4_ROUTE_DIGEST`, `*_S4_DEF_XXH3` — transcribed from
  measure runs, green-proof re-run.
- **Default-posture identity guard**: `GCD_ROUTE_DIGEST`,
  picorv32 steered-default digest/xxh3 and the non-s4 probe
  literals must NOT move — Fix A is a provable `BothParties`
  no-op; movement means the probe split or bad-set union leaked.
- **Determinism**: repeated run of ≥1 changed posture → identical
  DEF. Concrete: a new `#[ignore]`d leg (or extension of the s4
  probe leg) emitting DEF from `leg.route` and from
  `route_fresh(leg)`'s `RouteDb`, asserting byte equality +
  `route_digest` equality — covers the spec's "identical DEF on a
  repeated run" without a second 30-min process. gcd s4 double-run
  is cheap enough to also do as two process invocations.
- **DRC/antenna**: `emit_gate`-style self-DRC on changed postures
  (`firing.is_empty()` must hold — zero findings before and
  after); antenna counts vs the pre-change DEF on the same
  posture (the `drc::antenna` join used by prior DRT tickets —
  reuse whatever command/test the last routed-DEF ticket used,
  recorded in `docs/results.md`).
- **Unrouted-total guard**: assert `unrouted` does not increase
  per posture vs baseline (1,452 picorv32 s4 / 1,814 picorv32
  default / 53 gcd s4 / 70 gcd default) and `neg_attach_stub`
  pins decrease on picorv32 s4 (941 baseline).
- **Prove-red** (AGENTS §7.7): disable the `attach_blockers`
  bad-set insert → s4 `route_digest` reverts to baseline →
  proves the mechanism; restore. For Phase A: zero the
  offer-class computation → attribution asserts go red → restore.

## Suite gates

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --release -p grus-eda-core --test drt --no-run`
  before any detached leg (the `drt-unrouted-analysis-s4` pattern).
