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
