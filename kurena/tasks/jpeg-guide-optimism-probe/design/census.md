# jpeg-guide-optimism-probe — Comparison + census

`emit_guide_optimism_probe.py compare` (alias `comparison`)
reads the `extract/` products and writes
`compare/per_net.<chain>.jsonl` + `compare/comparison.json` —
degrade-never-fail: a missing/broken extract product becomes
`null` + reason per chain, never an exception. `emit census`
projects it into the committed
`guide_optimism_probe_census.json`. All parsing is pure stdlib,
same discipline as the sibling probes.

## `comparison.json` top level

```json
{
  "generated_at": "…",
  "probe": "jpeg-guide-optimism-probe",
  "environment": { "python": "…", "platform": "…",
                   "openroad_version": "…(quoted)",
                   "grus_eda_version": "…(quoted)" },
  "artifacts_verdict": "ok|missing|mismatch",
  "inputs": { "committed": […], "upstream": {"flow": {…},
              "accuracy": {…}} },
  "extract": { "def.ours": {parse_status, nets_parsed,…},
               "guide.ref": {…}, "spef.ours.guide": {…}, …,
               "selfchecks": {…} },
  "designs": {
    "jpeg": { "chains": { "ours": {…}, "ref": {…} } }
  },
  "engine_contrast": {…},
  "optimism_context": {…quoted accuracy-census deltas…},
  "first_blocking_class": "none|<class>",
  "blocking_evidence": "…",
  "warnings":  [ … ],
  "not_run":   [ … ]
}
```

### Per-chain block

```json
"ours": {
  "guide_engine": "grus",
  "coverage": { "def_nets": 47196, "guide_nets": 47196,
                "guide_spef_nets": 47196, "routed_spef_nets": 47196,
                "joined": 47196,
                "def_only": 0, "guide_only": 0, …,
                "implied_zero_wl": <n>, "clock_nets": 629,
                "clock_classification_check": {…} },
  "grid": { "step_x_dbu": 6900, "step_y_dbu": 6900,
            "origin": [0,0], "nx": 147, "ny": 148,
            "def_grid_agrees": true },
  "q1_wirelength": {
    "wl_ratio":      {"all": dist, "by_class": {"signal":…,"clock":…},
                      "by_fanout": {"1":…,…}, "by_wl_bucket": {…}},
    "wl_delta_dbu":  {…same scopes…},
    "totals": {"routed_wl_dbu": …, "implied_wl_dbu": …,
               "ratio": …}
  },
  "q2_layers": {
    "routed_share":  {"li1":…,"met1":…,…},
    "implied_share": {…},
    "delta_share":   {…},
    "wl_dbu_by_layer": {"routed": {…}, "implied": {…}},
    "by_class": {"signal": {…shares…}, "clock": {…}}
  },
  "q3_vias": {
    "via_delta":     {"all": dist, "by_class": {…}},
    "via_ratio":     {…},
    "totals": {"routed_vias": …, "implied_vias": …,
               "routed_via_per_net_mean": …},
    "routed_via_names":   {"L1M1_PR_MR": n, …},
    "implied_via_pairs":  {"li1_to_met1": n, …}
  },
  "q4_rc": {
    "cap_ratio": {"all": dist, "by_class": {…}},
    "res_ratio": {"all": dist, "by_class": {…}},
    "totals": {"guide": {"cap_pf":…,"res_kohm_sum":…},
               "routed": {…},
               "cap_ratio_total": …, "res_ratio_total": …}
  },
  "q5_clock_signal": {
    "signal": {"wl_ratio_median":…,"cap_ratio_median":…,
               "via_delta_median":…,"wl_dbu_total":…,
               "cap_pf_total":…},
    "clock":  {…same…}
  }
}
```

A *dist* block = `{n, min, median, p90, max, mean}` computed
over the joined net population for that scope (metrics.md §5);
`by_class` always contains both `signal` and `clock` (empty
class → `n: 0`, null stats, never omitted — the split must be
visible even when degenerate).

`per_net.<chain>.jsonl` keeps every joined record verbatim —
the census is a projection of it, so any distribution can be
re-derived without re-parsing the 300 MB of inputs.

## `engine_contrast` (Q6) + `optimism_context`

`engine_contrast` = compact ours-vs-ref table per headline
metric: `{metric: {"ours": value, "ref": value,
"ours_minus_ref": value}}` for median `wl_ratio`, median
`cap_ratio`, median `res_ratio`, total routed WL, total implied
WL, total routed vias, total implied vias, per-layer share
deltas (met1/met2/met3+), clock-class medians of the same.
Evidence, not a gate — interpretation lives in the results
shard.

`optimism_context` quotes — never recomputes — the accuracy
census's measured optimism per chain:
`designs.jpeg.chains.<c>.{surfaces.{guide,routed}.{lat_min,
lat_max,wcs_setup,wns_setup_ns,tns_setup_ns},
guide_vs_routed.wns_tns_deltas.{lat_min,lat_max,wcs_setup,
wns_setup_ns}}`. This is the dependent variable the divergence
metrics are read against.

