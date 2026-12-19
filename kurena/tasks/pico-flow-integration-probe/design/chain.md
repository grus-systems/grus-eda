# pico-flow-integration-probe — Chain design

Two chains, each producing a routed DEF scored later by
`analyze` on identical Tcl. Composition evidence is the
sha256 link between each stage's `out_def` and the next
stage's input — recorded in `composition_hashes`.

## Chain ours (grus-eda + one OpenROAD legalization)

### Stage `place` — `emit chain-pre`, host

```
$GRUS_BIN place \
  --tlef $PDK/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef \
  --lef  $PDK/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef \
  --def  tests/designs/picorv32/picorv32.floorplan.def \
  --out-def runs/flow-integration-probe/chain-ours/place/picorv32.place.def \
  --target-density 0.55
```

- `--target-density 0.55`: matches picorv32
  `config.yaml PL_TARGET_DENSITY`, the reference
  `global_placement -density 0.55`, and the gf180 probe.
  Prior host runs used the 0.60 default — recorded as a
  deliberate decision in `overview.md`.
- Stage record `chain-ours/place/place.json`:
  `{argv, cwd, exit, runtime_ms (wall), metrics
  (parse_place_metrics: instance/net/HPWL/legality
  fields), stdout tail, stderr tail, input/output
  stamps}`.

### Stage `cts` — `emit chain-pre`, host

```
$GRUS_BIN cts \
  --tlef <nom.tlef> --lef <cell lef> \
  --lib  <sky130_fd_sc_hd__tt_025C_1v80.lib> \
  --def  chain-ours/place/picorv32.place.def \
  --sdc  tests/designs/picorv32/picorv32.cts.sdc \
  --def-out  chain-ours/cts/picorv32.cts.def \
  --report   chain-ours/cts/picorv32.cts.report.json
```

- **Zero flag overrides** — identical flag surface to
  `generate_cts_ours.sh` (the committed ours-side CTS
  invocation); sky130 defaults live in `CtsConfig`.
- Guard: runs only if `place` completed AND
  `sha256(cts --def) == sha256(place out_def)`; the
  mismatch case is recorded, not papered over.
- Stage record `chain-ours/cts/cts.json`: argv, exit,
  wall ms, parsed stdout metrics (parse_cts_stdout:
  buffers by master, sinks, depth, skew/latency
  spread), `parse_report_json` census merged in
  (`tree_buffers`, `dummy_loads`, `def_components`,
  `def_signal_nets`, `clock_net_hpwl`), composition
  link hashes.

### Container leg `chain-ours-dp` — shell phase, one OpenROAD process (+ two HPWL processes)

Runs only when cts completed. Three openroad
invocations, each with `.command`/`.exit`/`.runtime_s`/
`.log`/`.tcl` under `chain-ours/dp/`:

