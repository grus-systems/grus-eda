# Reference + validation — OpenROAD Tcl and comparison rules

All OpenROAD work runs inside `ghcr.io/librelane/librelane:3.0.16`
as `openroad -no_init -no_splash <tcl-file>` (file argument, never
stdin). OpenSTA is GPL and is not used by this probe. The sky130
method is `tests/designs/gcd/generate_ref.sh` steps 3–4 plus the
`getTermBBox` HPWL loop (~lines 678–689); this probe adapts it to the
gf180mcuD paths and splits it into independent processes so a failure
in one leg cannot masquerade as another.

## Shared `getTermBBox` HPWL recompute

Used identically for the reference DEF and the grus-eda DEF. It is the
committed sky130 arithmetic: skip special nets, sum
`(xMax-xMin)+(yMax-yMin)` in integer DBU over `getTermBBox`, and count
signal/special nets plus connected net pins (`ITerms + BTerms`).

```tcl
set block [ord::get_db_block]
set signal_nets 0
set special_nets 0
set connected_net_pins 0
set hpwl_dbu 0
foreach net [$block getNets] {
    if {[$net isSpecial]} {
        incr special_nets
    } else {
        incr signal_nets
        incr connected_net_pins [expr {[llength [$net getITerms]] + [llength [$net getBTerms]]}]
        set bbox [$net getTermBBox]
        set dx [expr {[$bbox xMax] - [$bbox xMin]}]
        set dy [expr {[$bbox yMax] - [$bbox yMin]}]
        incr hpwl_dbu [expr {$dx + $dy}]
    }
}
set fp [open "<hpwl json>" "w"]
puts $fp "{"
puts $fp "  \"design\": \"gcd\","
puts $fp "  \"def\": \"<logical def name>\","
puts $fp "  \"hpwl_dbu\": $hpwl_dbu,"
puts $fp "  \"signal_nets\": $signal_nets,"
puts $fp "  \"special_nets\": $special_nets,"
puts $fp "  \"connected_net_pins\": $connected_net_pins"
puts $fp "}"
close $fp
exit
```

DBU is integer; `dbu_per_micron` (2000 for gf180mcuD) is only used for
narrative µm conversion, never for the comparison. The same Tcl body
is emitted twice with different `read_def`/JSON paths — the
comparison is only meaningful because the arithmetic is identical.

## 1. OpenROAD reference (`ref` phase, second process)

`ref/make_ref.tcl` — same inputs as sky130 step 4:

```tcl
read_liberty "<tt lib>"
read_lef "<nom tlef>"
read_lef "<cell lef>"
read_def "<canonical/gcd.floorplan.def>"
read_sdc "<runs/probe/final/sdc/gcd.sdc>"
puts "REF_GP_BEGIN"
global_placement -density 0.55
puts "REF_GP_END"
puts "REF_DPL_BEGIN"
detailed_placement
puts "REF_DPL_END"
write_def "<ref/gcd.ref.def>"
exit
```

The final SDC is loaded for parity with the committed method even
though global/detailed placement do not consume timing. Capture prefix
`openroad_ref`; `openroad.version.txt` records `openroad -version`
first line. Parse from `openroad_ref.log`:

- `Global placement finished at iteration (\d+)` → `gp_iterations`
- `Placement target density:\s+([0-9.]+)` → `target_density` (expect
  `0.5500`)
- the `Placement Analysis` block after `REF_DPL_BEGIN` (same regexes
  as validation below) → reference displacement/HPWL findings

If `openroad_ref.exit != 0` or `gcd.ref.def` is absent, the reference
leg failed; classification is `reference_generation` (see `census.md`).

## 2. Reference HPWL (`ref` phase, third process)

`ref/hpwl_ref.tcl` = shared `getTermBBox` body with
`read_lef <tlef>`, `read_lef <lef>`, `read_def <ref/gcd.ref.def>`,
JSON → `ref/hpwl_ref.json`. Capture prefix `openroad_hpwl_ref`.
This is a **separate** process from `make_ref.tcl` so the recompute
reads the DEF file OpenROAD wrote, not in-memory state.

## 3. grus-eda output validation (`validate` phase)

Two separate processes; neither writes a DEF back.

### 3a. `check_placement -verbose` + HPWL (`openroad_check.*`)

```tcl
read_lef "<tlef>"
read_lef "<lef>"
read_def "<probe/gcd.ours.def>"
puts "CHECK_BEGIN"
check_placement -verbose
puts "CHECK_END"
# … shared getTermBBox body → validate/hpwl_ours.json …
exit
```

`check_placement` does not move cells, so the HPWL recompute in the
same process is still before any detailed-placement mutation. Parse
`openroad_check.log`:

- Extract the `CHECK_BEGIN`…`CHECK_END` block.
- Violations = sum of all `check failed \((\d+)\)` counts inside the
  block (OpenROAD prints one `… check failed (N).` warning per failed
  check). If no `check failed` lines and `exit_code == 0` and no
  `ERROR`/`FATAL` lines → `violations = 0`, `violations_parsed = true`.
