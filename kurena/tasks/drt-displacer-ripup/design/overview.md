# drt-displacer-ripup — overview

Spec of record: `kurena/tasks/drt-displacer-ripup/spec/goal.md` +
`spec/acceptance.md`, implementing `docs/e6-negotiation.md` §2.4
option 2 — the *displacer rip-up* fallback named when the K2 sweep
showed the `iter_prov` tail rising above the pre-change plateau
(card #71 accepted that as the §2.4 escalation trigger;
`drt-res-hist` `decision.md` §2).

This ticket **implements the mechanism and measures it**; the ship
posture (always-on / flag / res-hist-only / not at all) is the
card's decision, presented with the A/B data — default routing is
not changed silently.

## Resume state (revised 2026-12-01 — do not restart)

The first implement run timed out mid-measurement. Its wip
checkpoint `5c65084` ("kurena: wip checkpoint") on this branch is
the resume point — the mechanism, all pins, CLI surface, mechanism
docs, and a drafted `docs/results.md` entry are already committed
there. Pick up at measurement completion; do **not** re-implement.

Landed at the checkpoint (verified against the diff and spot-runs
at planning time — `cargo check --workspace` green, all four new
maze unit pins and all three `tests/drt.rs` displacer pins pass
under `--profile verify`):

- `RipupMode` + `MazeConfig.ripup` (default `BothParties`), the
  `record_hits`/`probe_collisions -> bool` hit signal, the
  `displacers: BTreeSet<NetId>` commit-loop collection, and the
  `bad` mode branch — exactly per `model.md`/`api.md`.
- `drt.rs` re-export, CLI `--ripup-mode {both-parties,displacer,
  res-hist}` + parse asserts.
- `docs/e6-negotiation.md` §2.4/§3.3 and `docs/e6-drt.md` §7/§8
  updated to the landed semantics.
- Version bump 0.17.1 → 0.17.2 (`Cargo.toml` + `Cargo.lock`).
- `docs/results.md` dated entry drafted: all four gcd legs'
  numbers recorded; picorv32 cells marked IN FLIGHT.

Remaining work is measurement completion + results
finalization + verify — `steps.md` is the resume plan, and
`measurement.md` §3 records each leg's actual state.

## The semantics question this design resolves

`goal.md` prose says "the committing net whose `probe_collisions`
recorded the hit keeps its route, the displaced-upon party is
re-queued." Read literally that puts the *foreign* party in `bad` —
the opposite of `acceptance.md`, which defines the bad-set input as
"the displacer set (committers with ≥1 recorded `probe_collisions`
hit)", and of `e6-negotiation.md` §2.4, which says to "collect
`BTreeSet<NetId>` of committers with ≥1 recorded collision" and
that "the displaced-upon party keeps its new route committed."

**Resolution (model.md §1): the later committer is the displacer
and is re-queued; the already-committed foreign party keeps its
route.** This is the only reading consistent with all three of:

- acceptance.md's "committers with ≥1 recorded hit" as the `bad`
  input;
- e6 §2.4's "earlier-in-`bad` nets win contests" commit-order bias
  (the earlier committer must be the one that stays);
- e6 §2.4's purpose — "every contested resource retains ≥1
  claimant in `occ`" — which holds because the *foreign* party's
  marks are never ripped up.

`goal.md`'s "keeps its route / displaced-upon party is re-queued"
clause is treated as a wording slip against its own acceptance
checklist; `docs/e6-negotiation.md` §2.4 is updated in this ticket
to state the landed semantics unambiguously (`docs.md`).

## What lands

1. `RipupMode` on `MazeConfig` — `BothParties` (current behavior,
   **the shipped default this ticket**), `Displacer` (§2.4 option
   2), `ResHistOnly` (displacer iff `res_hist_step > 0` — the
   res-hist-only posture, selectable without a second flag; the CLI
   spells it `res-hist`). `api.md`, `model.md` §2. **Landed.**
2. `probe_collisions`/`record_hits` report whether `own` recorded
   ≥1 foreign hit; the soft-commit loop collects
   `BTreeSet<NetId>` committers into `displacers`;
   `bad = failed ∪ displacers` under `Displacer`, unchanged
   both-parties construction otherwise. `model.md` §3–§5.
   **Landed.**
3. CLI `--ripup-mode {both-parties,displacer,res-hist}` so every
   posture is measurable from the shipped binary; default
   `both-parties`. `api.md` §2. **Landed.**
4. Pins: a `route_prepared`-seam unit test proving the bad-set
   membership rule, a gcd integration divergence pin, an
   `OccMode::Disabled` byte-identity pin, a `ResHistOnly`-resolution
   pin, and the CLI argv assert. `tests.md`. **Landed, all green.**
5. Measurement: step-0 **and** `--res-hist-step 4` on gcd +
   picorv32 — unrouted census, `iter_prov` tail shape, `route_ms`,
   peak RSS — before/after tables in `docs/results.md`, plus the
   commit-order-bias and stranded-victim checks. `measurement.md`.
   **In progress at resume** — gcd s4 displacer leg killed
   mid-run, picorv32 s4 still in flight; see `measurement.md` §3.
6. Docs: `e6-negotiation.md` §2.4/§3.3 record what landed;
   `e6-drt.md` §7/§8 describe the mode; `results.md` dated entry;
   `status.md` only if the posture lands release-worthy.
   `docs.md`, `decision.md`. **Mechanism docs landed; the
   `results.md` entry is a draft awaiting final cells.**

## Key decisions

1. **Default stays `BothParties`.** The mechanism is measurable via
   `MazeConfig.ripup` / `--ripup-mode`; flipping the default is the
   card's call after the A/B tables exist. `OccMode::Disabled`
   routes stay byte-identical under every mode (no foreign hits are
   ever recorded, so `displacers` is empty and both constructions
   degenerate to `failed`).
2. **`ResHistOnly` variant now, default flip later.** Carrying the
   coupled mode costs one enum arm; it makes the "res-hist-only"
   posture a config choice rather than a second code change.
3. **Hit detection via a `bool` return, not set-size deltas.**
   `probe_collisions -> bool` / `record_hits -> bool` express
   "≥1 recorded hit" directly and stay correct if `Collision`
   dedup keys ever change; length snapshots would silently
   under-count duplicate hits. `model.md` §3.
4. **`prov_pins` needs no special case.** Its `a` side *is* the
   committer (`own`), so a wire→pin hit already lands `own` in
   `displacers`; the directed re-queue semantics are preserved by
   construction. `model.md` §5.
5. **Honest negative is a valid outcome.** If stranded-victim costs
   dominate, the card can keep `BothParties` as default and the
   displacer path stays opt-in (or is dropped) — recorded, not
   hidden. `decision.md`.

## Files

Superset of paths the implementation may touch.

- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/tests/drt.rs`
- `crates/grus-eda/src/main.rs`
- `Cargo.toml`
- `Cargo.lock`
- `docs/e6-negotiation.md`
- `docs/e6-drt.md`
- `docs/results.md`
- `docs/status.md`
- `kurena/tasks/drt-displacer-ripup/design/`
