# decomposition — cell model and T1–T8 tables

`tests/designs/antenna_decompose.py` (new, host-side Python 3,
stdlib only — same convention as `drc_posture_diff.py`) turns
the probe logs + DEFs into the tables `decision.md`'s
classifier consumes. It is a **measurement tool**: never
modifies inputs, aborts loudly on unparseable grammar, and its
`--out` JSON sidecar is byte-deterministic (sorted keys, no
timestamps, no runtimes, no wall-clock fields) so the
acceptance `cmp`-clean applies directly.

## Cell model (the unit `decision.md` classifies)

A **violated cell** = one `(VIOLATED)`-marked requirement in
`check_antennas -verbose`, keyed by
`(net, pin_label, stack_element, rule_kind)`:

- `net` — the `Net: <name>` block; Tcl escapes (`\[`, `\]`)
  unescaped before any join (the `drc_posture_diff.py`
  convention);
- `pin_label` — the enclosing `Pin: <label> (<master>)` row,
  kept verbatim; the `(master)` suffix split at `" ("` for
  joins;
- `stack_element` — the enclosing `Layer: <name>` row: a
  routing layer (`li1`, `met1`…`met5`) or a cut layer
  (`mcon`, `via`…`via4`);
- `rule_kind` — from the requirement label on the violated
  `Required ratio:` line: `(Gate area)` → `par`,
  `(Side area)` → `psr`, `(Cumulative area)` → `car`,
  `(Cumulative side area)` → `csr`. `par`/`psr` are the
  **partial** family, `car`/`csr` the **cumulative** family
  (decision.md §2.3's attribution split).

Per net, `decision.md`'s ≥50% rules count **violated cells**
per layer group — so the tool emits, per net, the multiset of
`(layer_group, rule_kind)` cell counts plus per-cell
`actual`/`required`/`actual/required` for severity work.

### Layer groups (assigned to every stack element)

| group | routing layers | cut layers (rule: cut joins the group of the routing layer immediately above it in the LEF stack) |
|---|---|---|
| `pin_access` | `li1`, `met1` | `mcon` |
| `low_route` | `met2` | `via` |
| `upper_route` | `met3`, `met4`, `met5` | `via2`, `via3`, `via4` |
| `cut` | — | any residual cut element (none expected on sky130; kept so the partition is total) |

Stack order bottom→top: li1, mcon, met1, via, met2, via2, met3,
via3, met4, via4, met5 — the same order `drc::antenna`'s
`stack_elems` walks. Every stack element lands in exactly one
group; the mapping is data in the tool (a table), not scattered
conditionals.

## Verbose-log parser

State machine extending the `check_drt_ours.sh` step-E grammar:

- `^Net:\s+(\S+)` → new net;
- `^\s+Pin:\s+(\S+)` → new pin row;
- `^\s+Layer:\s+(\S+)` → current stack element;
- `Partial|Cumulative area ratio:` arms the pending ratio kind;
  the next `Required ratio:` line resolves the requirement
  label — `(VIOLATED)` on that line closes one violated cell
  and records `actual` (the ratio value above) + `required`;
- `[INFO ANT-0002] Found N net violations` /
  `[INFO ANT-0001] Found M pin violations` are integrity
  anchors: parsed counts must equal them or the tool aborts;
- any `Required ratio:` label outside the four known strings →
  abort with the offending line (grammar drift is a finding).

## DEF parser (per-net geometry for T4–T6)

Reuse `drc_posture_diff.py` conventions verbatim:
`UNITS DISTANCE MICRONS <n>`; `NETS` entries split on `^- `;
`NEW`/`+ ROUTED`/`+ COVERED`/`+ FIXED` path statements with
`( x y )` points and `*` inheritance; via records
`<layer> ( x y ) <via>`; `RECT` records counted as geometry;
`NONDEFAULTRULE` and `+`-clause metadata skipped per its
PATH_END_KEYWORDS table. Per net emit:

- `wirelen_um` total + per routing layer (Manhattan sum —
  exact under our emit's one-WireSeg-per-record grammar);
- `wl_on_violated_layers` — wirelength share on the net's
  violated stack elements' routing layers (T5);
- `vias` per cut layer, `segments` count, `pins` connection
  count (fanout), wire `bbox` area;
- `wire_area_um2` per routing layer = Σ len × TLEF `WIDTH`
  (record per-layer which width source was used);
- routed status: zero path geometry ⇒ unrouted (re-verified
  per violating net — expected none).

`COMPONENTS` section scan (T7): instance macro names
containing `diode` (case-insensitive) per DEF → counts +
the set of nets those instances connect (`diode_nets`,
resolved through each instance's pin→net `+`-clauses and the
net's component pin list). Also scan `picorv32.placed.def` so
"diodes pre-existed" vs "OpenROAD inserted at route" is
distinguishable. `diode_coverage_share` = |ours violating
nets ∩ OpenROAD `diode_nets`| / 119.

## Guide join (T6, ours DEF only)

`picorv32.guide`: net-name lines (`^\S+$` outside `(...)`
blocks) → per-net guide layer set + `guide_max_metal`
(highest metal index present). Join on DEF-unescaped net
name. Per violating net record: `guided`, guide layer set,
`guide_max_metal`, and for each violated stack element
whether its layer is absent from / above the guide
(`off_guide_violation` flag — decision.md §1 rule 3 and
§2.4's `inherited_from_guide` weakening consume this).

## LEF antenna join (severity context)

Parse `MACRO <cell>` → `PIN <name>` → `ANTENNAGATEAREA <v>`
(max over repeated declarations, the `tech_db` rule) into
`(master, mterm) → gate_area`. Map each pin label
`inst/mterm (master)` for the side-area proxy
`actual × gate_area` (exposed-perimeter × thickness in
gate-area units — comparable across pins, no µm calibration
needed). Unmapped pins record `gate_area: null`.

## Output tables T1–T8

Per DEF (`ours`, `oroute`) plus comparative/verdict blocks:

- **T1 layer-group shares** — violated-cell counts and
  distinct-net counts per `pin_access`/`low_route`/
  `upper_route`/`cut`, each split partial vs cumulative;
  raw stack-element histogram alongside (met1, met2, …,
  mcon, via, …) for the layer-choice evidence.
- **T2 severity** — per-net `max_excess` (= max
  `actual/required` over its cells; emitted under the field
  name `max_severity` that decision.md §1 rule 4 consumes —
  the two names denote the same quantity) and `max_actual`;
  histograms over fixed bins; **top-10 shares**: fraction of
  total `max_excess` and of `max_actual` held by the ten
  worst nets (the "few extreme wires vs uniform thin
  margins" answer `decision.md` §2.1 needs).
- **T3 partial vs cumulative** — cell counts and distinct
  (net,pin) counts for `par`/`psr` vs `car`/`csr`; per-group
  breakdown (pin_access cumulative attribution is
  decision.md §2.3's named path).
- **T4 net class** — clock (`clk`/`clock`) / `mem_*` /
  anonymous `^_\d+_$` / other signal, crossed with
  guided/unguided (unguided = absent from `picorv32.guide`,
  the probe.rs io-pin-only census class).
- **T5 wire exposure** — per violating net: `wirelen_um`,
  per-layer wirelen, via totals, fanout, bbox,
  `wirelen_per_violating_pin` (decision.md §2.1's
  "wire per violating pin" comparison column),
  `wl_low_plus_upper_share` (share of wirelength on
  `low_route`+`upper_route` layers — decision.md §1
  rule 4's ≥50% test); group
  violators vs non-violating routed nets (median/mean/p90);
  `wl_on_violated_layers` share distribution; ours-vs-
  OpenROAD violator comparison on the same columns.
- **T6 guide correlation (ours only)** — share of violated
  cells on layers absent-from/above `guide_max_metal`, per
  net and aggregated; guide layer histogram of violators.
- **T7 diode census** — component counts per DEF +
  `picorv32.placed.def`; `diode_nets` sets; explicit answer
  lines: "OpenROAD inserts N diodes at route" /
  "neither DEF contains antenna diodes" / "ours contains N";
  `diode_coverage_share`.
- **T8 classification** — the `decision.md` §1 ordered
  classifier applied per violating net, emitting
  `mechanism:<class>` or `unclassified_residual` per net +
  the class counts that feed the >50%-of-119 gate. The
  classifier is implemented **in this tool** (deterministic,
  reviewable) so the verdict is a pure function of T1–T7
  outputs — decision.md's table is the spec, not prose.

## Integrity checks (abort on failure)

1. parsed `Net:` blocks == `antenna_violations` and parsed
   violating pins == `antenna_pin_violations` per log;
2. ours == 119/236, oroute == 19/19 (committed goldens —
   drift is a finding, not a table);
3. optional `--ours-drc-json`/`--oroute-drc-json`
   cross-check: our `drc::antenna` counts + per-net violated
   layer sets must agree with the verbose parse (the
   exact-join property, `picorv32_per_net_matches_reference`
   method);
4. DEF wirelen totals cross-checked against
   `def_metrics.total_wirelength_um` in
   `picorv32.drt.ours.reference.json` (159,383.66 µm) where
   present;
5. every stack element in the logs maps to a layer group —
   unmapped name aborts.

## Inputs

```
--ours-log / --oroute-log   runs/drt-antenna-attrib/antenna.{ours,or}.run1.log
--ours-def / --oroute-def   the two routed DEFs
--placed-def                picorv32.placed.def (diode baseline)
--guide                     picorv32.guide
--lef / --tlef              sky130_fd_sc_hd lef + nom.tlef
--ours-drc-json / --oroute-drc-json   optional grus-eda drc JSONs
--out / --md                deterministic JSON sidecar + markdown report
```

Missing input is a hard error. Paths in the sidecar are the
declared labels only — no machine-specific absolutes.