- If the block is absent, the DEF read failed (`Finished DEF file`
  missing), or error lines appear without parseable counts →
  `violations = null`, `violations_parsed = false`, keep
  `failure_lines`/excerpts. A parsed nonzero count or verbose per-cell
  lines are **findings**, not fixes.

### 3b. Separate `detailed_placement` (`openroad_dpl.*`)

```tcl
read_lef "<tlef>"
read_lef "<lef>"
read_def "<probe/gcd.ours.def>"
puts "DPL_BEGIN"
detailed_placement
puts "DPL_END"
exit
```

No `write_def`: the post-`detailed_placement` mutated placement is
**not** the grus-eda output. Parse the `Placement Analysis` block:

```
total displacement        676.2 u
average displacement        1.6 u
max displacement            7.0 u
original HPWL            6222.0 u
legalized HPWL           6808.0 u
delta HPWL                    9 %
```

Regexes (µm values are `f64`; `delta HPWL` may carry a sign):

- `total displacement\s+([0-9.]+)\s*u`
- `average displacement\s+([0-9.]+)\s*u`
- `max displacement\s+([0-9.]+)\s*u`
- `original HPWL\s+([0-9.]+)\s*u`
- `legalized HPWL\s+([0-9.]+)\s*u`
- `delta HPWL\s+([0-9.+-]+)\s*%`

Record `moved = (total_displacement_um > 0 or max_displacement_um >
0)` and `dpl_accepted = (exit_code == 0 and DPL_END present)`. Nonzero
movement or a nonzero delta is a measured finding (Q3), not a blocker
and not something to fix in this ticket. If the block cannot be
parsed, set `parse_status` accordingly and keep the log path.

## 4. HPWL comparison rules (`hpwl_comparison`)

Possible only when **both** `ref/hpwl_ref.json` and
`validate/hpwl_ours.json` exist and parse (`hpwl_dbu` integer +
net counts). If either is absent/unparsable, or the reference DEF was
never produced, `possible=false` and `first_blocking_class` is
`comparison_impossibility` unless an earlier stage already blocked.

When possible:

- `ours_hpwl_dbu`, `ref_hpwl_dbu` — the two `getTermBBox` recomputes.
- `diff_dbu = ours - ref` (signed integer DBU).
- `diff_percent = diff_dbu / ref_hpwl_dbu * 100` (signed; `null` when
  `ref_hpwl_dbu == 0`).
- `abs_percent = |diff_percent|`.
- `within_5pct = abs_percent <= 5.0` — the E2 measuring stick only;
  a miss is data, not a support claim or a bug to fix.
- Also record `signal_nets`/`special_nets`/`connected_net_pins` from
  both JSONs; a net-count mismatch means the two DEFs were not
  compared on the same net set and must be called out in the census
  basis (the comparison is still reported, flagged).

## 5. grus-eda stdout HPWL vs recompute (`stdout_hpwl`)

Separate from the ours-vs-reference comparison. Take the legalized
`final_hpwl_dbu` parsed from `grus-eda place` stdout
(`Legalization: … final_hpwl={} dbu …`) and subtract
`validate/hpwl_ours.json.hpwl_dbu`:

- `grus_final_hpwl_dbu`, `openroad_recompute_hpwl_dbu`,
  `diff_dbu = grus - openroad` (exact integer), `match = (diff_dbu ==
  0)`.
- If the stdout metric is missing/unparsed, set
  `parse_status="unavailable"` + `reason` (e.g., `legalization line
  absent`, `non-integer hpwl`) — the missing parse is classified here,
  not hidden. This does **not** by itself make `hpwl_comparison`
  impossible; the DEF recompute is the authoritative ours HPWL.
- Do not compare the GP-phase `final_hpwl={:.1}um` (pre-legalization,
  µm, `f32`) to the DBU recompute; record it only as GP telemetry.

## Failure classification (OpenROAD legs)

- Container/docker handoff failure → `environment_or_artifact_acquisition`,
  side `ours`.
- `read_lef`/`read_def`/`read_liberty`/`read_sdc` error in canonicalization
  → `canonicalization`; in `make_ref.tcl` → `reference_generation`;
  in validation Tcl → `openroad_legality_validation` (side `ours` —
  the DEF under test is ours even though the tool is OpenROAD).
- `global_placement`/`detailed_placement` command error in `make_ref.tcl`
  → `reference_generation`; in `dpl_validate.tcl` →
  `openroad_legality_validation` only when the DEF could not be read
  or the command errored before producing a parseable block; a
  successfully parsed nonzero displacement is **not** a failure.
- `hpwl_ref`/`hpwl_ours` Tcl failure → `comparison_impossibility`
  (evidence missing) unless an earlier blocker exists.
- Keyword matching is best-effort; the captured log excerpt is
  authoritative for review.
