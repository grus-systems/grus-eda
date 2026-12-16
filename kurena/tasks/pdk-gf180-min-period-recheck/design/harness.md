# Harness — `reader_probe.sh` + `emit_reader_probe.py` changes

Both files already exist and are extended, not replaced. All new
outputs stay under gitignored `tests/designs/gf180mcu/runs/`; the only
committed result remains `reader_probe_census.json`.

## `emit_reader_probe.py`

### New constants

- `SDC_1NS = RP / "sdc" / "gcd.1ns.sdc"` — transformed scratch SDC.
- `TRANSFORM_CAPTURE = RP / "sdc-transform.json"` — provenance record.
- `MINPERIOD_TXT = REF_DIR / "min_period_violators.txt"` — raw
  `report_check_types` output.
- `MINPERIOD_REF_JSON = REF_DIR / "min_period_reference.json"` —
  parsed reference rows (written by the census emitter).
- `MP_TOL_NS = 1e-6`, `MP_REPRESENTATIVE = 20`, `MP_DIVERGENCES = 20`.
- `RE_MIN_PERIOD = re.compile(r"min-period checks: (\d+) \((\d+) violating\)")`
  — parsed in `extract_counts` into `counts["min_period_checks"]` /
  `counts["min_period_violating"]`, mirroring `RE_PULSE`.

### `transform-sdc` subcommand (new)

`run_transform_sdc() -> dict` writes `TRANSFORM_CAPTURE` and is invoked:

- at the top of `cmd_probes` (host) — before the probe loop, so
  `sta_min_period_1ns` sees a fresh file;
- by `reader_probe.sh ref` inside the container — `python3` is
  confirmed present in the pinned image (`probe.sh` already runs
  `emit_census.py` there);
- directly as `emit_reader_probe.py transform-sdc` (exit 0 on `ok`,
  1 on `failed`) for shell use.

Transform rule (single source of truth is the pinned file, not a
hardcoded line number):

1. Read `SDC` (`runs/probe/final/sdc/gcd.sdc`). Missing →
   `status:"failed"`, `error:"source SDC missing"`.
2. Find all matches of
   `(?m)^[ \t]*create_clock[^\n]*?-period[ \t]+5\.0000\b` — must be
   **exactly one**. Zero matches → `failed` (`"zero create_clock
   5.0000 period matches — SDC shape changed"`); more than one →
   `failed` (`"N matches — ambiguous"`). Each failure is loud: the
   capture records it, no transformed file is written, and callers
   continue so unrelated probes still run.
3. Replace only the `5.0000` token with `1.0000` on that line;
   everything else byte-identical. Write `SDC_1NS` (parents created).
4. Capture: `{status, source_path, source_sha256, transformed_path,
   transformed_sha256, replacements: 1, period_from: "5.0000",
   period_to: "1.0000", error}` — paths repo-relative via
   `rel_design`/`logical_path` conventions. `sha256_file` reused.

