# docs — what lands where

Doc updates are part of the ticket (`goal.md` §4), not a follow-up.
Order: mechanism docs describe what *can* land (all three modes);
the results entry records what *did* measure; §2.4 records the
posture the card picks.

**Resume state:** §1–§4 below already landed in checkpoint
`5c65084` (`e6-negotiation.md` §2.4/§3.3 and `e6-drt.md` §7/§8 are
updated; the `docs/results.md` dated entry exists as a draft with
gcd complete and picorv32 cells IN FLIGHT). Remaining doc work is
§5 completion only; §6 stays conditional on a posture flip.

## 1. `docs/e6-negotiation.md` §2.4 (~L270–310)

Today §2.4 names displacer rip-up as the designed fallback and
describes both-parties `bad` construction as current. Update to:

- State the **landed semantics unambiguously** (the
  `model.md` §1 resolution): the *later* committer in `bad` order —
  the net whose `probe_collisions` recorded ≥1 foreign hit — is the
  displacer and re-queues; the already-committed foreign party
  keeps its route. Every contested resource retains ≥1 claimant.
- Name the mechanism: `RipupMode` on `MazeConfig`,
  `probe_collisions`/`record_hits` return `bool`, `bad = failed ∪
  displacers` under `Displacer`/`ResHistOnly`-resolved.
- Record the ship posture the card picked (from `decision.md`) —
  "implemented as opt-in `RipupMode`, default `BothParties`" if flag;
  "default `ResHistOnly`" if res-hist-only; etc. Do not leave §2.4
  saying "fallback, not implemented" once it is.
- Keep the predicted costs (commit-order bias, stranded victims)
  and point to `docs/results.md` <date> for the measured verdict.

## 2. `docs/e6-negotiation.md` §3.3 (~L435–453)

The attach-probe section says foreign `Net` hits re-queue both
parties "under §2.4-fallback displacer rip-up, the displacer rule
applies instead." Once §2.4 lands, update the tense: the displacer
rule is *implemented* and applies when `RipupMode` resolves to it —
the conditional wording ("under §2.4-fallback") becomes "when the
displacer rule is active (`RipupMode::Displacer`, or
`ResHistOnly` with `res_hist_step > 0`)." The `prov_pins` directed
re-queue is unchanged (wire side only) under both modes — say so.

## 3. `docs/e6-drt.md` §7 (~L684–718)

The rip-up/`bad`-construction section currently documents
both-parties. Update:

- Describe `RipupMode` and the three `bad` constructions (both-
  parties default, displacer, res-hist-coupled).
- The `iter_stats`/`prov_collisions` description stays (collision
  *record* unchanged); add that `bad` *consumption* is mode-gated.
- Note `probe_collisions`/`record_hits` now return whether the
  committer recorded ≥1 hit (the displacer signal).

## 4. `docs/e6-drt.md` §8 CLI/census (~L1032–1067)

- Add `--ripup-mode {both-parties,displacer,res-hist}` to the `drt`
  flag list with the same one-line semantics as `--occ`/`--res-hist-step`.
- `MazeConfig` field list gains `ripup`.
- Census/`iter_prov` description unchanged (no new serialized
  field).

## 5. `docs/results.md`

Append a dated entry at end of file (match existing format — date,
task slug, designs, tables, verdict, exact argv, what ran vs
untested). Content per `measurement.md` §5:

- Before/after tables: `{gcd, picorv32} × {step0, step4} ×
  {both-parties, displacer}` — unrouted, `iter_prov` vector,
  `route_ms`, peak RSS.
- Commit-order-bias verdict (net names that differ, `attempted`
  monotonicity).
- Stranded-victim verdict (unrouted deltas, whether kept nets
  strand).
- Ship-posture recommendation feeding the card.
- If picorv32 step-4 infeasible under both modes: record
  "infeasible" honestly for both, do not fabricate.

## 6. `docs/status.md`

Only if the posture is release-worthy (always-on or res-hist-only
flipped as default). A flag-posture ticket that leaves default
routing unchanged does **not** warrant a status.md release-notes
edit — the mechanism is opt-in. If the card flips to
`ResHistOnly`/`Displacer`, add the version + posture line per the
existing format.

## 7. `Cargo.toml` / `Cargo.lock`

Functional change → `[workspace.package] version` bump **patch**
(0.x rule: features/fixes bump patch) in the same commit as the
mechanism (`steps.md` Step 2). `Cargo.lock` regenerates via
`cargo check`/`cargo build` — never hand-edit.

## 8. Design docs themselves

`kurena/tasks/drt-displacer-ripup/design/*.md` are pipeline
artifacts — committed, not shipped. They stay as the record of the
decision; no further edits after merge unless a card `edit` asks.

## Files

- `docs/e6-negotiation.md`
- `docs/e6-drt.md`
- `docs/results.md`
- `docs/status.md` (conditional — only on a default-flipping posture)
- `Cargo.toml`, `Cargo.lock` (version bump — `steps.md`)
- `kurena/tasks/drt-displacer-ripup/design/` (these files)
