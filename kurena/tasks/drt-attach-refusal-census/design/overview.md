# drt-attach-refusal-census — overview

Spec of record: `kurena/tasks/drt-attach-refusal-census/spec/{goal,acceptance}.md`.
Measurement-only task: attribute every `try_pin_paint` attach refusal
to a concrete per-pin reason, join it per-pin with the `drt::probe`
`RootCause` classification, and report whether attach-side headroom
remains on gcd and picorv32.

## Why

`drt-provisional-attach` (Mechanism B) landed verified-but-inert:
foreign-carrying attach candidates pool (`foreign_pooled` 6 on gcd /
66 on picorv32 over soft iters) yet a clean candidate always wins the
sort, so `prov_painted=0` and routed output is byte-identical. The
`neg_attach_stub` residue — the largest negotiation class (picorv32:
1,539 pins / 1,344 nets of the 3,489 probed; 84.6% negotiation share)
— is therefore NOT explained by a missing attach soft-pass. Its pins'
real-run refusals resolve some other way, and today nothing counts
*which* way.

`AttachStats` (`maze.rs`) counts per-call *events* — aggregates
printed as `drt: attach iter=N …` under `GRUS_DRT_TIMING`, no
per-pin attribution, no refusal reasons. `drt::probe` classifies
each unrouted pin post-hoc (`NegAttachStub` = real `Unattachable` +
probe `Connected` + `pin ∈ stub_outside_cover`) but carries no
attach-side reason. This task fills the gap.

## Approach (summary — `model.md` has the mechanics)

1. **Per-pin census beside `RouteDb`.** A new `AttachCensus`
   (`PinId → AttachPinRecord`, last-attempt-wins) is produced inside
   `route_prepared`'s rip-up loop and returned as a third element of
   `route_nets_with_progress`'s tuple — `RouteDb` itself gains no
   fields and `route_digest` is untouched. Each `route_one_net`
   attempt builds an attempt-local `BTreeMap` (the same
   per-attempt-`AttachStats` pattern the parallel snapshot search
   already uses); the serial commit tail merges attempts in `bad`
   order, so the census is thread-count independent by construction.
2. **Last call wins, by construction.** `try_pin_paint` writes the
   pin's outcome on every call; within an attempt `None` is
   absorbing (candidate admissibility shrinks monotonically —
   `tried_proj`/`tried_arc` only grow, everything else is
   attempt-static), so the stored `Refused` is necessarily the
   terminal one. Across attempts the later attempt's merge
   overwrites — for unrouted nets the hard iteration is always the
   last attempt.
3. **Refusal taxonomy.** `Refused` splits `RejectExhausted`
   (every pooled candidate was painted then consumed by
   `close_self_spacing`'s `Reject` — derived from per-attempt
   consume provenance `reject > 0 ∧ immovable == 0`) from `Empty`
   with a last-call skip histogram (`tried`, `immovable`,
   `foreign_gate_off`, `mask_skip`, `nonadjacent`, `not_in_tree`,
   `layer_mismatch`, `no_arc`, plus pin-level `no_proj_window` /
   `no_access` markers). `NotAttempted` covers pins whose last
   attempt died before extraction — eagerly marked at
   `route_one_net` entry and overwritten by real outcomes if
   extraction runs.
4. **Iter context per pin.** Each record carries `hard`,
   `prov_enabled`, and `iter`, so the hard iteration's
   `prov_enabled=false` gate-off population is distinguishable
   from soft-iter `OccMode::Disabled` gate-off skips (acceptance
   item 1).
5. **Join.** `probe::attach_crosstab(&ProbeReport, &AttachCensus)`
   — a pure function over the `u.failed` pin set (the probe already
   iterates exactly this set) producing `RootCause` × outcome cells
   plus a `RootCause` × skip-reason breakdown for refused pins.
   Printed by `tests/drt.rs` on both legs — reproducible via the
   committed `cargo test` commands.

## Key decisions

- **Egress via tuple, not `RouteGraphs`.** `route_nests_with_progress`
  returns `(RouteGraphs, RouteDb, AttachCensus)`. `RouteGraphs` is
  the *graph-build* census — a route-time per-pin outcome does not
  belong inside it, and bulk `build_route_graphs_ext` callers would
  carry a meaningless empty field. The tuple costs one destructure
  update in `main.rs` and two in `tests/drt.rs`; `route_nets`
  keeps `-> RouteDb` via `.1`.
- **`PinId` is the join key.** A DEF pin belongs to exactly one net
  (`db.pin_nets` is single-valued), so `PinId → record` is unique;
  the probe's `(net, pin)` iteration resolves to the same key.
- **`reject_exhausted` is derived, not counted at the refusal
  site.** The terminal call's `tried` skips cannot split
  Reject-consumes from Immovable-consumes; per-attempt tally
  counters (`reject`, `immovable`) record provenance as it happens
  and the refusal kind is computed once, at the absorbing `None`.
- **`AttachStats` stays.** It counts events per iteration for the
  `GRUS_DRT_TIMING` line; the census is per-pin last-state. Both
  observational, neither reads the other.

## Honesty contract

- **Observational only.** The census is written, never read by a
  routing decision; it never touches occupancy, cost, sort order,
  `RouteDb`, or `route_digest`.
- **Byte-identical routed output** is the regression pin: route
  digests, `iter_prov`, `iter_progress`, goldens unchanged;
  `GCD_OCC_OFF_DIGEST` holds.
- **Determinism preserved.** Fixed thread count ⇒ identical census
  (serial merge in `bad` order; per-attempt maps are
  single-threaded). Pinned by test.
- **Coverage is total by construction.** Every member pin of every
  attempted net gets a record (eager `NotAttempted` mark +
  extraction overwrites), so `census_missing == 0` over `u.failed`
  is an assertable invariant, not a hope.
- **No version bump** — unmerged branch, instrumentation + docs +
  tests only; same rationale as `drt-provisional-attach` (rationale
  goes in the commit message).

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — census types, the
  `route_one_net`/`try_pin_paint`/`route_prepared` plumbing, the
  `route_nests_with_progress` 3-tuple, the `GRUS_DRT_TIMING`
  summary line, unit pins in `mod tests`.
- `crates/grus-eda-core/src/drt/probe.rs` — `attach_crosstab` +
  `AttachCrosstab`; the `route_one_net` call-site census arg.
- `crates/grus-eda/src/main.rs` — `route_nests_with_progress`
  destructure (spec `## Files` gap — flagged for the card).
- `crates/grus-eda-core/tests/drt.rs` — leg census capture,
  crosstab prints + literal pins on gcd and picorv32.
- `docs/results.md` — dated entry: cross-tab, per-reason
  `neg_attach_stub` fractions, verdict + named follow-ups or
  "exhausted".
- `docs/e6-drt.md` — one instrumentation paragraph (proposed;
  E0 rule 8 parity with `drt-provisional-attach`).

Out of scope: any routing-behavior change; `AttachStats` itself;
probe classification; `neg_attach_port`/`geom_*` mechanism work;
the follow-up tickets the data may name (this task measures, it
does not build them).
