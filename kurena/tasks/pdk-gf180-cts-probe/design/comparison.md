# Comparison — deliberately asymmetric

The reference leg produces **golden target numbers**; the
grus-eda leg produces **blocker evidence**. The comparison
never fabricates numeric agreement across a failed leg:
quantities only one leg produced are recorded
**single-sided**, and two-sided entries exist only where
both legs emitted a parseable value for the same quantity.

Output: `runs/cts-probe/compare/comparison.json` (gitignored;
the committed census carries only the compact projection).

## Schema

```json
{
  "parse_status": "ok | partial | failed",
  "generated_at": "<iso>",
  "inputs": {
    "reference_def": {"path": "...", "sha256": "..."},
    "final_sdc":     {"path": "...", "sha256": "..."},
    "tt_liberty":    {"path": "...", "sha256": "..."},
    "cell_lef":      {"path": "...", "sha256": "..."},
    "tech_lef":      {"path": "...", "sha256": "..."}
  },
  "reference": { "...": "full metrics block from reference.md" },
  "grus_eda":   { "...": "leg record from probe.md" },
  "shared": {
    "inputs_loaded": {
      "reference": true|false|null,
      "grus_eda":   true|false|null,
      "agreement":  "both_loaded | reference_only | grus_only | neither | unknown"
    },
    "clock_identified": { "...": "same shape, only if both reached clock_roots/CTS" },
    "clock_net_hpwl":   { "...": "only if both produced a number" }
  },
  "single_sided": {
    "reference_only": ["inserted_total", "tree_depth", "setup_worst_skew", "..."],
    "grus_only":      ["first_error", "load_phases", "build_status"]
  },
  "notes": ["...honest caveats..."]
}
```

`parse_status`:
- `ok` — both legs ran far enough to emit their primary
  blocks (reference scalars parsed; grus leg record
  present).
- `partial` — one leg's evidence is degraded (missing
  scalars, skipped reference, failed build) but the other
  is intact.
- `failed` — neither leg produced usable evidence
  (e.g. artifacts all missing).

## Two-sided quantities (the only numeric comparisons)

A quantity enters `shared.<name>` **only** when both legs
produced a parseable number/string for the same semantic
quantity **on the same input**:

| Quantity | Reference source | grus source |
|---|---|---|
| `inputs_loaded` | all 5 `read_*`/container inputs present + `read_def` succeeded (marker/log) | all 5 CLI inputs opened without reader error (leg reached `cts.tree` or `CTS:` line) |
| `clock_identified` | `report_cts` clock/root lines parsed | `CTS: ... clock=<name>` or `clock_roots` success |
| `clock_net_hpwl` | `clock_net_hpwl_dbu` scalar (DBU) | `clock_net_wirelength_um` from report/CTS line — **units differ (DBU vs µm); record both raw + basis, never silently convert across a failed leg**; if both exist, record `{reference_dbu, grus_um, basis}` and let the census note the unit asymmetry |
| `sinks` / `sink_pin_count` | report surface / sweep count | `sinks` from report/CTS line |
| `tree_depth` | `tree_depth` scalar | `tree_depth` from report/CTS line |
| `inserted_instances`/`buffers` | per-master census + `buffers_inserted` | `inserted_instances`/`tree_buffers` from report |

For each shared quantity the record is
`{reference: <val>, grus_eda: <val>, both_present: bool,
units_note?}` — **no delta, no percent, no "match" verdict**
unless both values are present *and* same-unit; even then
the probe records the two numbers side by side (this is a
measurement probe, not a tolerance gate — the follow-up
implementation ticket owns equivalence criteria).

## Single-sided recording

`single_sided.reference_only` / `.grus_only` list the
quantities each leg produced that the other did not —
e.g. reference `setup_worst_skew`, `insertion_latency_*`,
`def_components`; grus `first_error`, `load_phases`,
`build.status`, `timed_out`. A leg that failed early has
an empty contribution; nothing is back-filled.

## Buffer-family census (feeds census.md; computed in compare for reuse)

Parsed stdlib-only from the two pinned files the legs
actually consumed — **the cell LEF and the tt liberty**
(the nom TLEF carries no cell macros; presence there is
not claimed):

For each `N ∈ {1,2,3,4,8,12,16,20}`:

- `cell_lef`: search `MACRO gf180mcu_fd_sc_mcu7t5v0__clkbuf_N`
  (word-boundary regex over the LEF text) → `present:bool`.
  The LEF is ~671 KB — a single streamed regex pass, no
  full parse.
- `tt_liberty`: search `cell(gf180mcu_fd_sc_mcu7t5v0__clkbuf_N)`
  → `present:bool`. The lib is ~20 MB — same single-pass
  approach; record `parse_status:"ok|file_missing|
  unparsable_structure"` per file.

`clkbuf_2` detail (both files):

- LEF: within the `MACRO ... clkbuf_2` block, `PIN I`/`PIN Z`
  names + `DIRECTION INPUT/OUTPUT`.
- Liberty: within `cell(...clkbuf_2)`, `pin(...)` names +
  `direction`, and the `ff`/`rise/fall` table `function`
  string for the output pin — `"I"` → non-inverting,
  `"!I"` → inverting, anything else → `inversion:
  "unparsed:<excerpt>"`. Absence/unparsable structure is
  recorded, never defaulted.

Result shape:

```json
"buffer_family": {
  "parse_status": "ok | partial | failed",
  "cell_lef":  {"present": true, "path": "...", "sha256": "..."},
  "tt_liberty":{"present": true, "path": "...", "sha256": "..."},
  "members": {
    "1":  {"lef": true, "lib": true},
    "2":  {"lef": true, "lib": true, "pins": {"I": "input", "Z": "output"},
           "inversion": "non_inverting", "function": "I"},
    "3":  {...}, "4": {...}, "8": {...}, "12": {...},
    "16": {...}, "20": {...}
  },
  "notes": ["any absence/unparsable detail verbatim"]
}
```

This census is reference-side data for the follow-up
implementation ticket — it asserts **existence and pin
structure in the pinned inputs**, not that either tool used
them.

## Honesty rules

- No numeric field is ever emitted for a leg that did not
  produce it — `null` + presence flag, never `0`.
- `agreement` strings describe evidence coverage
  (`both_loaded`), not correctness.
- The unit asymmetry on HPWL (DBU vs µm) is always carried
  explicitly; the census repeats the note.
- If `comparison.json` is absent/stale the census records
  `comparison.parse_status:"missing"` and classifies from
  the raw leg records directly.
