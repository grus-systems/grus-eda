# Routing — `route-ours` (read_guides + detailed_route) and `chain-ref` (global_route + detailed_route)

Two container phases, each one OpenROAD process in
`ghcr.io/librelane/librelane:3.0.16` running a
generated Tcl. Both legs share the **identical
routing surface** — same `set_routing_layers`, same
`set_global_routing_layer_adjustment`, same
`detailed_route -output_drc`, same `check_antennas
-report_file`, same `write_def` tail — differing only
in where the guides come from (Q3/Q4: does
OpenROAD's router complete on each chain's post-CTS
design, and how do the results compare).

Both legs stage a **byte-copy** of their input DEF
inside this probe's scratch (`matches_source`
recorded) — the `cts_quality_probe.sh` staging
rationale applies: outputs must land in this probe's
tree, each leg gets an identical DEF basename, and
the staged copy is a hash-checkable composition link.

| Leg | Input DEF (staged at `…/gcd.cts.def`) | Guide source |
|---|---|---|
| `route-ours` | `chain-ours/cts/gcd.cts.def` — grus-eda's own post-CTS DEF (`write_def_full` output) | `read_guides` on `chain-ours/route/gcd.ours.guide` (grus-eda `route --guide-out`) |
| `chain-ref` | `runs/cts-probe/ref/gcd.cts.def` — committed TritonCTS post-CTS DEF (staged copy at `chain-ref/gcd.cts.def`) | `global_route -guide_file` **in-process** — emits `chain-ref/gcd.chain-ref.guide` for the guide census |

## Shared Tcl surface (adapted from `drt_probe.sh`)

The DRT marker/record grammar is reused verbatim so
`emit_drt_probe`'s log parser (`parse_log`) applies
unchanged — `parse_log(text, variant)` with
`variant="delegated"` for `route-ours` (its FIRST_PHASE
is `read_guides`) and `variant="baseline"` for
`chain-ref` (its FIRST_PHASE is `global_route`). Both
legs emit:

- `DRT-SURFACE` ×4 — read_def DRT-related state dumps
  (verbatim block from `drt_probe.sh`: design name,
  number of nets/instances, routing layers).
- `DRT-PROBE <name> <rc> <msg>` — the bare
  `check_antennas` probe run **before** routing; on
  gf180mcuD it must error (ANT-0008-class: antenna
  checking requires routed nets) — verbatim evidence,
  never assumed.
- `DRT-BEFORE <stage>` / `DRT-TIME <stage>_ms <n>`
  pairs around every stage → per-stage runtimes,
  `phase_split_status`, `phases_completed`.
- `DRT-FATAL <stage> <msg>` on catch.

### `route-ours/route_ours.tcl`

```
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@CTS_DEF@"          # staged chain-ours post-CTS DEF
read_sdc "@SDC@"

<DRT-SURFACE / DRT-PROBE block — verbatim from drt_probe.sh>

set_routing_layers -signal Metal2-Metal5
set_global_routing_layer_adjustment Metal2-Metal5 0.3

DRT-BEFORE read_guides
read_guides "@GUIDE@"          # chain-ours/route/gcd.ours.guide
DRT-TIME read_guides_ms …

DRT-BEFORE detailed_route
detailed_route -output_drc "@DRC_RPT@" -verbose 0
DRT-TIME detailed_route_ms …

DRT-BEFORE check_antennas
check_antennas -report_file "@ANT_RPT@"
DRT-TIME check_antennas_ms …

write_def "@ROUTED_DEF@"        # route-ours/gcd.drt.ours.def
exit
```

Deliberate deviations from `drt_probe.sh delegated`:
the staged DEF is post-CTS (clock tree present —
`signal_nets` census counts clock nets too, recorded
as data); no `read_liberty` (routing doesn't consume
it — same as drt_probe).

### `chain-ref/chain_ref.tcl`

```
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@CTS_DEF@"          # staged committed TritonCTS DEF
read_sdc "@SDC@"

<DRT-SURFACE / DRT-PROBE block — identical>

set_routing_layers -signal Metal2-Metal5
set_global_routing_layer_adjustment Metal2-Metal5 0.3

DRT-BEFORE global_route
global_route -verbose -allow_congestion -guide_file "@GUIDE@"
DRT-TIME global_route_ms …     # guide → chain-ref/gcd.chain-ref.guide

DRT-BEFORE detailed_route
detailed_route -output_drc "@DRC_RPT@" -verbose 0
DRT-TIME detailed_route_ms …

DRT-BEFORE check_antennas
check_antennas -report_file "@ANT_RPT@"
DRT-TIME check_antennas_ms …

write_def "@ROUTED_DEF@"        # chain-ref/gcd.drt.ref.def
exit
```

`global_route` flags are the congestion probe's
committed reference surface verbatim
(`global_route -verbose -allow_congestion
-guide_file`) with the same layer settings — so the
ref guide is produced by the same OpenROAD command
the congestion probe measured on the unclocked DEF,
now on the clocked one. `-allow_congestion` means
`global_route` never aborts on congestion; DRC debt
surfaces in `detailed_route -output_drc` instead —
recorded, not hidden.

## Capture and parse

Each phase: host re-exec guard → `openroad -exit
<phase>.tcl` (or `-no_splash` equivalent matching
drt_probe.sh's invocation) → `openroad_drt.{command,
exit,runtime_s,log}` + `openroad.version.txt` +
`container_reexec.*`; failure-shaped captures on
re-exec failure. `skipped.txt` written (leg-level)
when the staged input DEF is absent — e.g.
`route-ours` skips when chain-ours cts didn't
complete; `chain-ref` skips when the committed
`gcd.cts.def` is absent/mismatched.

The emitter's variant parser produces per leg
(drt_probe `parse_variant` shape, adapted paths):

```
{ran, skip_reason, command, exit, runtime_s, log,
 surface, probe, fatal, times{stage→ms},
 phases_completed, phase_split_status,
 buckets (LOG_CODES census), warnings,
 drc_violations, antenna{net,pin,violations,
   report_lines, report},
 signal_nets{in_def, routed, unrouted},
 def_units_dbu, wirelength_um,
 vias{total, per_via_name, per_cut_layer,
      def_viarule},
 outputs{guide?, routed_def, drc_report,
         antenna_report},
 input_def{path,bytes,sha256,matches_source},
 parse_status, sub}
```

- `def_metrics`/`via_names_meaning`/`resolve_vias`
  run on the leg's **routed** output DEF — gf180
  VIARULE/cut-layer arithmetic reused by import.
- `signal_nets.in_def` is each leg's own input DEF's
  signal-net count — **different denominators**
  (ours post-CTS has clock subnets; ref post-CTS has
  TritonCTS's). Recorded per leg, labeled; the
  unrouted/remainder comparison across legs is
  descriptive, not a like-for-like delta.
- `drc_violations` = `-output_drc` report census;
  `antenna` = the `-report_file` verdicts (the
  post-route `check_antennas`, distinct from the
  pre-route `DRT-PROBE` bare call which must error).

## Guide outputs

- `route-ours` consumes `gcd.ours.guide` — P-GR
  format, `parse_guide_file` census → `guides.ours`.
- `chain-ref` emits `gcd.chain-ref.guide` via
  `-guide_file` — same parser → `guides.ref`,
  plus `compare_guides` overlap vs ours where net
  names allow (clock net names differ by
  construction — subset semantics recorded).
- Both compared against `guides.no_cts_committed`
  (congestion_probe_census.json) in `comparison.md`.
