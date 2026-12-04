# drt-neg-attach-stub — Overview

> Quality ticket: the routing output is **expected to change**.
> `drt-unrouted-analysis-s4` (v0.18.7) decomposed the s4+displacer
> residual on picorv32: **941 `neg_attach_stub` pins / 836 nets** —
> the largest remaining negotiation class (the 539-pin geometric
> floor is posture-invariant and out of scope). The attach crosstab
> (`tests/designs/picorv32/picorv32.drt.unrouted-analysis.s4.log`)
> shows every one of those pins died `Refused(Empty)` on the hard
> iteration with exactly two skip reasons live:
> `not_in_tree` 5,707 candidate-skips / 940 pin-skips and
> `foreign_gate_off` 1,821 / 941 pin-skips; every other skip reason
> is 0. This ticket (1) attributes the refusal to a named mechanism
> with per-pin/per-iteration numbers, (2) ships one bounded
> deterministic fix against the dominant mechanism, and (3)
> re-measures all four postures.

## What exists (verified against code on this HEAD)

- `route_one_net` (`src/drt/maze.rs` ~4301): seed → wave
  (`extend_once` + `absorb_taps` until every attachable pin is
  `connected`) → extraction `'outer` loop (`try_pin_paint` per
  connected pin, `close_self_spacing` may `Reject`-retry) →
  `NetOutcome::Routed(NetRoute, Vec<EdgeProbe>, ClosureResiduals)`
  or `Failed{unrouted, stub_blocked}`. `stub_blocked` pins are the
  `neg_attach_stub` population after the probe re-routes the net
  clean.
- `try_pin_paint` (~5358): candidates are `(pin_shapes × in-tree
  attach node)` `Proj` arms plus in-tree `Access` arcs. Skip order:
  `layer_mismatch` → **`not_in_tree`** (~5430/~5517 — the node was
  never grown into, checked *before* any occupancy scan) →
  `tried` → `nonadjacent` → verdict: `Immovable` (consumes
  `tried_*`), `Foreign(k)` → **`foreign_gate_off`** when
  `!prov_enabled` (~5460/~5581), `Clean` → pools. `prov_enabled =
  !hard && mode == OccMode::Enabled` (~5398). Empty `cands` →
  `Refused(Empty)` → `stub_blocked`.
- `attach_offer`/`attach_offers` (~5168/~4444): when
  `wave_steer && Enabled` (true on every measured posture), each
  attempt builds a per-`(pin, attach-node)` price table — the
  `try_pin_paint` candidate evaluation restricted to one node,
  occupancy fixed for the attempt. Under `hard` the offer is
  binary: `0` ⟺ ≥1 `Clean` candidate exists at the node;
  `attach_block_price` (`1<<16`) ⟺ no admissible candidate
  (foreign/immovable/none). The table feeds `extend_once`'s
  attach-entry surcharge and is **dropped at return** — it is the
  ready-made instrument for the clean-vs-blocked split this ticket
  needs.
- `probe_collisions`/`record_hits` (~2722/~2434): at commit, every
  committed paint class — tree edges, relaxed-via stubs/plates,
  **attach stubs and access vias**, closure fills — replays against
  *live* occupancy; foreign `Net(m)` hits record canonical
  net×net `prov` collisions, foreign `Pin(m)` hits record directed
  `prov_pins`. `displacers` = committers with ≥1 hit.
- Bad-set construction (~7934): soft iterations end with
  `next = failed ∪ displacers` under `RipupMode::Displacer` (the s4
  posture), `failed ∪ both parties of prov ∪ wire side of
  prov_pins` under `BothParties` (the shipped default). Then every
  `i ∈ bad` is ripped (`marks` unmarked, `hist[i] += 1`) and
  re-searched next iteration; `it == max_iters (8)` runs `hard`
  serially and its failures become `unrouted`.
