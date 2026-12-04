# drt-neg-attach-stub: reduce the dominant negotiation residual class

`drt-unrouted-analysis-s4` (v0.18.7) decomposed the s4+displacer
residual: on picorv32 the **941 `neg_attach_stub` pins / 836 nets**
are the largest remaining negotiation class (geometric floor —
539 pins — is posture-invariant and out of scope here). The
attach crosstab (`picorv32.drt.unrouted-analysis.s4.log`) names the
refusal split:

- `not_in_tree` **5,707** candidate skips / 940 pin-skips —
  `try_pin_paint` (`maze.rs` ~5431/~5518) skips every candidate
  whose node is not in `run.in_tree` at attach time: the wave
  never grew the tree into the pin attach region because
  foreign `Net`/`Pin` marks blocked it. A reach failure that
  surfaces at the attach stage, not a stub-geometry failure.
- `foreign_gate_off` 1,821 / 941 pin-skips — candidates refused
  by foreign marks while `prov_enabled` was off (hard
  iterations).
- every other skip reason: **0**.

The probe proves these pins route once foreign marks are absent
(`neg_attach_stub` = probe-rescued), so the residual is
negotiation headroom, not geometry. This is a **quality ticket —
output is expected to change** (that is the point): fewer
unrouted, same determinism, no new DRC findings.

## Scope

1. **Attribute first**: for the 941 pins, establish per-pin
   which refusal dominates *in the real run* — does the tree
   reach the attach region later in the same attempt (retryable
   ordering) or never (the blockers must move first)? Does the
   provisional-attach machinery (`prov_enabled`, `AttachCand`
   pooling, `foreign` score) generate candidates for these pins
   that lose the sort, or generate none? Soft vs hard iteration
   split.
2. **Bounded fix** — candidates the design phase weighs:
   deferred/retry attach for `not_in_tree` refusals after tree
   completion; extending provisional attach coverage; rip-up
   prioritization of the nets owning the blocking marks;
   attach ordering. Whatever ships must be deterministic and
   bounded — no unbounded fixpoint.
3. **Measure**: picorv32 s4 (primary), picorv32 steered-default,
   gcd s4 + default — unrouted census, `neg_attach_stub` class
   recount via the existing probe legs, DEF digests recorded
   before/after (they *will* differ; that is expected and must be
   stated).

## Hard constraints

- **Not output-invariant** — routing decisions may change; what
  must hold: determinism (double-run byte-identical DEF),
  unrouted total must not increase on any measured posture, and
  no new DRC/antenna findings vs the pre-change DEF on the same
  posture.
- The probe decomposition legs (`test_unrouted_probe_*`) must
  keep passing — class recounts after the fix are the evidence.
- Long legs in the **main checkout** `runs/` dirs — never
  `.kurena/wt/` for detached legs (kurena#39).
- `cargo test --workspace --profile verify` + clippy `-D warnings`.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (attach/extract path —
  `try_pin_paint`, `in_tree` gating, prov pooling)
- `crates/grus-eda-core/src/drt/probe.rs` / `tests/drt.rs` (only
  if attribution needs new observational counters)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `tests/designs/*/runs/` outputs gitignored — commit extracts
  per the `.log` convention
