# drt-displacer-ripup: §2.4 displacer-only rip-up fallback

`docs/e6-negotiation.md` §2.4 names the displacer rip-up as the
designed fallback for herd-oscillation / victim-stranding under
per-resource history. The trigger has fired: with
`--res-hist-step 4` on picorv32 the `iter_prov` tail *rises*
above the pre-change plateau (accepted at card #71 as the §2.4
signal; displacer rip-up named follow-up).

Today `bad` is built from "both parties of every `prov`
collision" — contested resources end up with zero claimants in
`occ`, which is why unconditional symmetric reads were needed and
why the herd can migrate together. §2.4 option 2 changes `bad` to
"the *displacer* only": the committing net whose
`probe_collisions` recorded the hit keeps its route, the
displaced-upon party is re-queued. Every contested resource then
retains ≥1 claimant, hit-conditional reads become sufficient
again, `bad` shrinks (less work per iteration), and per-net
`hist` differentiates naturally because only losers escalate.

## Scope

1. Implement §2.4 option 2 in `route_prepared`: collect
   `BTreeSet<NetId>` of committers with ≥1 recorded collision
   during the commit loop (no `Collision` shape change needed —
   `probe_collisions` already knows which net committed against
   which); build `bad` from that set instead of both-parties.
   The doc estimates ~50 lines plus tests.
2. **Gate decision is the card's, not yours**: the change alters
   negotiation structure for ALL runs, not just res-hist ones.
   Implement it, measure step-0 (default) AND `--res-hist-step 4`
   on gcd + picorv32 (unrouted, `iter_prov` tail, `route_ms`,
   RSS), and present both postures honestly — e.g. always-on vs
   gated behind a flag vs res-hist-only — with the data. Do not
   silently change default routing.
3. Name the costs the doc predicts and check them: commit-order
   bias (earlier-in-`bad` wins — deterministic but arbitrary)
   and stranded victims (a kept net is never re-evaluated).
   The census/probe legs should show whether victim-stranding
   actually regresses unrouted vs the both-parties baseline.
4. `docs/e6-negotiation.md` §2.4 updated to record what landed
   (or why not); `docs/results.md` dated entry with the
   before/after tables.

## Hard constraints

- Determinism preserved (fixed thread count ⇒ identical result);
  the `BTreeSet` collection order must not leak into routing
  decisions nondeterministically.
- `OccMode::Disabled` byte-identity preserved where the spec
  surface allows; goldens regenerate via committed scripts if
  output legitimately moves.
- If measurements show the displacer posture is strictly worse
  (victim-stranding dominates), report that and leave it
  unmerged-by-default — an honest negative is a valid outcome.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (`route_prepared` bad-set
  construction, commit-loop collision attribution)
- `crates/grus-eda-core/tests/drt.rs` (pins for the new bad-set
  semantics)
- `docs/e6-negotiation.md`, `docs/results.md`
