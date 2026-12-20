# pico-placement-probe — chains

Chain-P stage design. Every stage's inputs, outputs, Tcl, and failure
semantics are fixed here; the harness mechanics (re-exec, invalidation,
capture files) live in harness.md.

## Stage map

| Phase | Where | Consumes | Produces |
|-------|-------|----------|----------|
| `artifacts` | host | committed files + PDK | `artifacts/artifacts.json` verdict |
| `place` | host | `picorv32.floorplan.def` + PDK LEF/TLEF | `place/picorv32.place.def`, `place/place.json` |
| `cts-p` | container | staged `picorv32.place.def` + `picorv32.sdc` + PDK | `picorv32.cts.p.def`, `cts_census.txt`, `cts_scalars.tcl` |
| `route-p` | container | staged `picorv32.cts.p.def` + `picorv32.cts.sdc` + PDK | `picorv32.legalized.def`, `picorv32.p.guide`, `picorv32.drt.p.def`, DRC + antenna reports |
| `quality` | container | staged `picorv32.place.def` (**ours**) and staged `picorv32.placed.def` (**ref**) + `picorv32.sdc` + PDK | per leg: `nets.tsv`, `insts.tsv`, `quality_scalars.tcl` |
| `analyze` | container | staged `picorv32.drt.p.def` + `picorv32.cts.sdc` + PDK | `analysis_scalars.tcl`, `analysis_census.txt`, `picorv32.routed.spef` |
| `compare`/`census` | host | all captures + committed censuses | `compare/comparison.json`, `placement_probe_census.json` |

Run layout: `tests/designs/picorv32/runs/placement-probe/{artifacts,place,cts-p,route-p,quality/{ours,ref},analyze/p,compare}/`.

---

## `artifacts` — pin + verify (host, `emit artifacts`)

Identical mechanism to the sibling `input_specs()`/`content_check()`:
each spec resolves a sha256 oracle (from a committed census's
`inputs.files[].sha256`, or the `picorv32.sdc` authoring-time constant)
and, for DEF inputs, a header content check against the oracle JSONs.
Verdict `ok` only when every present file matches; any missing/mismatch
is `artifact_acquisition` with per-file evidence. Downstream phases
refuse on non-`ok` verdict (`skip_unless_artifacts_ok` pattern).

Full spec table in census.md (`inputs` section); rationale for each
pin in harness.md.

## `place` — grus-eda placement (host, `emit place`)

Body is `efi._run_place` reimplemented against this probe's paths —
verbatim argv, zero flag overrides:

```
$GRUS place --tlef <nom.tlef> --lef <cell lef>
    --def tests/designs/picorv32/picorv32.floorplan.def
    --out-def runs/placement-probe/place/picorv32.place.def
    --target-density 0.55
```

`--target-density 0.55` matches `config.yaml PL_TARGET_DENSITY` and the
reference `global_placement -density 0.55`. Stage record
`place/place.json` via `_stage_rec`/`_not_ran_stage` with
`logical_argv`, `_input_stamp`s (def/tlef/lef), `_output_stamp` on the
DEF; `metrics = efi.parse_place_metrics(stdout)` (gf180
`emit_placement_probe.parse_place_metrics`) plus
`lef_skipped_statements` and `probe_warnings` on stderr;
`first_error` via `first_error_with_stream` on failure.
`completed` requires rc==0, no timeout, out_def present,
`legalization.final_hpwl_dbu` parsed, `write.parse_status` in
(ok, partial) — the sibling's exact condition.

Guards, in order: cargo build status → `GRUS` binary → artifacts
verdict + required inputs (`host_inputs_reason` equivalent) →
`picorv32.floorplan.def` present. Failure leaves `place.json` with
`ran:false`/`reason`/`first_error` — never a stale DEF (the out-def is
unlinked before the run).

The phase also writes `place/cargo-build.log`/`.exit` (sibling
`cargo build --release -p grus-eda` pattern).

## `cts-p` — TritonCTS on the grus placement (container)

**The reverse-direction composition.** One openroad process; staging is
a byte-copy `cp place/picorv32.place.def cts-p/picorv32.place.def`
(never in place — same scratch discipline as siblings).

