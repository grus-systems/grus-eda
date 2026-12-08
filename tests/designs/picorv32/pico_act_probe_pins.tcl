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
