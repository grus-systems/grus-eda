# sta-launch-pairing — probe

The probe names the firing mechanism **with evidence** before any
fix lands (acceptance §1–2). Two halves: our-side event dumps
(temporary, uncommitted) and OpenSTA-side path/vertex tables
(scratch Tcl in the LibreLane container). Prior transcripts to
extend, not regenerate blindly: `probe_borrow.tcl`/`.txt`
(zero-wire max paths + vertex arrivals) and `probe_checks.txt`
(`report_checks -format full` excerpts) under
`tests/designs/sta_edge/latch_parasitic/`.

## A. Our side — temporary instrumentation

All instrumentation is **uncommitted** and removed before the fix
commits (or kept behind an env gate that is itself removed — pick
one, record which). Recommended shape: a `#[cfg(test)]` test in
`analysis.rs`'s test module plus env-gated `eprintln!` inside
`collect_endpoints`' scoring loop, gated on
`GRUS_STA_PROBE=<comma-separated pin names>`.

### A.1 Endpoint event census + fields

At every diverging endpoint — `u_lb3/D`, `u_lb1/D`, `u_lc4/D`,
`u_la2/D` (cone) and `u_fa0/D`, `u_fa1/D`, `u_fb0/D` (scalar) —
plus upstream latch-`Q` pins `u_lb2/Q`, `u_lb3/Q`, `u_lc3/Q`,
`u_lc4/Q`, `u_la2/Q`:

- per `ArrivalEvent`: decoded origin (port name via
  `port_seeds[i].pin → cx.pin_name`; launch/latch seed → `Q` pin
  name), `pol`, `arrival_min/max`, `dly_min/max`, `slew_min/max`,
  `par_min/max`, `crpr_min/max`, `dom_min/max`;
- the `(d, g)` candidate table `score_view` actually iterates:
  per `(event, pol, d, g)` print `(arr, req, slack)` for the min
  side and every `eval_setup` pick for the max side; print
  `min_pick`, `max_pick`, and which event/origin wins
  `cands.min[pol]`/`cands.max[pol]`;
- scalar `CornerView` fields at the same pins for the off-cone
  endpoints (`arrival_min/max`, `par_*`, `dom_*`, `crpr_*`,
  `slew_*`).

Instrumentation points: inside `collect_endpoints`' per-check
event loop (~L8690–8773) and inside `score_view`/`eval_setup`'s
`(d,g)` loops (~L8510–8660) — print only when the check pin is in
the env set.

### A.2 Parity / domain facts per check

For each diverging check print: `check.edge`, `c0 =
edge_parity(clk_pin, edge)` **and** the raw
`clock_parity[clk_pin][edge]` (distinguishes walk value from
`unwrap_or(edge)` fallback), `clock_domain[clk_pin]`, the
endpoint's `cap` row, and each event's `dom_*` bits decoded to
domain rows. This is the mechanism-1 falsification: if
`c0(u_la0/GATE_N) == c0(u_lb3/GATE_N)`, the `par_min = 0` realign
cannot explain the `u_lb3/D.min` residual alone.

### A.3 Borrow-arm launch census

At every `latch_borrow` arc (the borrow arm ~L3940–4038), per
`(latch, D-pin event)`: `e.arrival_max`, `open`, `close`,
`unc_e`, `setup_e`, `k_e`, computed launch `arr_e`, emitted or
skipped (which `continue` fired). Compare the emitted launch set
against OpenSTA's `Q`-pin vertex arrivals (§B.3) — extra launches
explain slack-0 saturated rows; missing launches explain late or
absent downstream paths.

### A.4 Baseline residual recount

Re-derive the "19/19" number the pinned tests hide: a temporary
`#[test]` running `assert_sta_edge_reference`-equivalent
comparison against `latch_parasitic.reference.json` with
`Tol::STRICT`, collecting the field-mismatch list (the pinned
twin only proves we match *ourselves*). `catch_unwind` around the
assert or replicate its field walk — either is fine, record which.
Re-run after each candidate fix; this is the acceptance metric.

## B. OpenSTA side — container measurements