`cts_p.tcl` = `generate_cts_ref.sh` step-A body **verbatim modulo**
DEF path, SDC path, output paths, and added stage markers. The
substantive lines, unchanged:

```tcl
read_liberty "<lib>"
read_lef "<tlef>"
read_lef "<lef>"
read_def "<cts-p>/picorv32.place.def"
read_sdc "<picorv32.sdc>"            # unpropagated constraint set —
                                     # generate_cts_ref.sh reads $D.sdc,
                                     # NOT picorv32.cts.sdc
set block [ord::get_db_block]
foreach inst [$block getInsts] { set pre([$inst getName]) 1 }

clock_tree_synthesis -root_buf sky130_fd_sc_hd__clkbuf_16 \
    -buf_list "sky130_fd_sc_hd__clkbuf_8 sky130_fd_sc_hd__clkbuf_4 sky130_fd_sc_hd__clkbuf_2" \
    -wire_unit 20
repair_clock_nets
set_wire_rc -layer met2
estimate_parasitics -placement

report_cts_config
report_cts
report_clock_skew -setup -digits 6
report_clock_skew -hold -digits 6
set wcs_setup [worst_clock_skew -setup]
set wcs_hold [worst_clock_skew -hold]
set_propagated_clock [get_clocks *]
# ... identical sink-latency loop, inserted-instance census ->
# cts_census.txt, is_clk_net + clk_hpwl_dbu census -> cts_scalars.tcl,
# write_def <cts-p>/picorv32.cts.p.def
```

Differences from the reference script, all mechanical:

- `read_def` targets the staged grus place DEF; `read_sdc` targets
  `picorv32.sdc` (same file the reference CTS leg read).
- Output paths → `cts-p/`; DEF name `picorv32.cts.p.def`.
- Stage markers `CTS-BEFORE <stage>` + `CTS-TIME <stage>_ms <elapsed>`
  bracketing: `read_inputs`, `clock_tree_synthesis`,
  `repair_clock_nets`, `parasitics_placement`, `report_surface`,
  `cts_census`, `write_def`. These drive `tritoncts_acceptance` and
  per-stage runtimes.
- The step-B metrics assembler (regexes over the transcript +
  census/scalars cross-checks) is **reimplemented in the emitter**
  (`parse_cts_p`), producing the same JSON field set as
  `picorv32.cts.reference.json` — no hand-written values.
- Step C (propagated-clock STA golden) is **not** run: post-CTS STA on
  chain-P comes from the identical `analyze` surface on the routed
  DEF, matching how chain-refval/chain-cts-iso were measured.

**`tritoncts_acceptance`** (explicit, evidence-bearing):

```
accepted = openroad exit==0 AND CTS-TIME markers for
           clock_tree_synthesis, repair_clock_nets, report_surface,
           write_def all present AND picorv32.cts.p.def +
           cts_census.txt + cts_scalars.tcl produced AND census parse ok
```

Record fields: `accepted` (true/false/null=not_run),
`stages_completed`, `last_completed_stage`, `openroad_exit`,
`cts_def` stamp, `census_parsed`, `evidence` (last marker lines +
verbatim error excerpt from the log tail). `accepted == false` →
`first_blocking_class = tritoncts_cts`, `blocking_leg = cts_p` — the
question is answered by evidence, never by absence of output.

**`cts_comparison`**: parsed chain-P CTS record vs committed
`picorv32.cts.reference.json` — per-field `{ours_p, reference,
delta}` for clock, root_buf, buf_list, wire_unit, inserted_instances,
tree_buffers, dummy_loads, clock_subnets, sinks, tree_depth,
avsink_wirelength_um, clock_net_wirelength_um, skew_setup/hold,
latency_min/max, def_components, def_signal_nets. Descriptive — a
different placement legitimately produces a different tree.

## `route-p` — OpenROAD DP→GR→DRT tail (container)