The transform is deterministic: same source bytes → same output;
re-running rewrites identical content (timestamps live only in the
capture's caller context, never claimed as evidence).

### `probe_table()` additions/changes

- `base_sta` gains `"--paths", "100"` — worst-100 path traces per
  corner. Rationale: `critical_paths` is `skip_serializing_if =
  Vec::is_empty` and `--paths` defaults to 0, so without the flag the
  measured JSON contains no critical-path evidence at all. 100 ≥ the
  53-endpoint design size, so every endpoint's worst trace per corner
  is emitted (bounded; recorded counts verify coverage). This changes
  the two existing zero-wire probes' argv — recorded in the census —
  and adds negligible runtime. Path traces do not alter any compared
  number.
- New probe `sta_min_period_1ns`:
  `sta --lib $LIB --tlef $TLEF --lef $LEF --def $DEF --sdc $SDC_1NS
  --parasitics none --json runs/reader-probe/probes/sta_min_period_1ns.sta.json`
  — **no `--strict`, no `--paths`** (enumeration only; its ordinary
  endpoint slacks are explicitly not a regression baseline). New spec
  field `"requires_sdc_1ns": True`; `cmd_probes` records
  `{ran:false, reason:"transformed SDC absent"}` when the file is
  missing instead of running. No `gate_on` — it is independent of the
  base STA run.
- `sta_fields_from_json` gains `"min_period_checks": len(...)` next
  to `pulse_width_checks`, and the flattened `sta` census block gains
  the same count. `critical_paths` count was already extracted.

### `cmd_census` additions

- `"ticket"` → `"pdk-gf180-min-period-recheck"`.
- `probes`/`probes_out`/`first_blocking_class` logic unchanged —
  `sta_min_period_1ns` flows through `probe_table()` automatically
  and is ignored by the hardcoded blocking-class probe list (it is a
  measurement leg, not a pipeline stage).
- New top-level `"min_period"` block built by `build_min_period(...)`
  (schema in `census.md`), sourcing:
  - normal-run rows from `probes["sta_zero_wire"].sta_report`
    (`min_period_checks`, `skipped`, `endpoints`, `slack_histogram`);
  - strict outcome from `probes["sta_zero_wire_strict"]`;
  - enumerating run from `probes["sta_min_period_1ns"].sta_report`;
  - transform capture `sdc-transform.json`;
  - reference leg captures under `ref/` (see `reference.md`);
  - independence overlaps computed from the same JSONs.
- `parse_min_period_report()` + `write_min_period_reference()`:
  during census, parse `ref/min_period_violators.txt` into rows and
  write `ref/min_period_reference.json` (gitignored) so the parsed
  artifact exists even when only `census` is re-run. Parse is
  host-side, single-site; the raw text stays the authoritative
  capture.

## `reader_probe.sh`

- Header comment: extend the phase description with the two added
  legs (transformed-SDC probes + min-period reference). Usage string
  unchanged (`all|artifacts|probes|ref|census` — transform is not a
  separate phase).
- `phase_probes`: `python3 "${EMIT}" probes` already runs
  `transform-sdc` internally; no script change needed beyond the
  comment. Build-failure path unchanged (all probes record
  `ran:false`, including the new one).
- Host-side `ref` re-exec block (stale-invalidation `rm -f` list):
  add `min_period_violators.txt`, `min_period_reference.json`,
  `dump_min_period_ref.tcl`, `openroad_minperiod.exit`,
  `openroad_minperiod.runtime_s`, `openroad_minperiod.log`,
  `openroad_minperiod.command`, `min_period_skipped.txt` — a failed
  handoff must not leave a stale min-period capture looking current.
- Container `phase_ref` body:
  1. Same extended `rm -f` list at the top.
  2. Existing endpoint-reference block **unchanged** (same Tcl, same
     `openroad.*` captures, same `skipped.txt` behavior).
  3. New min-period leg, after the endpoint block (a failure here
     must not erase the endpoint reference):
     - `sdc_1ns="${SCRIPT_DIR}/runs/reader-probe/sdc/gcd.1ns.sdc"`;
       run `python3 "${EMIT}" transform-sdc` first (idempotent), then
       re-check existence. Missing → write
       `ref/min_period_skipped.txt` (`skipped: transformed SDC
       unavailable — see runs/reader-probe/sdc-transform.json`) and
       return 0; the endpoint reference stands.
     - Write `ref/dump_min_period_ref.tcl` (heredoc `<<'EOF'`, same
       style as `dump_sta_ref.tcl`): `read_liberty`/`read_lef`×2/
       `read_def` identical inputs, `read_sdc "<sdc_1ns>"`, then
       `report_check_types -min_period -violators -digits 6 >
       "<ref_dir>/min_period_violators.txt"`. Separate OpenROAD
       process is required — `read_sdc` accumulates, so the
       transformed SDC cannot share the endpoint run's session.
     - Run `openroad -no_init -no_splash <tcl>` capturing
       `openroad_minperiod.{command,exit,runtime_s,log}` with the
       same conventions as `openroad.*`.
  4. `openroad -version` reuse: the existing `openroad.version.txt`
     covers the image; no second capture needed.
- `phase_census` unchanged.

## What deliberately does not change

- `probe.sh`, `emit_census.py`, `census.json` — untouched (the
  scoping census remains the hash oracle; `probe.sh census` is still
  never invoked by this harness).
- The endpoint-reference Tcl, its JSON schema, and the whole
  `comparison`/`first_blocking_class` machinery — the ordinary
  endpoint comparison is rerun verbatim so any regression vs the
  pre-change census is visible, not masked.
- No new committed files under `tests/designs/gf180mcu/` beyond the
  three listed; the transformed SDC, Tcl, logs, and JSONs are all
  gitignored `runs/` content.
