# Census — `drt_probe_census.json`

`emit_drt_probe.py census` writes the single committed artifact
`tests/designs/gf180mcu/drt_probe_census.json` — compact JSON
(same style as the other three probe censuses: `generated_at`,
`design`, `pdk`, `environment`, `inputs`, `artifacts`,
`variants`, `comparison`, `first_blocking_class`, `not_run`,
`warnings`). The emitter never crashes on absent probe output:
missing evidence degrades to `null`/`ran:false`/empty lists.
Routed DEFs, logs, reports, and guides never enter the census —
only metrics, hashes, counts, and ≤20 short excerpts.

## Top-level fields

| Field | Contents |
|---|---|
| `generated_at`, `design` (`"gf180mcuD"`), `probe` (`"drt"`) | identity |
| `pdk` | `variant: gf180mcuD`, `scl: gf180mcu_fd_sc_mcu7t5v0`, `open_pdks_rev: 54435919…`, `pdk_root` (logical, not absolute host path), `files` — 3 key-file `{logical_path, bytes, sha256, match}` |
| `environment` | `host` (uname-ish, `platform`), `docker`/`colima` probe results, `image: ghcr.io/librelane/librelane:3.0.16`, `openroad` per variant `{version, version_file}` (from `openroad.version.txt`; `null` when absent), `guide_producer` `{grus_eda version/git_rev}` read from `congestion_probe_census.json` when present else `null` |
| `inputs.artifacts` | `artifacts.json` projection: `decision`, `first_pass_all_match`, `direct_inputs` (`logical_path`, `decision`, `bytes`, `sha256`, `match`, `first_pass_match`), `congestion_rerun` (`phases_run`, `exits`, `runtimes`, `log_paths` — `[]` when no regen), `files` (all 6 `{group, logical_path, present, bytes, sha256, expected_sha256, expected_bytes, match}`) |
| `variants.baseline` / `variants.delegated` | per-variant block below |
| `comparison` | `{path, parse_status, possible, blocker, deltas{…}}` — the `compare/comparison.json` projection per `comparison.md`; `null` deltas when impossible |
| `first_blocking_class` | `{class, side, stage, basis}` — see order below |
| `not_run` | fixed list (`overview.md` "Explicitly not run") plus phase-level absences observed (`baseline`, `delegated`, `compare`) |
| `warnings` | ≤20 `{stage, stream, excerpt}` — failed-leg log tails and highest-count warning codes; delegated `read_guides`/`detailed_route` excerpts prioritized per spec |

## `variants.<name>` block

```jsonc
{
  "ran": true|false,
  "skip_reason": null|"...",            // skipped.txt contents
  "tcl_path": "runs/drt-probe/<v>/<v>.tcl",
  "command": "openroad -no_init -no_splash ...",
  "exit": 0|null, "runtime_s": 0.0|null, // openroad_drt.*
  "openroad_version": "..."|null,
  "container_reexec": {"exit": 0|null, "runtime_s": ..., "log_path": ...},
  "times": {"global_route_s"|"read_guides_s": ..., "detailed_route_s": ...,
            "check_antennas_s": ..., "total_route_s": ...} // nulls for absent markers; ms→s at 3 decimals
  "phases_completed": ["global_route"|"read_guides","detailed_route","check_antennas"],
  "surface": {...}|null,                // DRT-SURFACE verbatim lines
  "antenna_probe": "..."|null,          // DRT-PROBE line verbatim
  "drc_violations": int|null,           // non-blank lines of *.drc.rpt
  "antenna": {"net_violations": int|null, "pin_violations": int|null,
              "violations": int|null, "report_lines": int|null},
  "signal_nets": {"in_def": int|null, "routed": int|null, "unrouted": int|null},
  "wirelength_um": float|null,
  "vias": {"total": int|null,
           "per_via_name": {name: int},
           "per_cut_layer": {"Via1": int, "Via2": int, ...},
           "via_names_meaning": {name: {"cut_layer": ..., "layers": [...]}}|null,
           "def_viarule": {rule: int}},
  "outputs": {"guide": {bytes, sha256}|null,          // baseline only
              "routed_def": {bytes, sha256}|null,
              "drc_report": {bytes, sha256}|null,
              "antenna_report": {bytes, sha256}|null},
  "warning_error_census": {"WARNING": {code: n}, "ERROR": {code: n}, "INFO_total": n}|null,
  "phase_warnings": {"split_status": "ok"|"markers_not_interleaved",
                     "buckets": {"preamble": {...}, "read_guides": {...},
                                 "detailed_route": {...}, "check_antennas": {...},
                                 "epilogue": {...}}|null,
                     "excerpts": [{"phase", "stream", "excerpt"}]}
}
```