Staged byte-copy `cp cts-p/picorv32.cts.p.def route-p/picorv32.cts.p.def`.
`route_p.tcl` is the `write_chain_refval_tcl` body **verbatim modulo
substituted paths/names** — identical prelude (`read_liberty`, two
`read_lef`, `read_def`, `read_sdc picorv32.cts.sdc`,
`set_routing_layers -signal met1-met5 -clock met3-met5`,
`set_global_routing_layer_adjustment met1 0.30` / `met2-met5 0.20`),
identical DRT-SURFACE probe + command-existence guard, identical
marker grammar:

```tcl
puts "DP_BEGIN"
detailed_placement                      # -> DP_END + DRT-TIME detailed_placement_ms
write_def "<route-p>/picorv32.legalized.def"
puts "CHECK_BEGIN" / catch {check_placement -verbose} / "CHECK_END" ...
puts "GR_BEFORE"
global_route -verbose -allow_congestion \
    -guide_file "<route-p>/picorv32.p.guide" -congestion_iterations 100
puts "GR_TIME ..." / "DRT-TIME global_route_ms ..."
detailed_route -output_drc "<route-p>/picorv32.drt.p.drc.rpt" -verbose 0
check_antennas -report_file "<route-p>/picorv32.antenna.p.rpt"
write_def "<route-p>/picorv32.drt.p.def"
```

This is the chain-refval skeleton with only the input DEF and output
names changed — the *identical post-route analysis surface* the spec
requires. Verification (steps.md): the generated `route_p.tcl` must
diff against the sibling's `chain_refval.tcl` only in substituted path
tokens.

Outputs: `picorv32.legalized.def` (post-DP write_def — feeds nothing
downstream but is kept as evidence), `picorv32.p.guide` (GR guide —
the routability artifact), `picorv32.drt.p.def`,
`picorv32.drt.p.drc.rpt`, `picorv32.antenna.p.rpt`.

## `quality` — pre-CTS placement-quality legs (container)

Two independent legs in one phase; each is a single openroad process
running `quality.tcl` (one writer, `@DEF@`/`@OUT_DIR@` tokens differ):

- **ours**: staged byte-copy of `place/picorv32.place.def`.
- **ref**: staged byte-copy of committed `picorv32.placed.def`.

Missing leg input → that leg's `skipped.txt` only (the other leg
still runs — the comparison degrades per-leg, not per-phase).
Artifacts verdict bad → both legs skipped.

`quality.tcl` sketch (every command one physical line; `== 0` not
`![]`):

```tcl
read_liberty "<lib>"
read_lef "<tlef>"
read_lef "<lef>"
read_def "<staged placement DEF>"
read_sdc "<picorv32.sdc>"          # ideal clock; defines is_clock pins
set_wire_rc -layer met2
estimate_parasitics -placement     # builds the STA graph for is_clock
set block [ord::get_db_block]

# clock-pin full-name set (flat inst/pin naming). Verified: zero
# instance names in picorv32.placed.def contain '/', so
# get_full_name $p == "<odb inst>/<odb mterm>" for every pin.
array set clk_pin {}
foreach cell [all_registers] {
    foreach p [get_pins -of $cell] {
        if {[get_property $p is_clock] == 1} {
            set clk_pin([get_full_name $p]) 1
        }
    }
}
set n_clk_pins [llength [array names clk_pin]]   # -> quality_scalars;
# 0 means the is_clock classification degraded — recorded, warned

# nets.tsv — per-net half-perimeter HPWL, basis IDENTICAL to
# generate_ref.sh step 8 / the committed hpwl recompute:
# getTermBBox dx+dy summed per non-special net. Fields:
#   hpwl_dbu <TAB> nterms <TAB> is_clock <TAB> net_name
# (name last — DEF names may contain escaped whitespace; join key is
#  the verbatim odb getName, identical netlist => identical names)
set fp [open "<leg>/nets.tsv" "w"]
foreach net [$block getNets] {
    if {[$net isSpecial] == 0} {
        set bbox [$net getTermBBox]
        set hpwl [expr {[$bbox xMax]-[$bbox xMin] + [$bbox yMax]-[$bbox yMin]}]
        set nterms [expr {[llength [$net getITerms]] + [llength [$net getBTerms]]}]
        set is_clk 0
        foreach it [$net getITerms] {
            set nm "[[$it getInst] getName]/[[$it getMTerm] getName]"
            if {[info exists clk_pin($nm)]} { set is_clk 1; break }
        }
        puts $fp "$hpwl\t$nterms\t$is_clk\t[$net getName]"
    }
}
close $fp

# insts.tsv — per-instance master + placed bbox (dbu) for bin density:
#   master <TAB> x1 <TAB> y1 <TAB> x2 <TAB> y2 <TAB> inst_name
set fp [open "<leg>/insts.tsv" "w"]
set n_skip 0
foreach inst [$block getInsts] {
    if {[catch {set bb [$inst getBBox]}] ||
        [$bb xMax] <= [$bb xMin] || [$bb yMax] <= [$bb yMin]} {
        incr n_skip
    } else {
        puts $fp "[[$inst getMaster] getName]\t[$bb xMin]\t[$bb yMin]\t[$bb xMax]\t[$bb yMax]\t[$inst getName]"
    }
}
close $fp

# quality_scalars.tcl — counts + core bbox (rows union; dbRow::getBBox
# inside catch per row; n_rows_ok==0 -> core_bbox null -> Python
# inst-union fallback, basis recorded) + die area + totals.
```

