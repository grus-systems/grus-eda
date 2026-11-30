# stats — attach-pool census (`AttachStats`)

Purpose: measure the population the route outputs cannot see.
`iter_prov` identity + byte-identical digests prove no provisional
attach *committed*; they say nothing about candidates that were
pooled provisionally and then outscored or `Reject`-consumed.
`AttachStats` is the missing trace — pure observation, zero effect
on routing decisions or `RouteDb`.

All changes in `crates/grus-eda-core/src/drt/maze.rs` unless noted.
Line numbers are post-`39e4065` HEAD.

## 1. The struct

```rust
/// Attach-pool census — observational only: counted per
/// `route_one_net` attempt, emitted under `GRUS_DRT_TIMING`, never
/// read by a routing decision and never serialized into `RouteDb`.
/// Answers whether Mechanism B's provisional pool ever forms:
/// `iter_prov`/`route_digest` identity bounds only the commit
/// side, while pool-then-`Reject` leaves no trace without these
/// counters. Counts *events* — a candidate re-pooled on a `Reject`
/// retry counts again — not distinct candidates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AttachStats {
    /// Pooled candidates with `k_foreign > 0`, summed over every
    /// `try_pin_paint` call (gate-open iterations only — foreign
    /// verdicts under `hard`/`Disabled` never reach the pool).
    pub foreign_pooled: u64,
    /// `try_pin_paint` calls whose sorted winner had
    /// `k_foreign > 0` — provisional paints attempted, whether the
    /// paint later `Reject`s or commits.
    pub prov_painted: u64,
    /// Provisional paints consumed by `ClosureResult::Reject`.
    pub prov_rejected: u64,
    /// Provisional attach elements on `NetOutcome::Routed` — these
    /// commit and each must record ≥1 `prov`/`prov_pins` collision
    /// (`iter_prov` moving is the cross-check; `prov_committed > 0`
    /// with flat `iter_prov` is an invariant violation, not noise).
    pub prov_committed: u64,
}
```

`pub(crate)` — `probe.rs` names the type for its throwaway. Place
it next to `IterStat`/`NetOutcome` (~L230/L2421). Add an
`AddAssign` impl (or `fn add(&mut self, o: &AttachStats)`) for the
parallel fold — four field adds.

## 2. `try_pin_paint` — two new params, three count sites

Signature gains (append after `tried_arc`, keeping the paint-map
params together):

```rust
    stats: &mut AttachStats,
    /// Out: the winning candidate's `k_foreign` — `0` for
    /// `Strict`/clean/`None`. The caller keeps a parallel
    /// `elem_foreign` vec so the `Reject` arm and the `Done`
    /// commit count know which painted elems were provisional.
    foreign: &mut u32,
```

Count sites (all unconditional — a handful of adds per call, far
below timer noise; only *emission* is gated, same contract as
`ScanStats`):

1. After `cands.sort_by_key` / before `cands.first()`:
   `stats.foreign_pooled += cands.iter().filter(|c| c.foreign > 0).count() as u64;`
   — counts pooled *events*; under a closed gate `Foreign(k)`
   verdicts `continue` before pooling so the counter is
   automatically gate-scoped.
2. After `let w = cands.first()?` (i.e., a paint will happen):
   `if w.foreign > 0 { stats.prov_painted += 1; }` and
   `*foreign = w.foreign;` — placed before the `match w.elem`
   paint block. `*foreign` is written on every return path:
   `0` on the `Strict` early return and on `None` (assign at fn
   top or per-arm — pick one and keep the contract total).

`AttachElem`, the sort, the paint blocks, and every existing
param are unchanged — the landed mechanism is not touched.

## 3. `route_one_net` — one new param, per-pin foreign tracking

Signature gains `stats: &mut AttachStats` as the last param
(after `res_hist`). Inside:

- `let mut elem_foreign: Vec<u32> = vec![0; m];` beside `elem`
  (L3456 area).
- `'outer` for-loop (~L3460): `let mut foreign = 0u32;` per pin,
  pass `stats` (auto-reborrow) and `&mut foreign` into
  `try_pin_paint`; on `Some(e)`:
  `elem[pi] = Some(e); elem_foreign[pi] = foreign;`
- `ClosureResult::Reject` arm (~L3501): before/with
  `elem[pin].take()` —
  `if elem_foreign[pin] > 0 { stats.prov_rejected += 1; }` then
  `elem_foreign[pin] = 0;` unconditionally (keeps the invariant
  `elem_foreign[pi] > 0` ⟺ `elem[pi]` is a live provisional
  paint).
- Just before `NetOutcome::Routed(...)` construction (~L3600,
  *after* the `stub_blocked` early `Failed` return so failed nets
  never count):
  `stats.prov_committed += elem.iter().zip(&elem_foreign).filter(|(e, f)| e.is_some() && **f > 0).count() as u64;`
  — counting here, not at `ClosureResult::Done`, is what makes
  the name honest: a net that provisional-attaches pins then dies
  `stub_blocked` commits nothing.