All `null`s are honest absences — a failed/skipped variant still
records `ran:false` plus whatever partial evidence exists
(`container_reexec`, `skipped.txt`, markers seen before failure).

## `first_blocking_class` — pre-registered categories

Exactly the 10 spec categories (`goal.md` Q6), evaluated **in the
spec's listed order** — the first match wins
(`{class, side, stage, basis}`; `side` ∈ `"inputs"`,
`"baseline"`, `"delegated"`, `"container"`, `"none"`):

1. **`artifact_acquisition`** — any of the 6 pinned inputs absent
   or hash-mismatched **after** the one permitted regen cascade
   (PDK/SDC/`gcd.ref.def`/`gcd.ours.guide` still not at expected
   bytes/sha256, or an oracle census itself absent so expected
   values are unknowable). Also covers a variant `skipped.txt`
   (container-side input pre-check failure). `side: "inputs"`.
2. **`container_handoff`** — `container_reexec.exit != 0` on
   either variant: the docker/colima re-exec itself failed
   (daemon down, image missing, mount failure). Checked before
   the per-variant stage classes — the failure-shaped
   `openroad_drt.*` captures exist for evidence but the handoff
   record classifies first. `side`: `"container"` for
   daemon/image-level failure, else the variant whose handoff
   failed.
3. **`baseline_global_route`** — baseline `openroad_drt.exit != 0`
   with `global_route_ms` marker absent (failure inside or before
   `global_route` completes — includes `DRT-FATAL` missing-command
   and prelude read failures). `side: "baseline"`,
   `stage: "global_route"`.
4. **`baseline_detailed_route`** — baseline nonzero exit with
   `global_route_ms` present but `detailed_route_ms` absent.
   `stage: "detailed_route"`.
5. **`delegated_read_guides`** — delegated nonzero exit with
   `read_guides_ms` absent (covers prelude/read failures and
   `read_guides` errors — the bucket is "failed before
   read_guides completed"). `side: "delegated"`,
   `stage: "read_guides"`.
6. **`delegated_detailed_route`** — delegated nonzero exit with
   `read_guides_ms` present but `detailed_route_ms` absent.
   `stage: "detailed_route"`.
7. **`antenna_check`** — either variant nonzero exit with
   `detailed_route_ms` present but `check_antennas_ms` absent
   (check_antennas itself errored/aborted).
8. **`output_parse`** — a completed-or-failed run whose *output
   stage* cannot produce/parse evidence: nonzero exit after
   `check_antennas_ms` (write_def/epilogue); exit 0 but marker/
   surface/probe contract violated, DRC or antenna report
   missing/unreadable, OpenROAD log or version capture absent,
   or coded-line census grammar unexpected. Explicitly does
   **not** cover routed-DEF absence/parse failure — that is
   class 9. Per acceptance, zero exit alone is never success
   evidence: an exit-0 run still needs markers + reports +
   parseable DEF to avoid this class.
9. **`comparison_impossible`** — both variants reached their
   routing tails, but either routed DEF is missing, unparseable
   (DEF grammar surprise), or `compare/comparison.json` itself is
   missing/unparseable — i.e. the spec's "either variant lacks a
   parseable routed DEF". `side`: the offending variant(s) or
   `"none"` for compare-level failure.
10. **`none`** — everything above passed; `basis` records that
    both variants completed and comparison was possible (the
    quality outcome — DRC counts, deltas — lives in
    `variants`/`comparison`, not here).

A quality gap (nonzero DRC count, wirelength regression, unrouted
nets, EST-0026-class warnings) is recorded data inside
`variants`/`comparison` — never a `first_blocking_class`.

## `not_run` — required entries

Fixed list (from `overview.md`) plus observed absences:
`STA (any kind) on routed output`, `antenna repair`, `CTS`,
`IR-drop analysis`, `multi-corner analysis`, `picorv32 scaling`,
`native grus-eda detailed routing`, `production Rust changes`,
`multi-PDK abstraction`, `PDK data or large artifact commits`,
`sky130 generate_drt_ref.sh modification`, `guide-quality repair`,
`flag/setup overrides beyond spec-fixed prelude`, `OpenSTA` — plus
`baseline`/`delegated`/`compare` when the corresponding phase did
not run (`ran:false` evidence).

## Measured-results appendix

*(Filled at implement time after the real `drt_probe.sh all`
run — headline numbers, first_blocking_class outcome, and any
deviations from these docs, mirroring the congestion probe's
`design/census.md` appendix.)*