- `AttachCensus`/`AttachPinRecord`/`AttachPinTally`/
  `fold_attach_census` (~372–572): per-pin last-attempt outcome,
  observational only, never in `RouteDb` — extending it cannot
  move `route_digest` or the DEF.
- Test harness (`tests/drt.rs`): `s4_leg_for` (~1566) /
  `shared_leg_cfg` (~1477) / `route_fresh` (~1588) /
  `probe_report_lines` (~2672) / `assert_probe_coverage` (~2729) /
  `attach_crosstab_lines` (~2809) / `emit_leg`+`emit_gate`
  (~4302/~4438); the four probe legs
  `test_unrouted_probe_{gcd,picorv32}{,_s4}` already pin every
  class/crosstab literal and the DEF xxh3.

## The mechanism the numbers already imply

On the terminal (hard) attempt every `neg_attach_stub` pin is
`connected` — the wave reached ≥1 of its attach nodes — yet every
in-tree candidate evaluated `Foreign` (`foreign_gate_off` > 0 on
all 941 pins, zero `Clean` pooled, zero `Immovable` consumes). The
5,707 `not_in_tree` skips are attach nodes the wave never grew
into; whether they offer `Clean` candidates is **not** recorded
anywhere today. Two mechanisms are live:

- **foreign-gate / blockers-must-move**: every attach node's stub
  is foreign-blocked; only re-routing the nets owning the blocking
  `Net` marks can clear them. Structural amplifier under
  `Displacer`: a blocker that committed cleanly is *immortal* — it
  never fails, never becomes a displacer, so its marks are never
  re-searched; the provisional attacher re-queues every soft
  iteration, hits the same marks, and the pair sits at the
  documented `iter_prov` plateau until the hard iteration refuses.
- **not_in_tree / retryable-ordering**: a `Clean` attach node
  exists out-of-tree (the wave connected the pin through a blocked
  node — directly, or *for free* via `absorb_taps` incidental
  tree contact, which ignores attach offers entirely) and a bounded
  tree extension could reach it.

The split between them is exactly what `attach_offers` already
computes per attempt — the design surfaces it into the census,
measures, then ships the fix matching the dominant class.

## Decisions

1. **Two phases, attribution first.** Phase A extends the attach
   census observationally (offer-class counts per pin + foreign
   blocker owner counts + per-attempt outcome-kind counters) and
   re-runs the four probe legs. It must be **output-invariant**:
   every existing `route_digest`/DEF-xxh3 pin holds unchanged —
   that is the prove-it. Phase B implements the bounded fix the
   attribution names.
2. **Primary fix candidate — attach-collision blocker rip-up.**
   Split the commit probe vec at the attach/edge boundary
   (`attach_probes` output), replay the attach slice through
   `probe_collisions` collecting the foreign `Net` owners it hits,
   and union those nets into `next` each soft iteration. Under
   `BothParties` this is a **provable no-op** (every `Net`-side
   attach collision is already a `prov` entry whose both parties
   re-queue), so the shipped-default routes stay byte-identical;
   under `Displacer` it unfreezes exactly the immortal blockers
   the s4 plateau is made of. Bounded: soft iterations only,
   `BTreeSet` ordering, `cap = 8`.
3. **Conditional secondary — bounded tree extension to clean
   attach nodes.** Only if attribution shows `clean_unreached`
   material *and* Phase B's measured residual still argues for
   it: after the wave loop, grow the tree toward out-of-tree
   `Clean` attach nodes of pins that would otherwise
   provisional-attach or refuse, under a fixed deterministic
   budget. Specified in `model.md`; not built unless the numbers
   demand it.
4. **Weighed and rejected for v1**: attach/pin ordering changes
   (the wave's target choice is cost-emergent, not
   list-ordered); extending provisional attach to `ObsPin`
   (instance-pin metal is a hard block by design — subcell
   overlap); unbounded fixpoint rip-up (explicitly out of scope).
