# drt-attach-blocker-scope: narrow the attach-extension re-queue set

`drt-neg-attach-stub` (v0.18.8, card #135) shipped the
attach-blocker rip-up extension: when a hard iteration still
refuses attachable pins whose `AttachCensus.blockers` name
committed `Net` routes, the loop re-queues those blocker nets for
3 soft iterations plus one new hard one. Post-merge review flagged
that the blocker collection is **over-inclusive**:
`collect_foreign_owners` (`maze.rs` ~5367, called from
`attach_offer` ~5461/~5536) records `Net`/`Pin` owners on *every*
`Foreign` verdict during the offer-table build — including
candidates on nodes that classify `OFFER_CLEAN` (a clean sibling
exists, so the foreign mark walls nothing) and on out-of-tree
nodes whose marks never produce a `foreign_gate_off` skip. The
extension therefore rips up nets that do not wall any refused
in-tree attach candidate, enlarging the rip-up beyond the measured
wall and raising the unrouted-increase risk on **unmeasured**
displacer postures (`ResHistOnly` step>0, displacer step-0, other
designs).

This is a **quality ticket — output is expected to change** (the
re-queue set shrinks, so routes may move): same determinism, no
unrouted increase on measured postures, no new DRC findings.

## Scope

1. **Scope the blocker set to the measured wall.** A foreign
   owner belongs in `AttachBlockers` only if it walls a candidate
   that a refused pin would actually have used: the candidate's
   node must be in-tree at extraction (or the criterion the
   design phase justifies — e.g. the node set `try_pin_paint`
   admits at attach time) and the node must not classify
   `OFFER_CLEAN`. Owners seen only on clean-classified or
   out-of-tree offer nodes must not enter the re-queue set.
   Document the chosen criterion and its equivalence argument.
2. **Re-measure.** picorv32 s4 + gcd s4 (the postures the
   extension fired on) plus picorv32 steered-default and gcd
   default as non-regression controls. Record unrouted nets/pins,
   `neg_attach_stub` class recount via the probe legs, route
   digests and DEF xxh3 before/after — they *will* differ from
   the v0.18.8 pins; that is expected and must be stated.
3. **Bounded.** No new iteration classes; the extension stays
   one-shot, `BTreeSet`-ordered, displacer-gated.

## Hard constraints

- **Not output-invariant** — routing decisions may change;
  what must hold: determinism (double-run byte-identical DEF on
  at least one posture), unrouted total must not increase on any
  measured posture, and no new DRC/antenna findings vs the
  same-posture pre-change DEF.
- The probe decomposition legs (`test_unrouted_probe_*`) must
  keep passing — class recounts after the fix are the evidence.
- Long legs in the **main checkout** `runs/` dirs — never
  `.kurena/wt/` for detached legs (kurena#39).
- `cargo test --workspace --profile verify` + clippy `-D warnings`.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (`collect_foreign_owners`,
  `attach_offer` call sites ~5461/~5536, `AttachBlockers`,
  the extension's blocker-union site)
- `crates/grus-eda-core/src/drt/probe.rs` / `tests/drt.rs` (only
  if attribution needs new observational counters)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `tests/designs/*/runs/` outputs gitignored — commit extracts
  per the `.log` convention