Reuse `generate_ref.sh`'s container invocation pattern
(`mise exec docker-cli@latest colima@latest lima@latest --
… sta`). Scratch `.tcl` files stay under the fixture dir per the
`probe_*.tcl`/`probe_*.txt` convention; commit transcripts only if
they document a kept finding.

### B.1 Min-side paths (the named residual)

`find_timing_paths -path_delay min -endpoint_path_count 8`
through `report_checks`/`-format full` at `u_lb3/D`, `u_lb1/D`,
`u_lc4/D`, `u_la2/D` — zero-wire **and** spef (`read_spef` after
the DEF, matching `probe_borrow.tcl`'s spef section pattern).
Capture per path: startpoint, transition, `arrival`,
`required_time`, `slack`, `clock_skew`, `time_given_to_startpoint`,
CRPR. The `en`-origin min path at `u_lb3/D` (arr 1.135458 /
req 0.613834 / skew −0.725281) is the reference row.

### B.2 Max-side paths

`-path_delay max` at the same endpoints **plus** `u_fa0/D`,
`u_fa1/D`, `u_fb0/D` — spef mode (zero-wire max tables already
exist in `probe_borrow.txt`; regenerate only if fields needed
are missing). Goal: enumerate the `(startpoint, transition)`
paths OpenSTA scores at each diverging endpoint so §A.1's event
set can be diffed 1:1 — which origins OpenSTA carries that we
drop, and which we carry that it doesn't.

### B.3 Vertex-level arrivals

`report_checks`/vertex arrival dumps at `u_lb2/Q`, `u_lb3/Q`,
`u_lc3/Q`, `u_lc4/Q`, `u_la2/Q` in both modes — the borrow-launch
ground truth for §A.3. `probe_borrow.tcl` §1 already does this
for zero-wire; add the spef variant.

### B.4 `report_dcalc` spot checks (only if §A names a cell delay)

If the dump isolates a divergent `arrival_*` to a specific cell
arc, `report_dcalc` on that instance/pin gives OpenSTA's arc delay
components (cell vs wire vs derate) — the `sta-spef-strict`
precedent for measurement-only use.

## C. Decision rules → mechanism attribution

Record per residual *family* (min-side vs max-side may differ):

| Observation | Attribution | Next |
|---|---|---|
| `c0` differs per clock pin AND `en` present with correct fields | mechanism 1 parity | `par_min = 3` fix per `api.md` §A |
| `c0` identical; `en` present, one field diverges | mechanism 2 field | fix at the dump-named producing site |
| `c0` identical; `en` absent at `u_lb3/D` (present upstream) | mechanism 3 propagation | fix at the named gate |
| Borrow census: our launch set ⊋ OpenSTA's at a `Q` pin | mechanism 3 admission | borrow window/`continue` rule |
| Borrow census: our launch set ⊊ OpenSTA's | mechanism 3 missing | same |
| Borrow launch values differ (same set) | mechanism 2 field | `k_e`/`open`/`setup_e`/slew source |
| Off-cone scalar endpoints diverge with correct event table upstream | mechanism 2 scalar | scalar borrow merge fields |

Every attribution gets a `docs/results.md` entry: the dump tables,
the OpenSTA tables, the named field/gate, and the predicted fix —
*before* the fix commit.

## D. What the probe must NOT do

- No OpenSTA source reads (GPL — output only).
- No golden edits; `reference*.json` untouched.
- No permanent `GRUS_STA_DEBUG`-style flags shipped — instrumentation
  is temporary by design.
- No fix commit before the mechanism is named with evidence —
  "try `par_min = 3` and see" is not a probe.

## Files

- `tests/designs/sta_edge/latch_parasitic/` (read-only inputs +
  `probe_*.tcl`/`probe_*.txt` transcripts; `generate_pinned.sh`
  re-pin only after fixes land)
- `crates/grus-eda-core/src/sta/analysis.rs` (temporary probe only,
  Step 1; not committed)
- `docs/results.md` (harvested tables)
- `kurena/tasks/sta-launch-pairing/design/`
