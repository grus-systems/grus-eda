# Steps

Ordered implementation for the implement stage. Verification for the
whole ticket is `cargo test --workspace --profile verify` + clippy
`-D warnings` (no Rust changes expected; the gate still runs).

## 1. `emit_reader_probe.py` — transform + probe + counts

- Add `SDC_1NS`, `TRANSFORM_CAPTURE`, `MINPERIOD_*` path constants,
  `MP_TOL_NS`/caps, `RE_MIN_PERIOD` (counts keys
  `min_period_checks`/`min_period_violating`).
- `run_transform_sdc()` per `harness.md` (regex count==1 guard,
  provenance capture, loud failure). Wire into `cmd_probes` top and
  expose `transform-sdc` subcommand (exit 0/1).
- `probe_table()`: `"--paths","100"` on `base_sta`; new
  `sta_min_period_1ns` spec with `requires_sdc_1ns` and its own
  `--sdc`/`--json` (no `--strict`, no `--paths`). `cmd_probes`
  honors `requires_sdc_1ns` → `ran:false` record when absent.
- `sta_fields_from_json` + flattened `sta` block: add
  `min_period_checks` count.

## 2. `emit_reader_probe.py` — census `min_period` section

- `build_min_period(probes, artifacts)` per `census.md`: normal-run
  stats/distributions/representative rows (sort `slack_ns,pin`,
  cap 20), skip accounting (is_clean-relevant fields +
  `skipped_endpoints_by_kind`), endpoint accounting arithmetic,
  strict summary, transform capture, enumerating-run summary,
  independence overlaps (endpoint∩min-period pins, histogram sum vs
  `endpoints`, critical-path endpoint overlap), reference block,
  comparison.
- `parse_min_period_report()` + write `min_period_reference.json`
  during census; `parse_status` recorded.
- `build_min_period_comparison()` per `reference.md`: pin-set diff
  first, field mapping `period_ns→actual_ns`,
  `min_period_ns→required_ns`, `slack_ns→slack_ns`, tolerance
  `1e-6` ns absolute, sign checks, MET findings, top-20
  divergences, `possible`/`blocker` classification.
- `"ticket"` → `"pdk-gf180-min-period-recheck"`. Everything else in
  `cmd_census` unchanged.

## 3. `reader_probe.sh`

- Header/phase comment update (usage unchanged).
- Both stale-capture `rm -f` lists (host re-exec block + container
  `phase_ref` body): add the eight new `min_period_*` /
  `openroad_minperiod.*` filenames listed in `harness.md`.
- Container `phase_ref`: after the unchanged endpoint block, add the
  min-period leg — `python3 "${EMIT}" transform-sdc`, existence
  check (`min_period_skipped.txt` + return 0 on miss), heredoc
  `dump_min_period_ref.tcl`, `openroad_minperiod.*` captures.

## 4. Run it for real

```
bash tests/designs/gf180mcu/reader_probe.sh all
```

Expected on this host: `artifacts` → `reused` (all 7 pinned inputs
present and matching — verified at planning); `probes` → 11 probes;
`ref` → endpoint reference + min-period leg; `census` →
`reader_probe_census.json` with the `min_period` block.

If docker/colima or the toolchain is unavailable, the harness must
still emit a census with `ran:false`/`possible:false` fields —
degrade, don't abort (existing convention).

## 5. Review the census before committing

- `min_period.sdc_transform.status == "ok"`, `replacements == 1`.
- `min_period.normal_run.rows` vs `skipped.total_endpoints`
  arithmetic is self-consistent; `unsupported_arcs`/`min_period_
  unsupported` recorded as measured (empty or not — data either way).
- `min_period.strict.exit_code` and `first_error` recorded.
- `min_period.comparison.possible` reflects reality; a `false` has a
  classified `blocker`, never an implied pass.
- `comparison` (ordinary endpoints) shows endpoint-set/report/field
  stats; compare against the pre-change numbers in
  `pdk-gf180-reader-probe/design/census.md` and state any regression
  as a finding in the narrative — do not tune anything to hide it.
- `independence` overlaps are 0 (or the JSON says otherwise — record
  it).

## 6. Docs + commit split

Logical units (Conventional Commits, English, agent trailer),
suggested:

1. `test:` `emit_reader_probe.py` + `reader_probe.sh` harness
   changes (transform, probe, ref leg, census section).
2. `test:` `reader_probe_census.json` + `design/census.md` measured
   appendix + `docs/results/2026-12.md` entry (after the real run).
3. `docs:` `tests/designs/README.md` gf180mcu entry — add
   `pdk-gf180-min-period-recheck` to the measurement-only ticket
   list and a one-clause cross-reference; nothing more.

`design/census.md` measured appendix mirrors the reader-probe
precedent: what ran, headline numbers per pre-registered question
(Q1–Q6), the 1 ns row-set outcome, MET findings, strict outcome,
endpoint regression statement, runtimes, explicit not-run list.
Fill from the emitted census — never hand-write numbers.

`docs/results/2026-12.md` entry must state exactly: what ran
(phases/probes incl. runtimes), row counts (normal + 1 ns, ours and
reference), comparison outcomes (endpoint-set, report-level,
per-field maxima, 1 ns row-set diffs/signs/MET findings), strict
outcome, and what was not run. `docs/results.md` is **not** touched
(spec Files boundary — noted in `overview.md`).

## Files

- `tests/designs/gf180mcu/reader_probe.sh` — orchestration only
- `tests/designs/gf180mcu/emit_reader_probe.py` — transform, probe,
  parser, census section
- `tests/designs/gf180mcu/reader_probe_census.json` — regenerated
  committed census
- `tests/designs/gf180mcu/runs/` — gitignored outputs (transformed
  SDC, probe logs/JSONs, ref captures, parsed reference JSON)
- `tests/designs/README.md` — one-clause cross-reference only
- `docs/results/2026-12.md` — dated verification entry
- `kurena/tasks/pdk-gf180-min-period-recheck/design/` — these
  design docs