Stage markers `QUALITY-BEFORE`/`QUALITY-TIME` bracket
`read_inputs`, `parasitics_placement`, `clock_pins`, `nets_dump`,
`insts_dump`, `scalars`. Captures: `openroad_quality.{command,exit,
runtime_s,log}` + `openroad.version.txt` at `quality/` level,
per-leg `quality.tcl` + outputs.

**Integrity cross-checks (emitter, compare phase):**

- `ref` leg nets.tsv HPWL total must equal committed
  `picorv32.reference.json placed_hpwl_dbu` = 202,260,808 and the
  committed census `hpwl.ref_recomputed.hpwl_dbu` — same getTermBBox
  basis, same DEF.
- `ours` leg total must equal committed `hpwl.ours.hpwl_dbu` =
  211,641,849 **iff** `place` reproduced the committed place DEF
  byte-identically (see `place_reproducibility`); otherwise the delta
  is itself the drift finding.
- `signal_nets` count must be 6,811 both legs (netlist identical).

## `analyze` — identical dual-surface analysis (container)

Leg `p` only: staged byte-copy of `route-p/picorv32.drt.p.def` →
`analyze/p/picorv32.routed.def`. The `write_analysis_tcls` pair is the
sibling's verbatim — `analyze_a.tcl` (read_inputs →
parasitics_placement → metrics_placement → check_placement) and
`analyze_b.tcl` (read_inputs → parasitics_routed OpenRCX →
metrics_routed → instance_census), two clean processes per leg for the
recorded OpenSTA segfault reason. Only the `@DEF@` token differs from
the sibling's legs; the Tcl *text* must be identical (verification in
steps.md: diff masked bodies).

`read_sdc` = `picorv32.cts.sdc` (propagated clock — same as every
post-CTS leg in both sibling probes).

## Composition / hash chain

```
floorplan.def --place--> place.def --cts-p--> cts.p.def
    --route-p--> {legalized.def, p.guide, drt.p.def}
quality.ours <- place.def          quality.ref <- placed.def (committed)
analyze.p    <- drt.p.def
```

Every hand-off is a byte-copy into the consuming phase's dir; every
stage stamps input/output sha256 (`_input_stamp`/`_output_stamp`), so
`comparison.json` carries the full provenance chain. The only
non-OpenROAD-produced intermediate is `picorv32.place.def` (grus-eda);
everything downstream is pinned-image OpenROAD/TritonCTS.

## Files

- `tests/designs/picorv32/placement_probe.sh` — phase bodies +
  `write_cts_p_tcl`, `write_route_p_tcl`, `write_quality_tcl`,
  `write_analysis_tcls` (copied verbatim modulo tokens).
- `tests/designs/picorv32/emit_placement_probe.py` — `parse_cts_p`
  (step-B reimplementation), `parse_quality_leg`,
  `parse_routing_leg_p`, `build_analysis_leg_p`, Part-2 aggregators,
  baseline arithmetic, census emission.
- `tests/designs/picorv32/runs/placement-probe/` — all captures
  (gitignored).
