# measurement — captures, joins, and cmp-clean protocol

Every number lands in `docs/results.md` and
`design/run-record.md`. Nothing is hand-derived: counts come from the
emitted JSON/logs, joins from `antenna_decompose.py` self-checks.

## 1. Emit leg (only if ours DEF absent)

From `tests/designs/picorv32/runs/drt-ours/picorv32.drt.ours.log` and
the driver log:

- `OURS-SHA <sha256>` + DEF byte size; sha256_16 must equal
  `cc96fe38a035446d` (the committed reference's
  `input_def_sha_prefix`) or the run stops.
- `guided=` census verbatim (`routed`, `unrouted`, `projected`,
  `collisions`, `iterations`, `route_ms`, `notch_fills`, residual
  counters).
- `self_drc_verdict` / findings total (tolerance 4 on picorv32).
- Wall clock vs `route_ms`; whether legs overlapped.
- Verify arm: `OURS-DETERMINISTIC` only if `--verify` was run;
  otherwise record determinism evidence (gcd byte-compare test,
  serial/parallel identity tests, v0.12.9 record) and say `--verify`
  did not run.

## 2. `grus-eda drc` legs

Per DEF (`picorv32.drt.ours.routed.def`, `picorv32.routed.def`):

- stdout `antenna <design>: N net violations, M pin violations`.
- JSON `antenna.violating_nets` / `violating_pins` — must equal
  stdout.
- `antenna: unavailable` + `antenna_error` → refusal, record it.
- `runtime_ms.{load,assemble,check,antenna}` per run.
- Run twice (`*.run1`, `*.run2`).

OpenROAD `check_antennas -verbose` legs (container, `antenna_probe.sh`):
`antenna.{ours,or.def}.run{1,2}.log` under `runs/drt-antenna-attrib/`;
record `DRC-ANT-RESULT code/result`, wall time, and the DEF sha256_16
each transcript read. Run twice per DEF for cmp-clean.

### cmp-clean protocol

`grus-eda drc --json` embeds `runtime_ms`, so byte-`cmp` of the whole
JSON is *not* expected to be clean. The probe-leg contract is:

- stdout logs: strip lines matching `runtime`/`ms=` timing fields, then
  `cmp` — must be identical.
- JSON: compare the `antenna` object and `rules[]` summaries after
  deleting `runtime_ms` (and any other wall-clock field); `cmp` on the
  canonicalized JSON must be identical.
- `antenna_decompose.py` stdout + `--out` JSON sidecar: `cmp` clean
  (the tool has no wall-clock fields).
- OpenROAD `check_antennas -verbose` transcripts: `cmp` clean except
  elapsed-time banners if the image prints them; filter those lines
  and record the filter.

If a tool cannot produce a deterministic surface, record *why* and
compare the deterministic subset — "where the tool permits" per
acceptance.

## 3. Per-net join (the correctness anchor)

For each DEF, join `grus-eda drc` `antenna.nets[]` against the same
DEF's committed `antenna_per_net` (ours:
`picorv32.drt.ours.reference.json` `openroad.antenna_per_net`; OpenROAD
route: `picorv32.drc.reference.json` `antenna_per_net`):

- key = Tcl-unescaped net name;
- value = (sorted `inst/pin` labels without ` (master)`, sorted
  violated layer names);
- expected exact: ours 119/119, OpenROAD route 19/19 (method proven by
  `picorv32_per_net_matches_reference`).

For Phase B this join is the gate: it must stay exact on the
regenerated DEF, per-net, not just totals.

## 4. Decomposition outputs

`antenna_decompose.py` emits T1–T8 per `decomposition.md`; the
`--report` text is what gets transcribed into `docs/results.md`.
Required headline rows:

- ours vs OpenROAD: violating nets/pins/cells;
- T1 `pin_access`/`low_route`/`upper_route`/`cut` cell+net shares;
- T2 severity + `max_actual` bins + top-10 `max_excess`/`max_actual`
  shares;
- T3 partial (`par`/`psr`) vs cumulative (`car`/`csr`) split;
- T4 net-class table;
- T5 violating-net wire/via totals + `wl_on_violated_layers` share;
- T6 guide-layer shares (ours only);
- T7 diode census + `diode_coverage_share` + explicit
  OpenROAD-inserts/ours-never answer;
- verdict line from `decision.md` §1.

## 5. Docs updates

- `docs/results.md` — dated entry: date, design, ours vs OpenROAD
  numbers, decomposition shares, runtimes, verdict.
- `docs/e7-drc.md` §20 — replace "named not fixed" with the
  attribution outcome and pointer to the decomposition table.
- `docs/status.md` — E7 row + Last-updated prepend.
- `design/run-record.md` — commands, wall times, sha256s, verify arms,
  verdict, Phase-B decision, anything skipped and why.

## 6. Not measured here

- No `generate_ref.sh` / `generate_drc_ref.sh` golden regeneration.
- No Magic `drc(full)` rerun unless a Phase-B fix changes emitted
  geometry enough to require it (then `check_drt_ours.sh` legs apply).
- No antenna repair or router change in Phase A.
- No hand-written counts: every table cell traces to a JSON/log/DEF.

## Files

- `docs/results.md` — dated attribution entry
- `docs/e7-drc.md` — §20 residual update
- `docs/status.md` — E7 row + Last-updated
- `kurena/tasks/drt-antenna-attrib/design/run-record.md` — run record
- `tests/designs/*/runs/` — gitignored raw probe outputs
- `tests/designs/antenna_decompose.py` — table generator
- `tests/designs/antenna_probe.sh` — OpenROAD verbose probe