1. `openroad_dpl` — `dp_ours.tcl`:

   ```tcl
   read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
   read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
   read_def  /work/tests/designs/picorv32/runs/flow-integration-probe/chain-ours/cts/picorv32.cts.def
   puts "DP_BEGIN"
   detailed_placement
   puts "DP_END"
   write_def  /work/tests/designs/picorv32/runs/flow-integration-probe/chain-ours/dp/picorv32.cts.legalized.def
   catch {check_placement} msg
   puts "CHECK_PLACEMENT: $msg"
   exit
   ```

   - `detailed_placement` needs no SDC; the DEF carries
     the full netlist.
   - `write_def` is mandatory — downstream `route`
     consumes the *legalized* DEF (spec: "guide is
     generated from the legalized post-CTS design").
   - `check_placement` is caught and logged, not fatal —
     its verdict is evidence (gf180 lesson: post-CTS DEFs
     can fail legality checks).
   - Displacement census: the `DP_BEGIN`/`DP_END`-
     bracketed OpenROAD "Placement Analysis" block
     (total/average/max displacement, moved count) is
     parsed verbatim — same surface `placement_probe.sh`
     parses on gf180.
   - `chain-ours/dp/dp.json` stage record: dpl exit,
     runtime, parsed displacement block, check_placement
     verdict, `legalized.def` stamp.
2. `openroad_hpwl_ours` — `hpwl_ours.tcl`:

   ```tcl
   read_lef <techlef> ; read_lef <cell lef>
   read_def /work/.../chain-ours/place/picorv32.place.def
   puts [getTermBBox …]   # same getTermBBox HPWL expression
                          # as generate_ref.sh step 8
   exit
   ```

   Emits `hpwl_ours.json` (HPWL in dbu + µm). This is
   the like-for-like ours placement HPWL — the place
   stage's own reported HPWL may come from a different
   accounting surface.
3. `openroad_hpwl_ref` — identical Tcl on the committed
   `picorv32.placed.def` → `hpwl_ref.json`. Cross-checked
   against `picorv32.reference.json placed_hpwl_dbu`
   (202260808); a mismatch is recorded as a warning +
   `match:false`, not fatal — the committed oracle
   stands, but a divergent worktree placed.def must be
   visible.

The HPWL recomputes live in this phase because they are
the container-side measurement of the *pre-legalization*
placement surfaces; analyze is reserved for post-route.

### Stage `guide` — `emit chain-post`, host

```
$GRUS_BIN route \
  --tlef <nom.tlef> --lef <cell lef> \
  --def  chain-ours/dp/picorv32.cts.legalized.def \
  --guide-out chain-ours/route/picorv32.ours.guide
```

- No `--layer-adjust`/`--gcell-tracks` overrides —
  `GCellGrid::build` defaults (met1 0.30, met2–5 0.20)
  are the measuring stick (see `overview.md`).
- Guard: `sha256(route --def) == sha256(legalized.def)`;
  `guide` record carries guide sha256 + size.
- Stage record `chain-ours/route/route.json`: argv,
  exit, wall ms, parse_congestion_stdout metrics,
  guide stamp.

### Composition hash chain (ours)

```
floorplan.def sha → place.in_def
place.out_def sha  == cts.in_def sha      (link: place→cts)
cts.out_def sha    == dp.in_def sha       (link: cts→dp)
dp.legalized sha   == route.in_def sha    (link: dp→route)
route.guide sha    → route-ours.read_guides input
```

Any broken link → `composition_hashes.ours.links[]`
entry `{from,to,expected,actual,match:false}` and a
`composition` warning; `compare` surfaces it in
`first_blocking_class` ordering before stage metrics.

## Chain ref (pure OpenROAD)

Input: committed `picorv32.cts.def` — TritonCTS output
from `generate_cts_ref.sh picorv32` (253 inserted, depth
4, skew −0.034165 ns per `picorv32.cts.reference.json`).
Artifacts phase verified its component/net counts.

`chain-ref` phase (container, one openroad process,
`chain_ref.tcl`), marker-bracketed per stage:

```tcl
# ---- read_inputs ----
read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef     /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef     /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def     /work/.../chain-ref/picorv32.cts.def   # staged byte-copy
read_sdc     /work/tests/designs/picorv32/picorv32.cts.sdc
set_routing_layers -signal met1-met5 -clock met3-met5
set_global_routing_layer_adjustment met1 0.30
set_global_routing_layer_adjustment met2-met5 0.20

# ---- detailed_placement (one, same census as ours) ----
puts "DP_BEGIN"
detailed_placement
puts "DP_END"
write_def /work/.../chain-ref/picorv32.cts.legalized.def
catch {check_placement} msg
puts "CHECK_PLACEMENT: $msg"

# ---- global_route ----
puts "GR_BEFORE"
global_route -verbose -allow_congestion \
  -guide_file /work/.../chain-ref/picorv32.ref.guide \
  -congestion_iterations 100
puts "GR_TIME [ms]"

# ---- detailed_route / check_antennas / write_def ----
# identical tail to route-ours (see routing.md)
```

Decisions, recorded:

- **Staged byte-copies**: the two post-CTS container
  legs each read a staged DEF named identically —
  `route-ours/picorv32.cts.def` (copy of the ours
  legalized DEF) and `chain-ref/picorv32.cts.def` (copy
  of committed `picorv32.cts.def`) — the gf180
  identical-basename discipline, so `write_def` outputs
  (`picorv32.drt.ours.def` / `picorv32.drt.ref.def`)
  and SPEF names differ only by leg directory. Each
  staged copy's sha256 must equal its source's,
  recorded as `chains.{ours,ref}.input_def.
  {source,staged,match}`; the ref side additionally
  records the committed source path + hash for
  provenance.
- **`-congestion_iterations 100`**: not in the spec's flag
  list, added because it is the committed guide-for-DRT
  measuring stick — `generate_ref.sh` step 5c (the
  committed `picorv32.guide`) and `generate_drt_ref.sh`
  baseline both pass it. Without it OpenROAD's default
  applies and the ref guide is not comparable to the
  committed golden family.
- **Layer adjustments met1 0.30 / met2–5 0.20**: the
  "same signal band and layer adjustments
  `GCellGrid::build` applies by default" per
  `generate_ref.sh` 5c — identical to grus-eda route's
  implicit grid, so guide-vs-guide is symmetric.
- **`read_sdc` before `global_route`**: matches every
  committed routing harness prelude; routing itself is
  not timing-driven but the surface stays identical.
- **SDC everywhere = `picorv32.cts.sdc`** (propagated
  clock): the post-CTS constraint. `picorv32.sdc` is not
  consumed by any probe stage.
- The ref leg's `detailed_placement` writes
  `picorv32.cts.legalized.def` — kept as evidence (the
  spec requires "the same displacement census" and a
  legalized design state for symmetric downstream
  inputs).

### Chain ref stage records

Mirror gf180 exactly: the container phase writes raw
captures (`chain_ref.tcl`, `openroad_chain_ref.{command,
exit,runtime_s,log}`, per-stage `*_BEFORE`/`*_TIME`
markers in the log, the two DEFs + guide it produced);
`emit compare` parses all of it into
`comparison.json`. There is **no** `chain-ref` emit
subcommand — keep the emit surface at
`artifacts|chain-pre|chain-post|compare|census`.

## What "composed" means here (acceptance-critical)

The ours chain is *composed*, not a replay of prior
artifacts:

- `picorv32.cts.ours.def` / `.report.json` (Nov 23,
  gitignored, on `placed.def`) are **never read** by the
  probe. Fresh `place`→`cts`→`dp`→`route` outputs land
  under `runs/flow-integration-probe/` only.
- `runs/guide-check/picorv32.ours.guide` (the committed
  `picorv32.drt.ours.reference.json` delegated input) is
  likewise never read — the probe's ours guide is a new
  file on a *different* input (post-CTS legalized DEF).
- The committed `picorv32.guide` is read **only** as a
  provenance input for its descriptive guide census —
  it is on the pre-CTS `placed.def`, a different design
  state, and the census labels it `committed_reference`
  so nobody mistakes it for a chain output.
