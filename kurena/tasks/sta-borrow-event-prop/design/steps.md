# sta-borrow-event-prop — steps

Ordered, committable units. Each step lists its gate; a red gate stops
the pipeline with the failure recorded in `docs/results.md`. Steps may
be merged or split at implementation discretion, but the *ordering*
constraints are load-bearing: census before consumers, scalar-
invariance before the scalar flip.

## Step 0 — branch + baseline (no code)

- `git status` clean; record `cargo test --workspace --profile verify`
  and clippy `-D warnings` baseline if not already green on this branch.
- Re-run the two ignored strict tests once to reconfirm the named
  residual (27 zero-wire / 101 SPEF field mismatches, `u_la3/D`
  4.251 vs 2.130 ns) — cite `sta-latch-borrow-prop` results, do not
  re-derive.

**Gate:** baseline green (ignored tests stay ignored).

## Step 1 — `borrow_cone` + `ArrivalEvent` + seed events + census tests

- `StaPrepared.borrow_cone` BFS (`api.md` §2).
- `ArrivalEvent`, `merge_event`, `EVENT_CAP` placeholder 8 (`api.md`
  §1).
- `eval_seed_events` + shared seed enumeration (`api.md` §3).
- `eval_sta` gains `event_cap` param; `EvalOutcome.events`; census
  tests per `census.md` (uncapped `usize::MAX` runs on
  `latch_parasitic` zero-wire + SPEF and `latchscale` s1).
- **No propagation yet** — events contain seeds only. Scalar-invariant
  trivially holds.

**Gate:** `cargo test --workspace --profile verify` + clippy green;
census `--nocapture` output harvested.

## Step 2 — event propagation through arcs + nets (scalar-invariant)

- `eval_pin` triple return; per-leg event propagation for non-borrow
  arcs; net-stage event shift inside `eval_pin` (ordering per `api.md`
  §4).
- Borrow arm emits per-event launches into the event table **only** —
  scalar merge untouched.
- Determinism self-check: run `latch_parasitic` twice (or rely on
  existing determinism tests) — event tables must be reproducible.

**Gate:** full workspace tests + clippy green; **every report field
bit-identical** — diff `run_sta*` outputs on `latch_parasitic`,
`latch_borrow`, `latchscale` s1, and a non-latch fixture
(`gcd`/`aes` `sta_edge`) before/after. Any scalar drift = bug in event
code touching scalar state; fix, don't ship.

## Step 3 — EVENT_CAP from census

- Compute cap per `census.md` decision rule; set constant + comment;
  record census table in `docs/results.md`.
- Re-run propagation with the real cap; verify retention — capped vs
  uncapped `eval_sta` must produce **identical scalar state and
  reports** on `latch_parasitic` (the per-field keep-set covers every
  scalar-consumed extreme; add a `#[cfg(test)]` assertion comparing
  capped vs uncapped scalar states).

**Gate:** tests green; `results.md` census entry committed.

## Step 4 — scalar borrow merge flip

- Borrow arm scalar side merges every surviving event launch
  (`api.md` §5). `arrival_min` stays `+INF`.
- Expected movement: `latch_parasitic` (both modes), `latch_borrow`,
  `latchscale` latch-Q-fed endpoints. Everything else must not move.

**Gate:** workspace tests green (strict `latch_parasitic` tests stay
ignored — they will still fail on endpoint scoring); record per-
fixture WNS/TNS/hold deltas for the moved fixtures in `docs/results.md`
— this is the first honest signal of how far the scalar fix alone
gets.

## Step 5 — endpoint per-event scoring + `Worst.ev`

- `CornerView` + extracted `score_polarity`; `collect_endpoints`
  events param; per-event candidates with `ev = idx+1`; per-event
  `xdomain_defer`.
- All 19 `Worst` literals + test helper updated.

**Gate:** non-`latch_parasitic` fixtures bit-identical (scalar path
unchanged); `latch_parasitic` strict tests re-run — record residual
count vs the 27/101 baseline; workspace tests green.

## Step 6 — trace + partitioned events

- `class_events`/`union_events` in `run_sta_partitioned`; `trace_path`
  event replay; both `trace_critical_paths` call sites.
- Verify `--paths` output on `latch_parasitic` shows per-launch start
  points matching `probe_borrow.txt` path lists (spot-check `u_la3/D`
  class endpoints: expect ~4–8 paths where scalar showed 2).

**Gate:** workspace tests green incl. path-trace tests on other
fixtures (scalar `ev=0` path must be bit-identical); clippy green.

## Step 7 — strict tests: green or re-pin

Per `tests.md`: un-ignore `test_sta_edge_latch_parasitic_zero_wire` /
`_spef` if residual is within the comparator's field tolerances, else
re-pin with lineage (new expected values + documented residual in
`results.md`, test renamed to reflect pinned-not-golden status — or
kept strict on a reduced field set per the existing
`golden_subset` precedent). `eval_setup` slew-reuse residual: verify
the v0.17.2 fix covers it; if a *new* slew-related residual appears,
name it — do not silently absorb.

**Gate:** strict tests green-or-honestly-pinned; `golden_subset`
updated; no `#[ignore]` left without a named residual.

## Step 8 — measurement + docs

- `docs/results.md`: census (step 3), per-step deltas, final
  WNS/TNS/hold/endpoint-field table zero-wire + SPEF, `sta` wall time
  vs baseline (verify profile), cap-sensitivity note for `latchscale`.
- `docs/e3-sta.md` latch paragraph + `docs/status.md` E3 row (`docs.md`).
- Version bump `0.17.3` → `0.17.4` + `Cargo.lock` in the first
  functional commit of this branch (whichever step first changes
  behavior — step 2 is still scalar-invariant so the bump can land
  with step 4 or earlier; keep it with the first *output-changing*
  commit per AGENTS.md §5).