5. **Measurement**: picorv32 s4 (primary), picorv32
   steered-default, gcd s4 + default — unrouted census,
   `neg_attach_stub` recount via the probe legs, DEF digests
   before/after (expected to differ on s4; stated, not hidden).
   `.log` extracts committed per convention; `docs/results.md`
   before/after entry.

## Hard constraints carried from the spec

- Determinism: double-run byte-identical DEF on ≥1 posture.
- Unrouted total must not increase on **any** measured posture.
- No new DRC/antenna findings vs the same posture pre-change.
- `test_unrouted_probe_*` legs keep passing — their pinned
  literals are re-measured and re-pinned where the route
  legitimately moved (s4 only, expected).
- Long legs in the **main checkout** `runs/` dirs, never
  `.kurena/wt/` (kurena#39).
- `cargo test --workspace --profile verify` + clippy
  `-D warnings`.

## Risks

- **Blocker re-route can fail** → a previously-routed blocker
  joins `unrouted`, potentially *increasing* the total while
  rescuing attach pins. This is the named regression risk of
  Fix A; the four-posture measurement gates it. Fallback if it
  fires: restrict blocker re-queue to the last soft iteration
  (one re-route chance before hard) or drop to Fix B.
- **`clean_unreached` turns out dominant** → Fix A alone won't
  move the class; Fix B is the specified answer but costs a
  second bounded search pass per qualifying attempt. The
  attribution phase exists precisely to avoid building the wrong
  fix.
- **picorv32 legs are ~20–35 min each** — measure runs launch
  detached with output teed to scratch; committed `.log`s come
  from green-proof runs (the `drt-unrouted-analysis-s4` /
  `drt-attach-refusal-census` resume pattern).
- **Offer-class table ripples**: `attach_offer`'s return type and
  the `attach_offers` container change shape — mechanical, but it
  touches `attach_surcharge_table`, `extend_once`'s parameter,
  `attach_offers_bytes`, and maze unit tests. Phase A keeps the
  *price* semantics bit-identical (the wave sees the same
  `u32`s).

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (census fields, offer-class
  table, `NetOutcome::Routed` probe split, bad-set extension)
- `crates/grus-eda-core/src/drt/probe.rs` (only if the crosstab
  print/join needs the new record fields — expected: print-side
  only, route path untouched)
- `crates/grus-eda-core/tests/drt.rs` (attribution lines, new
  assertions, re-pinned literals, determinism leg)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `tests/designs/{gcd,picorv32}/*.drt.neg-attach-stub.*.log`
  (committed extracts, `.log` convention)

## Outcome (implementation record)

Phase A attribution named the dominant mechanism on all four
postures: **`clean_miss` / foreign-wall** — every `neg_attach_stub`
pin's attach offers were clean but unreachable (`clean_tree = 0`),
while every in-tree candidate was `Foreign`-walled by committed
`Net` routes (`blk_net` > 0, `blk_pin` = 0). Counts: gcd steer
40/40 pins, gcd s4 35/35, picorv32 default 1,077/1,077, picorv32
s4 941/941 `clean_miss`-dominant.

Phase B shipped a bounded variant of the blocker rip-up: instead of
collecting attach-collision blockers through `prov` every soft
iteration (Fix A as designed — redundant under `BothParties`,
where those collisions already re-queue), the hard iteration's
refused-pin blocker sets (`AttachCensus.blockers`) union into a
one-shot extension — `ATTACH_EXT_SOFT_ITERS` (3) soft iterations
plus a new hard one — gated to `displacer` postures so
`BothParties` routes stay byte-identical.

Measured: picorv32 s4 `neg_attach_stub` 941 → 588 pins (836 → 497
nets), unrouted 1,452 → 1,094; gcd s4 53 → 30 nets, `neg_attach_stub`
35 → 10. BothParties postures byte-identical on both designs.
Full tables in `docs/results.md` (`drt-neg-attach-stub` entry).
