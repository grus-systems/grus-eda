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

Filled after the real `drt_probe.sh all` runs (2026-12-17, host
`Darwin 27.2.0 arm64`, docker 29.10.2 / colima v0.10.3, image
`ghcr.io/librelane/librelane:3.0.16`, OpenROAD
`dcf36133a369abc8f3c5e5738cd4d82e4903c0e0` both variants, guide
producer grus-eda 0.18.21 @ `3147519d`). Two runs: a first pass
that regenerated missing inputs, and a verification re-run whose
steady-state `artifacts` verdict the committed census records.

**Artifacts**: the first `all` run found both direct inputs
(`gcd.ref.def`, `gcd.ours.guide`) absent on this worktree —
`decision: regenerated`, `first_pass_all_match: false` — and the
one permitted cascade ran `congestion_probe.sh artifacts` (exit 0,
1.2 s — itself cascading `placement_probe.sh artifacts`+`ref`) and
`congestion_probe.sh probe` (exit 0, 23.3 s) once each; post-regen
all 6 inputs matched expected bytes/sha256
(`post_regen_all_match: true`). The verification re-run then
reported `decision: reused`, `first_pass_all_match: true`,
`congestion_rerun: []`, `direct_inputs[].decision: reused` /
`first_pass_match: true` on both — that is the committed census's
record. Wirelength, via counts, report contents, and DEF sizes are
identical across the two runs; only phase timings differ. No
committed census was rewritten.

**Headline numbers** (`first_blocking_class: none` — both variants
exit 0, all markers/reports/DEFs parsed, `phase_split_status: ok` on
both legs, comparison possible):

| metric | baseline | delegated | Δ (delegated − baseline) |
|---|---|---|---|
| openroad_drt exit / runtime | 0 / 2.362 s | 0 / 2.355 s | — |
| `total_route_s` (markers) | 2.232 | 2.231 | −0.001 |
| first phase (`global_route`/`read_guides`) | 0.024 s | 0.017 s | — |
| `detailed_route_s` | 2.154 | 2.159 | +0.005 |
| `check_antennas_s` | 0.054 | 0.055 | +0.001 |
| DRC violations (non-blank `*.drc.rpt`) | 0 | 0 | 0 |
| antenna net/pin violations | 0 / 0 | 0 / 0 | 0 |
| wirelength | 9126.040 µm | 8931.720 µm | −194.320 µm (−2.129292 %) |
| vias total | 1651 | 1644 | −7 |
| vias per cut layer | Via1 931, Via2 714, Via3 6 | Via1 930, Via2 712, Via3 2 | Via1 −1, Via2 −2, Via3 −4 |
| signal nets routed/present | 291/291 | 291/291 | unrouted 0 both |
| `runtime_ratio` (delegated/baseline `total_route_s`) | — | — | 0.999552 |

Via tokens resolved to concrete `VIA` names (`Via1_HV`, `Via1_VV`,
`Via2_VH`, `Via3_HV`); `def_viarule` is empty on both — OpenROAD
wrote via-def names, not generate-rule names. No `Via4`/`Metal4-Metal5`
vias on either variant.

**Warnings (phase-split, `split_status: ok`)**: preamble identical
(`ODB-0220`/LEFPARS-2008 + the expected bare-`check_antennas`
`ANT-0008` ERROR); baseline `global_route` adds `GRT-0300`
(no-timing); delegated `read_guides` adds `GRT-0008` ("read_guides
does not allow parasitics estimation"); both `detailed_route` legs
emit the same 8× `DRT-0349` (`LEF58_ENCLOSURE with no CUTCLASS …
Skipping for layer ViaN`) — a gf180 LEF58/TLEF feature warning, not a
guide defect. No `EST-0026`-class missing-route warnings appear in
either `detailed_route` window (the congestion probe's 17 `EST-0026`s
were `estimate_parasitics -global_routing` readback warnings, a
different command). Top-level `warnings[]` prioritizes the delegated
`read_guides`/`detailed_route` excerpts per spec.

**Deviation from design docs (recorded, not hidden)**: every gf180
DEF — the input `gcd.ref.def` and both `write_def` outputs — declares
`UNITS DISTANCE MICRONS 2000`, not the 1000 assumed in
`comparison.md` ("must equal 1000 … a different value is a grammar
surprise"). The sky130 golden method (`generate_drt_ref.sh` step C,
`kurena/tasks/e6-drt-ref/design/golden.md`) parses the declared DBU
and divides by it; `def_units` here does the same and records
`def_units_dbu: 2000` per variant. Treating 2000 as a parse failure
would have made `comparison_impossible` permanent on this PDK — the
guard exists to refuse *guessed* scaling, and the declared UNITS is
not a guess. All other grammar-surprise aborts (missing UNITS,
non-Manhattan segments, NETS count mismatch, missing/duplicate ANT
verdicts) are unchanged.

**Interpretation (data, not a blocker)**: on this small gcd the
grus-eda guide delegated into `detailed_route` produced −2.13 %
wirelength and −7 vias vs OpenROAD's own `global_route -guide_file`
baseline at equal runtime, with 291/291 nets routed and zero DRC and
antenna violations on both legs — the first direct evidence that
`read_guides` + `detailed_route` accepts the grus-eda guide
end-to-end on gf180mcuD.