Early `fail(...)` returns happen before the attach pass — stats
stay zero, correct.

## 4. `route_prepared` — per-iteration aggregation + emission

- `let mut attach_iter = AttachStats::default();` per iteration —
  inside the `while` loop beside `prov`/`prov_pins`/`res_demand`
  (~L5177–5185), *not* beside `iter_stats` (which is declared
  outside the loop at L5166).
- **Hard arm** (serial, L5213): pass `&mut attach_iter` directly —
  accumulates across the serial loop. All counters stay 0
  (`prov_enabled` false ⇒ foreign never pools); harmless.
- **Soft arm** (rayon, L5270–5301): inside the `map_init`
  closure, `let mut st = AttachStats::default();`, pass `&mut st`
  to `route_one_net`, return `(out, attempt_b, st)` — the
  `outcomes` tuple grows to
  `Vec<(NetOutcome, usize, AttachStats)>`. `AttachStats: Copy` so
  the extra 32 bytes/attempt is noise. Update the two consumers:
  `net_outcome_bytes` fold (`|(o, _, _)|`) and `attempt_hi`
  (`|(_, b, _)|`), and the commit-loop destructure
  `((outcome, _, st), &i)` folding `attach_iter += st` (field
  adds) before/inside the existing match — fold once per outcome,
  order irrelevant (commutative sum).
- **Emission**: next to the existing `drt: iter` timing block
  (L5415–5434, soft iterations only — the hard `break` precedes
  it, matching `drt: iter`'s own coverage):

  ```rust
  eprintln!(
      "drt: attach iter={it} foreign_pooled={} prov_painted={} \
       prov_rejected={} prov_committed={}",
      attach_iter.foreign_pooled, attach_iter.prov_painted,
      attach_iter.prov_rejected, attach_iter.prov_committed,
  );
  ```

  Per-iteration lines; `docs/results.md` sums them. Counters are
  counted unconditionally (cheap); only this print is
  `GRUS_DRT_TIMING`-gated — the `ScanStats` contract.

## 5. `probe.rs` call site

`probe_net` (probe.rs ~L428) passes a throwaway:
`&mut AttachStats::default()` — or a named local if clearer.
Add `AttachStats` to the existing `crate::drt::maze::{...}` use
list. Probe occupancy carries no `Net`/`Pin` marks ⇒ every
counter is structurally 0 there; the throwaway documents that.

## 6. Test call sites

`route_one_net` is called directly at maze.rs ~L6094, ~L7258,
~L7875, ~L7932 — append `&mut AttachStats::default()` (or a named
local where asserted). `fx_paint` (test helper, ~L7461) gains two
internal locals (`stats`, `foreign`) passed through; its return
type is unchanged so existing `test_try_pin_paint_*` assertions
are untouched.

`test_provisional_attach_records_collision` (~L7810) binds
`let mut astats = AttachStats::default();`, passes `&mut astats`,
and after the `Routed` destructure asserts the census agrees with
the collision replay:

```rust
assert_eq!(astats.prov_committed, 1);
assert_eq!(astats.prov_painted, 1);
assert_eq!(astats.prov_rejected, 0);
assert!(astats.foreign_pooled >= 1);
```

(The fixture's only attach path is foreign-blocked ⇒ exactly one
provisional pool/paint/commit; `foreign_pooled >= 1` because the
`'outer` retry may re-pool — assert `>=`, not `==`.)

## 7. Byte-identity argument

- `AttachStats` lives in locals/params — never in `RouteDb`,
  `IterStat`, `NetOutcome`, or any hashed structure. `route_digest`
  (`put` list L5740–5769) is untouched.
- Counting is `u64` adds on per-attempt locals — no shared
  mutable state, no atomics needed (each rayon task owns its
  `AttachStats`; the serial fold is a plain sum). Deterministic.
- `OccMode::Disabled`/hard: `Foreign(k)` verdicts `continue`
  before pooling ⇒ counters structurally 0 ⇒ the `Disabled`
  byte-identity pin (`GCD_OCC_OFF_DIGEST`) cannot move.
- `probe.rs` throwaway ⇒ probe output unchanged (already
  byte-identical by the no-foreign-marks argument).
- The `drt: attach` line is stderr-only, `GRUS_DRT_TIMING`-gated —
  same observability class as `drt: iter`/`drt: mem`.

## 8. What can go wrong (watch items)

- **`prov_committed > 0` with flat `iter_prov`** ⇒ the §3.3/§9
  safety invariant is violated — a provisional attach committed
  without recording a collision. That is a *bug in the landed
  mechanism*, not a census artifact: stop and report, do not
  paper over with wording.
- **`elem_foreign` drift**: any path that sets `elem[pi]` without
  updating `elem_foreign[pi]` (or vice versa) miscounts. The only
  writers are the `Some(e)` arm and the `Reject` arm — keep both
  updates adjacent.
- **`stub_blocked` nets**: provisional elems on a net that
  ultimately `Failed`s must not count as committed — hence the
  count sits after the early `Failed` return, on the `Routed`
  path only.
