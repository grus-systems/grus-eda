# sta-spef-strict — steps

Ordered, committable units. Ordering constraints are load-bearing:
the probe precedes every pairing fix; the pulse-row fix is
independent and lands first because it is fully determined.

## Step 0 — branch + baseline

- `git status` clean on `kurena/sta-spef-strict`.
- Baseline: `cargo test --workspace --profile verify` + clippy
  `-D warnings` green; record `latch_parasitic` pinned-test status
  (19 zero-wire / 98 SPEF residual fields) from `PINNED.md` /
  `docs/results.md` — do not re-derive.

**Gate:** baseline green.

## Step 1 — Step-1 probe (temporary instrumentation, uncommitted)

- Add the `GRUS_STA_DEBUG`/`#[cfg(test)]` dumps per `api.md` §0.
- Harvest: per-event fields + `score_view` picks at `u_lb3/D`,
  `u_la0/D`, `u_la2/D`, `u_lc4/D`, `u_fa0/D`; `clock_parity`/`c0`
  at the `GATE_N` pins; `clock_state`/`unified_slew` at the ICG and
  gated-clock pins, both modes.
- Record the full dump tables in `docs/results.md` (measurements
  are committed; the instrumentation is reverted before commit).
- **Decision point**: name the winning mechanism per workstream A
  and localize C per `probe.md` §C. If A's dump contradicts every
  candidate, extend the probe (e.g. dump `eval_seed_state` scalar
  merge at the same pins) before designing further.

**Gate:** probe tables recorded; mechanism choice written into
`docs/results.md` entry.

## Step 2 — Workstream B: sequential gate on `min_pulse_width`

- `api.md` §1 edit; count moved `recognized_check_arcs`.
- Version bump rides this commit (first functional change).

**Gate:** `pulse_width` rows = 21 both modes on `latch_parasitic`;
no row-count change on any other fixture (census `pulse_row_count`
or golden `pulse_width` arrays on `sta_edge/*` and design STA
goldens); workspace tests + clippy green.

## Step 3 — Workstream C: gated-clock propagated state

- Fix per Step-1 localization (`api.md` §3).
- Re-dump `clock_state`/`unified_slew` at probe pins; iterate until
  arrivals/slews match the OpenSTA vertex table within the same
  tolerance the golden comparator applies.

**Gate:** `pulse_width` `required_ns`/`actual_ns` on `gclk_net`
pins within `Tol::STRICT` of `reference.json` (both modes);
`u_la0/D.min_req`/`min_slack` SPEF residual resolved or re-attributed
with evidence; `hold_violations` = 0 both modes if the arrival fix
covers it.

## Step 4 — Workstream A: launch pairing

- Implement the probe-selected fix (`api.md` §2a or §2b).
- If `par_min = 3`: land min-side only first, measure, then decide
  on `par_max`.

**Gate:** `u_lb3/D.min` (and every other moved endpoint) matches
`reference.json` within `Tol::STRICT` or the residual is re-named
with a *different* root cause; full `sta_edge/*` + census + design
golden diff clean.

## Step 5 — residual accounting + re-pin

- Re-run `test_sta_edge_latch_parasitic_{zero_wire,spef}_pinned`.
- Whatever fields still diverge: regenerate
  `reference.pinned.json` via `generate_pinned.sh` (never hand-edit),
  update `PINNED.md` lineage, and root-cause every remaining field
  in `docs/results.md`.
- If residual hits zero on a mode, the `*_pinned` twin for that
  mode can compare against `reference.json` directly (or stay
  pinned — implementer's call, recorded).

**Gate:** pinned tests green; `docs/results.md` has before/after
field counts (baseline 19/98) and per-field root causes;
`cargo test --workspace --profile verify` + clippy green.

## Step 6 — docs

- `docs/results.md` final entry (counts, deltas, wall time, probe
  tables, root causes).
- `docs/e3-sta.md` latch/borrow paragraph updated to current
  mechanism.
- `docs/status.md` E3 row + Last-updated chain.

**Gate:** docs committed; verify green.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `Cargo.toml`, `Cargo.lock`
- `docs/results.md`, `docs/e3-sta.md`, `docs/status.md`
- `tests/designs/sta_edge/latch_parasitic/latch_parasitic.reference.pinned.json`, `PINNED.md` (re-pin only)
- `kurena/tasks/sta-spef-strict/design/`