**Gate:** `cargo test --workspace --profile verify`, clippy
`-D warnings`, all `sta_edge/*` fixtures green or named; docs committed.

## Escalation rules (any step)

- Event counts explode (census.md thresholds) → stop, re-plan cap or
  representation.
- Scalar drift during steps 2–3 → event code is contaminating scalar
  state; bisect within the step.
- Residual after step 7 exceeds ~10% of baseline fields or concentrates
  in a *new* mechanism (not the named borrow-collapse / slew-reuse) →
  stop and report; do not re-pin a wrong answer.
- `latchscale` accuracy: if `EVENT_CAP` pruning loses accuracy there
  (cap-sensitivity comparison in `tests.md` shows moved endpoints),
  record numbers and either raise the cap within census bounds or name
  the residual — per spec.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `Cargo.toml`, `Cargo.lock`
- `docs/results.md`, `docs/e3-sta.md`, `docs/status.md`
- `tests/designs/sta_edge/latch_parasitic/` (possible pinned-reference
  addition per `tests.md` — `reference.json` itself never edited)
- `kurena/tasks/sta-borrow-event-prop/design/`

---

## Revision steps (R1 — post-review)

Steps 0–8 landed (commits `d23c086`, `ff583c1`, `ce2a6d2`; v0.17.4–
v0.17.5). The review rejected the card on two mediums plus lows —
`overview.md` "Review memo → revision items" maps each to a fix.
These steps are the remaining work, in commit order. Version bump
`0.17.5` → `0.17.6` rides R1.1 — the first functional (non-test)
code change; R1.2 is test-only and needs no bump of its own
(AGENTS.md §5).

### R1.1 — `merge_event` hard cap for `cap < 6`

- Truncate `keep` to `cap` entries in construction order after the
  keep-set + ranked fill (`api.md` §1 R1): the six field picks in
  `{arrival_max, arrival_min, dly_max, dly_min, slew_max,
  slew_min}` order, then ranked-fill entries.
- Update `merge_event`'s doc comment and the `EVENT_CAP` comment:
  unconditional six-extreme retention requires `cap >= 6`.
- Unit test `merge_event_cap_below_six` (`tests.md`): synthetic
  >6-event `(pin, pol)` set at `cap = 4` → exactly ≤4 survive per
  `pol`, the arrival-field extremes are retained, result is
  deterministic across insertion orders that share the ranking.

**Gate:** `cargo test --workspace --profile verify` + clippy green;
no fixture output moves (`EVENT_CAP = 8` path is unchanged — prove
it via the existing cap-retention test staying green).

### R1.2 — census instrumentation (class fix + `min_only` + capped timing)

Test-only changes; no STA output moves.

- `borrow_cone_census`: classify `latch-D` / `borrow-Q` / `other`
  (`borrow-Q` = `latch_borrow` dst pins); drop the mislabeled
  "borrow-src" class; print `borrow_d`/`latch_d` sanity counts
  (`census.md`).
- Add the `min_only` event counter (total + per class) — the
  reachability evidence for R1.3 (`census.md`, `mechanism.md` R1).
- Add `latch_borrow` (`latch_borrow.def` + `latch.sdc`) as a third
  census fixture (`census.md` §Measurements 3).
- Time a second `eval_sta` at `EVENT_CAP` and print `eval_ms`
  uncapped vs capped per fixture.
- Harvest `cargo test borrow_cone_census -- --nocapture`; paste the
  **complete** output into `docs/results.md` — every printed field,
  not a summary (review LOW: the v0.17.5 entry was condensed).

**Gate:** census tests green; `results.md` census block complete;
`min_only` verdict recorded (exercised vs defensive) — this verdict
gates R1.3.

### R1.3 — net-stage event shift ungated from `reached()`

- Hoist the driver-event shift above the `reached`/`slew_reached`
  split inside the `pin_driver` + `!clock_net` guard (~L3749–3776),
  gated on `borrow_cone[p]`; compute `is_port` once, share with the
  scalar branch; `events_changed` set when `events[drv]` is
  non-empty (`api.md` §4 R1, `mechanism.md` R1).
- Scalar `sink_state_with_wire`/`slew_sink` branches byte-identical.
- Borrow arm unchanged — the `arrival_max <= open - unc_e` gate
  already skips min-only events (`mechanism.md` R1).

**Gate:** workspace tests + clippy green; every report bit-identical
on fixtures whose census `min_only` count is zero. If R1.2 measured
`min_only > 0` on a fixture, that fixture's endpoint deltas are
expected — record them in `docs/results.md` and investigate movers
before proceeding; a mover that isn't explainable by the min-corner
propagation is a bug, not a residual.

### R1.4 — docs: `status.md` E3 row + follow-up naming

- `docs/status.md`: E3 row gains the `sta-borrow-event-prop` clause —
  per-launch `ArrivalEvent` state on the borrow cone (v0.17.4–
  v0.17.6), `u_la3/D` symptom fixed, strict tests are `*_pinned`
  twins with the residual named; Last-updated chain head becomes the
  v0.17.6 entry, current head demoted to `Previous:` (`docs.md`).
- `docs/results.md` revision block: itemized R1 resolutions with
  numbers; the remaining strict-field residual explicitly named as
  **follow-up, not this ticket's scope** — min/hold-side launch
  pairing (`par_min`/`dom_min` fallback picks a different launch
  than OpenSTA per-path scoring) and the pre-existing SPEF
  gated-clock slew divergence (review ruling).
- `docs/e3-sta.md`: touch only if R1 changed recorded behavior.

**Gate:** `cargo test --workspace --profile verify`, clippy
`-D warnings`, all `sta_edge/*` fixtures green or named-pinned;
docs committed.
