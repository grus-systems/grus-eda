# drt-neg-attach-stub — Steps

Two phases. Phase A is observational and must be output-invariant;
Phase B ships the bounded fix the attribution names. Long legs run
in the **main checkout** `runs/` dirs / test invocations — never
`.kurena/wt/` for detached legs (kurena#39).

## Phase A — attribution (output-invariant)

### A1. Offer-class table

- `attach_offer` returns `AttachOffer { price, cls }` — `cls` is
  the per-node verdict bitflags (`HAS_CLEAN | HAS_FOREIGN |
  HAS_IMMOVABLE | HAS_NONE`) aggregated over the node's candidates
  under the attempt's gate; `price` keeps today's admissibility
  semantics exactly.
- `attach_offers` becomes `Option<Vec<Vec<AttachOffer>>>`;
  `attach_surcharge_table`/`extend_once`/`attach_offers_bytes`
  read `.price`/account the `u8` column. Wave behavior bit-identical.
- Maze unit tests calling `attach_offer`/`attach_surcharge_table`
  (~11850–12050) updated to the new shapes.

### A2. Census fields + fold merge

- `AttachPinTally` += `offer_clean`, `offer_clean_tree`,
  `offer_clean_miss`, `offer_foreign`, `offer_immovable`,
  `offer_none`, `blk_net`, `blk_pin` (all `u32`, `Copy` kept).
- Offer counts computed post-wave for every pin when
  `attach_offers.is_some()`; blocker owner sets collected in
  `try_pin_paint`'s `Foreign` arms via per-pin `BTreeSet`s
  alongside `tried_proj`/`tried_arc`.
- `AttachPinRecord` += the same offer/blocker fields (last-wins)
  + `n_clean`, `n_prov`, `n_refused`, `n_notatt` (sum-merged).
- `fold_attach_census` → `entry()` merge: outcome fields
  last-wins, counters accumulate.

### A3. Attribution readout

- Extend `attach_crosstab_lines` (tests/drt.rs ~2809) or add a
  sibling printer emitting, per leg: the
  `neg_attach_stub` offer-class split (clean_unreached vs
  foreign-only vs immovable-only vs none, in-tree vs not),
  `blk_net`/`blk_pin` distributions, and the outcome-trajectory
  histogram. Joined through the probe report's `u.failed` pins —
  same join `attach_crosstab` already does.

### A4. Prove output-invariance

- `cargo test --release -p grus-eda-core --test drt` on gcd legs
  first: every existing digest/xxh3/class pin must hold
  **unchanged** — that is the Phase-A prove-it (the census is
  observational by construction).
- Then picorv32 legs (detached, ~20–35 min each): s4 +
  steered-default probe legs, output teed to scratch; green run
  tee'd to new committed extracts
  `tests/designs/{gcd,picorv32}/*.drt.neg-attach-stub.attribution.log`
  (name per `.log` convention — confirm against existing names at
  implementation).

### A5. Name the mechanism

- From the attribution table, classify the 941 pins:
  `clean_unreached`-dominant → Fix B; otherwise → Fix A.
  Record the per-pin/per-iteration numbers in `docs/results.md`
  (attribution subsection) — this is the acceptance's "design doc
  names the mechanism with numbers" evidence, landed as data.

## Phase B — the fix

### B1. Implement §6.1 (attach-collision blocker rip-up)

- `route_one_net`: return `CommitProbes { all, attach_from }` in
  `NetOutcome::Routed` (boundary = `probes.len()` before
  `attach_probes`). Update `Routed` patterns in `route_prepared`
  (both arms), `probe.rs`, maze unit tests.
- `probe_collisions`/`record_hits`: `blockers: &mut
  BTreeSet<NetId>` param collecting `Occupant::Net(m)` owners.
- Soft commit arm: two `probe_collisions` calls (edge slice,
  attach slice) into shared `prov`/`prov_pins`/`res_demand`;
  `attach_blockers` collects from the attach call only.
- Bad-set: `next ∪= net_idx[attach_blockers]` after the
  displacer/bothparties merge.

### B2. Implement §6.2 only if A5 demands it

- Bounded post-wave extension to clean-unreached attach nodes,
  deterministic order + fixed budget, same `edge_cost` gate.

### B3. Re-measure all four postures

- `test_unrouted_probe_{gcd,picorv32}{,_s4}` — new class/crosstab
  literals transcribed from measure runs, green-proof re-runs
  tee'd to committed `.log` extracts.
- Expected: s4 digests/xxh3/class counts change (re-pin);
  steered-default + gcd default must stay **byte-identical**
  (Fix A is a provable BothParties no-op — existing pins are the
  guard; if they move, that is a bug to fix, not re-baseline).
- Determinism: repeated s4 leg → identical DEF sha256/route_digest
  (two processes or `route_fresh` + DEF byte-compare — spec a leg
  if none covers s4).
- DRC/antenna: `emit_gate` self-DRC (`firing.is_empty()`) on the
  changed postures + antenna join vs the pre-change DEF counts.
- Unrouted-total guard: none of the four postures may increase;
  `neg_attach_stub` must decrease on picorv32 s4 (state before/
  after: 941 pins / 836 nets → measured).

### B4. Prove-red

- Break the mechanism on purpose, confirm red, restore:
  e.g. `attach_blockers` insert removed → s4 route reverts to the
  baseline digest (proves the fix moved the route); or offer-class
  computation zeroed → attribution lines wrong. AGENTS §7.7.

### B5. Docs + version

- `docs/results.md`: before/after class tables (pins + nets per
  class, all four postures), attribution numbers, output-invariant
  record (default postures byte-identical; s4 digests before/after),
  "What was run".
- `docs/e6-drt.md` §7: mechanism paragraph (attach-collision
  blocker rip-up; census fields if Phase A landed them).
- `docs/status.md` E6 row: residual numbers updated.
- `[workspace.package]` patch bump in the functional commit
  (repo rule).
- `cargo test --workspace --profile verify` +
  `cargo clippy --workspace --all-targets -- -D warnings`.

## Ordering rationale

Phase A must land (or at least measure) before B1 is trusted: the
fix choice is evidence-driven, and Phase A's output-invariance
proof isolates census changes from routing changes — a single
mixed diff could not distinguish "census broke determinism" from
"fix changed the route".
