# sta-min-period-reference — overview

Measurement-only fixture for Liberty `minimum_period` semantics.
Prerequisite evidence for a later production STA ticket; **no production
Rust, no `Cargo.toml`/`Cargo.lock`, no support claims**.

## Why

The public gf180mcuD reader probe (`pdk-gf180-reader-probe`,
`reader_probe_census.json`) measured clean ordinary readers and
zero-wire endpoint agreement, but `grus-eda sta --strict` exits 1:
`unsupported_arcs["Other"] = 70` of 2,060 arcs. Public-input inspection
attributes those to `timing_type : minimum_period` — two conditional
scalar arcs on each of the 35 flip-flop instances in the generated gcd
DEF (`gf180mcu_fd_sc_mcu7t5v0__tt_025C_5v00.lib`: `pin(CLKN)` carries
`min_period : <v>;` plus two `timing()` blocks with
`timing_type : minimum_period`, `related_pin : "CLKN"`,
`sdf_cond`-qualified `when : "D"`/`"!D"`, `fall_constraint(scalar)` only).

The sky130hd library used by the existing STA suite has **zero**
`minimum_period` arcs, so the semantics are outside regression
coverage. This ticket builds a committed OpenSTA reference fixture on
public sky130hd cells so a later ticket can implement against measured
behavior.

## Approach

1. Committed hand-written DEF `tests/designs/sta_edge/min_period/min_period.def`
   — one `dfxtp_1` (positive edge), one `dfrtn_1` (negative edge), one
   `dlxtn_1` (latch, third patch lane for the ordering discriminator),
   one `clkbuf_2` in the clock path, one `buf_2` on the data path.
2. Committed structural patcher `patch_min_period.py` (python3,
   stdlib-only, runs inside the pinned container): brace-matched
   cell/pin lookup in the host's unmodified
   `sky130_fd_sc_hd__tt_025C_1v80.lib`, inserts synthetic
   `min_period` pin attributes and `timing_type : "minimum_period"`
   arcs, writes patched copies only to a `mktemp` scratch dir. Fails
   loudly on missing cells/pins/insertion points; no line numbers.
3. Committed `generate_ref.sh` (same self-containerizing convention as
   `min_pulse_width`/`check_arcs`): per patch variant × SDC scenario,
   one `openroad` process runs `report_check_types -min_period
   -violators -digits 6` (full violated row set) and the no-flag form
   (worst row), parses the table text into
   `min_period.reference.json`. Every committed value comes from
   container output; nothing hand-written or rounded.
4. `kurena/tasks/sta-min-period-reference/design/census.md` records
   each goal hypothesis as confirmed / refuted / not measured, citing
   scenario + variant + row values.

## Exploratory findings (planning-time, scratch, UNCOMMITTED)

A scratch probe patched the same lib on the host and ran OpenSTA
3.0.16 inside `ghcr.io/librelane/librelane:3.0.16` against
`min_pulse_width/mpw.def`. Full data in `probe.md`. Headline:

- `report_check_types -min_period -violators` prints **only VIOLATED
  rows**; the no-flag form prints **only the worst-slack row**. There is
  no flag enumerating MET rows — the visibility limitation the spec
  anticipated.
- A scalar `rise_constraint` on a `minimum_period` arc produces a row
  and beats the pin-level `min_period` attribute **regardless of
  magnitude** (arc 0.5 beat attr 0.7).
- `fall_constraint`-only arcs appear inert for `minimum_period`: with
  no pin attribute they produce no row; with an attribute the attr
  value is reported, not the fall value.
- An arc carrying both `rise_constraint` and `fall_constraint` reports
  the **rise** table.
- Duplicate-arc selection is **not** "later arc wins": grouping by the
  `when` expression text, first arc per group, last group in library
  order supplies the value; unconditional duplicates → first arc.
- The `Period` column equals the SDC clock period and is unchanged by
  `set_clock_uncertainty` or `set_propagated_clock` through real
  clock-cell delay; `Slack = Period − MinPeriod` exactly.

These are hypotheses to confirm, not evidence — the committed fixture
re-measures everything. Where the committed run disagrees, the
committed numbers win and `census.md` says so.

## Non-goals (spec boundary)

- Production Rust changes, Liberty parser changes, cache-version
  changes, evaluation of `minimum_period` in grus-eda.
- gf180mcuD rechecks against the implementation; multi-PDK work.
- Scan-flip-flop/latch-specific coverage beyond what the fixture
  naturally provides; non-scalar constraint tables; generated clocks;
  `when` logic-state evaluation; multi-clock min-period.
- Committing any PDK data or patched library content.
- `README.md`/`docs/status.md` support claims.

## Files

- `tests/designs/sta_edge/min_period/` — fixture (DEF, SDCs,
  `patch_min_period.py`, `generate_ref.sh`,
  `min_period.reference.json`, `README.md`)
- `tests/designs/README.md` — sta_edge provenance line
- `docs/results/2026-12.md` — monthly results-shard entry
- `kurena/tasks/sta-min-period-reference/design/` — these docs