## `first_blocking_class` taxonomy

Ordered first-match across the pipeline (sibling discipline —
the class names *where* it stopped; per-source records carry
detail):

| class | condition |
|---|---|
| `artifact_acquisition` | artifacts verdict ≠ `ok` (committed input missing/mismatched, or no complete eligible upstream root for either group) |
| `def_parse` | a routed-DEF extract ended `parse_status: error` (missing NETS section, unbalanced record, non-integer coordinate, nets_parsed ≠ header count) — either chain |
| `guide_parse` | a guide-file extract ended `parse_status: error` (`parse_guide_file` invalid, or guide layer absent from the TLEF rank map) — either chain |
| `spef_parse` | a SPEF extract ended `parse_status: error` (missing unit headers, unresolvable `*N` NAME_MAP ref, malformed D_NET block) — any of the four |
| `analysis` | compare/census computation raised (join collapse below the recorded floor, distribution math failure) |
| `none` | all 8 extract records (2 DEF + 2 guide + 4 SPEF) `ok` and comparison + census emitted |

Degrade rules: a single source file failing parse marks its
`extract` record `parse_status: error` and the chain's join
excludes that source (coverage shows the hole); the blocking
class still records the earliest *stage* failure. `none`
requires all 8 extract records `ok` — presence is already
guaranteed by upstream hash verification, so `ok` here means
parsed cleanly.

## Committed `guide_optimism_probe_census.json` schema (compact)

Written by `census` after a real run; committed (< 1 MB —
per-net JSONL and extract products stay in `runs/`). Shape:

```json
{
  "probe": "jpeg-guide-optimism-probe",
  "generated_at": "…",
  "environment": { "python": "…", "platform": "…",
                   "openroad_version": "…(quoted)",
                   "grus_eda_version": "…(quoted)" },
  "methods": {
    "routed_wirelength": "literal Manhattan segment sum per
      layer over NETS wire statements; RECT/pin shapes excluded;
      `*` = last explicit coord per axis per net",
    "guide_implied_wirelength": "boxToGlobalRouting segment
      rule (docs/e4-guides.md; parasitics.rs:894-916) on the
      routed DEF's GCELLGRID; both engines' guide RC models
      share this rule",
    "guide_implied_vias": "updateVias pairing pass
      (parasitics.rs:918-935); pin-attach vias excluded",
    "spef_rc": "*D_NET header = total cap (PF); res_kohm_sum =
      Σ *RES edges normalized to KOHM; coupling-cap *CAP
      entries counted not summed",
    "clock_net": "nets touching *clkbuf*|*clkinv*|*clkinvlp*|
      *bufinv* cell instances (flow-probe rule, Python port)",
    "net_classes": "clock|signal × fanout_bucket × wl_bucket
      (pre-registered edges, metrics.md §4)"
  },
  "inputs": { "verdict": "ok",
              "committed_files": [ {key, sha256, oracle,
               match} … ],
              "upstream": { "flow": {"source_root": "…",
               "files": […]}, "accuracy": {…} } },
  "extract_selfchecks": { "implied_wl_totals": {…},
                          "clock_net_counts": {…},
                          "grid": {…} },
  "chains": {
    "<c>": {
      "guide_engine": "grus|openroad",
      "coverage": {…},
      "q1_wirelength": {…full by_class/by_fanout/by_wl_bucket…},
      "q2_layers": {…},
      "q3_vias": {…},
      "q4_rc": {…},
      "q5_clock_signal": {…}
    }
  },
  "engine_contrast": {…},
  "optimism_context": {…quoted…},
  "first_blocking_class": "…",
  "blocking_evidence": "…",
  "warnings": [ … ],
  "not_run": [ … ]
}
```

Size control: distributions are per-scope stat blocks (bounded
~7 fanout × 4 wl × 2 class + totals ≈ 60 dist blocks per
question per chain — each ~8 numbers), layer/via-name maps are
tens of entries, coverage/selfcheck blocks are scalars. The
committed census targets ≲ 300 KB; `per_net.*.jsonl`
(~10–20 MB/chain) and `extract/` products never leave `runs/`.

## `warnings` + `not_run`

`warnings`: every degrade event — per-source `parse_status:
error`/`missing` with line-level evidence, `nets_parsed` ≠
header count, `third_coord_points`/`other_statements`/
`rect_records` nonzero counts, `implied_zero_wl` population,
join coverage holes (`def_only`/`guide_only`/`spef_only`
counts), grid disagreement between DEFs and context DEFs,
clock-classification count vs flow-census expectation mismatch,
negative/zero denominators in ratios, `clock_classification_
check` failures, upstream rejected-root evidence.

`not_run`: the full explicit non-goal list (overview
"Explicitly not run") plus any phase skipped by verdict —
verbatim strings, never implied.
