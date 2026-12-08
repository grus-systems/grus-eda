# probe — the pin-list-driven OpenSTA activity probe and the golden

## 1. Probe script — `tests/designs/picorv32/pico_act_probe_pins.tcl` (new)

A sibling of the committed `pico_act_probe.tcl`, which stays
untouched: that file is the frozen record of the 2026-12-01
unknown-net-semantics measurement (its hardcoded pin set, quoted in
`docs/results.md`). The new probe is file-driven — **no hardcoded
pin names** (acceptance requirement).

```tcl
# Per-pin OpenSTA activity probe for the n7-activity-golden sample.
# Reads inst/pin names (column 1) from pico_act_pins.tsv — the
# committed deterministic giant-SCC sample (design/sampling.md).
# Emits "ACT <pin> <density> <P(1)> <source>" per pin, or
# "ACT <pin> ERROR <msg>" when get_pin/get_property fails; the
# generator treats any ERROR row as a loud failure.
read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def /work/tests/designs/picorv32/picorv32.placed.def
read_sdc /work/tests/designs/picorv32/picorv32.sdc
set fh [open /work/tests/designs/picorv32/pico_act_pins.tsv r]
while {[gets $fh line] >= 0} {
    set pin [lindex [split $line \t] 0]
    if {$pin eq "" || $pin eq "pin" || [string index $pin 0] eq "#"} continue
    if {[catch {get_property [get_pin $pin] activity} v]} {
        puts "ACT $pin ERROR $v"
    } else {
        puts "ACT $pin $v"
    }
}
close $fh
```

Notes:

- The read preamble is byte-identical to `pico_act_probe.tcl` — same
  PDK paths, same DEF/SDC — so the golden measures exactly the
  session the earlier probe measured.
- `get_property [get_pin $pin] activity` returns
  `<density/s> <P(1)> <source>` (measured semantics, `docs/results.md`
  2026-11-21 N7 entry). `catch` keeps one bad pin from aborting the
  run; the ERROR marker makes the failure visible in the golden
  parse (which rejects it — §3).
- Manifest column 1 is the only field consumed; extra columns are
  ignored. Header/blank/`#` lines are skipped.
- Tcl fed as a file argument (`openroad ... <file.tcl>`), never
  stdin — AGENTS.md §7 rule 3 (`!` history expansion).

## 2. Container invocation (host)

Same route as every committed probe/golden script: Colima up
(`mise exec docker-cli@latest colima@latest lima@latest -- colima
start --memory 12 --cpu 8`), then the dual-mode
`generate_activity_ref.sh` re-executes itself inside
`ghcr.io/librelane/librelane:3.0.16` with `/work` = repo root and
`/pdk` = `$PDK_ROOT` (default `~/.ciel`). Manual equivalent:

```sh
docker run --rm -u "$(id -u):$(id -g)" \
  -v "$PWD:/work" -v "$HOME/.ciel:/pdk" -e PDK_ROOT=/pdk \
  -w /work ghcr.io/librelane/librelane:3.0.16 \
  openroad -no_init -no_splash -exit \
  /work/tests/designs/picorv32/pico_act_probe_pins.tcl \
  > /tmp/n7ag-probe-run1.txt 2>&1
```

(`openroad` is the entry point; `sta` would also work — the probe
uses only read/`get_property` commands common to both. The existing
probes all use `openroad`; stay consistent.)

**Precondition (loud-fail)**: `picorv32.placed.def` is gitignored
(> 1 MB). `generate_activity_ref.sh` checks for it and exits 1 with
"run `tests/designs/picorv32/generate_ref.sh` first" — never skips.

## 3. `generate_activity_ref.sh` (committed)

Mirrors `tests/designs/microbench/generate_activity_ref.sh`'s
dual-mode structure (host detects non-container → `docker run`
itself → `exit 0`; container path continues). Inside the container:

1. Assert `picorv32.placed.def` + `picorv32.sdc` +
   `pico_act_pins.tsv` exist (loud `exit 1` otherwise).
2. Run the probe **twice** → `/tmp/n7ag-probe-{1,2}.txt`.
3. Extract `grep '^ACT ' ` from each → `cmp` — **determinism gate**;
   a diff aborts the script non-zero (record both runs in
   `docs/results.md` either way).
4. Python3 parse (heredoc, same style as the mba generator): build
   `{"sessions": {"default": {"activity": {<pin>: {"density": f,
   "prob": f, "source": s}}}}}` — the exact microbench golden
   schema. Assertions before writing:
   - zero `ERROR` rows;
   - pin set == manifest column-1 set, exactly (count + membership);
   - every `density`/`prob` parses as finite float.
   Write `tests/designs/picorv32/picorv32.activity.reference.json`
   (indent=2, sort_keys — same emitter conventions as
   `mba.activity.reference.json`).

All golden numbers are parsed from tool output — nothing
hand-typed (AGENTS.md §2).

## 4. The committed golden

`tests/designs/picorv32/picorv32.activity.reference.json` —
`{"sessions": {"default": {"activity": {...48 pins...}}}}`, well
under 1 MB. It is a **record artifact**, not test-consumed (a
consumer would require a `crates/` test, out of scope — see
`overview.md` non-goals). Regeneration command, documented in
`tests/designs/README.md` (picorv32 bullet) and the script header:

```sh
bash tests/designs/picorv32/generate_activity_ref.sh
```

(requires Colima + `~/.ciel` PDK + `picorv32.placed.def` from
`generate_ref.sh`; ~1–2 min — DEF/LEF/lib parse dominates).

## Files

- `kurena/tasks/n7-activity-golden/design/` — this document set.
- `tests/designs/picorv32/pico_act_probe_pins.tcl` — new.
- `tests/designs/picorv32/generate_activity_ref.sh` — new.
- `tests/designs/picorv32/picorv32.activity.reference.json` — new,
  committed (< 1 MB).
- `tests/designs/README.md` — regeneration docs (edited).
