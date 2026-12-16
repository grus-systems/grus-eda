# drt-met1-underuse — phase-b (conditional)

Engaged **only** on `mechanism-named:<class>` with a bounded site.
On `diffuse`, or named-but-unbounded, the ticket lands
measurement-only.

## Candidate sites per class

| verdict | candidate fix | site | boundedness |
|---|---|---|---|
| `access-stack` | extend/rebalance met1 access-via candidates or attach pricing — e.g., widen `ACCESS_K`, add met1-layer attach candidates, relax masked-layer via confinement where legal | `maze.rs::access_vias` (~3606), `attach_offer`/`try_pin_paint` (~6528), possibly `access.rs` | ~50–150 lines; must preserve pin-legal attach semantics |
| `track-supply` | **likely none** — if channel track-length is genuinely scarce, that is physics, not a bug. Bounded candidate exists ONLY if scarcity is self-inflicted: `hull_masked_layer` treats every master as met1-painting; masters whose LEF shows no met1 interior paint could allow met1 transit → per-master mask refinement | `graph.rs::hull_masked_layer`/`hull_host_open_layer` + LEF OBS/paint parse | ~80–150 lines; needs per-master met1-paint table; risk: DRC legality |
| `cost-term` | per-layer term in `edge_cost` — met1-targeted (subsidy or per-µm normalization). **Caution:** scoping ticket's upper-layer surcharge moved share −4.9pp but breached unrouted (+12/+11); a met1-*favoring* arm faces the same knife-edge from the other side | `maze.rs::edge_cost` (~2669) | ~20–60 lines; gate is the whole question |
| `structural` | region/topology completion — extend met1 coverage where offer-gap measured (guide-box-bounded supply vs demand), spare-layer or via-edge density fix | `graph.rs::net_region`, via-edge construction, `tracks.rs` grid-gap handling | site TBD by which structural sub-mechanism the legs name; could exceed bounded → measurement-only |
| `diffuse` | — | — | measurement-only |

## Selection rule

Pick the **smallest** change that addresses the named mechanism's
primary metric. If the named class's only candidate exceeds ~150
lines or cannot preserve invariants, ship measurement-only and
record the candidate as follow-up.

## Invariants (pre-registered — decision.md §5)

- picorv32 `unrouted ≤ 1,814`; `lef_expressible` ≤ pinned.
- Antenna join exact.
- gcd control green.
- Determinism cmp-clean where permitted.
- Version bump same commit iff output changes;
  `picorv32.drt.ours.reference.json` regenerated only if a fix
  ships.
- `cargo test --workspace --profile verify` + clippy `-D warnings`.
- Prove-red on any golden/literal pin changes.
- Breached arm → revert to measurement-only; record the failed
  arm's numbers (the scoping ticket's precedent: arms landed
  measurement-only, not reverted code).

## Phase-B commit shape

One commit: fix + version bump + (pins/reference regen if output
moved) + docs (`results.md`/`e6-drt.md`/`status.md`) +
run-record verdict. Test-side dump additions from Phase A stay in
their own earlier commit.
