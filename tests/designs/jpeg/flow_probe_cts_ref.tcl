# flow_probe_cts_ref.tcl — deterministic in-probe TritonCTS generation for
# the jpeg flow-composition probe. jpeg has no committed post-CTS DEF, so the
# reference chain's CTS leg is produced here, inside the pinned
# ghcr.io/librelane/librelane:3.0.16 container, exactly once per probe run.
#
# Recipe provenance: tests/designs/generate_cts_ref.sh step A verbatim modulo
# paths — same reads, same clock_tree_synthesis line, same repair_clock_nets,
# same set_wire_rc -layer met2 + estimate_parasitics -placement, same report
# surface, same inserted-instance census, same clock-net HPWL + scalars file,
# same write_def + exit. Steps B (JSON assembly) and C (the cts.sta.reference
# golden) are not reproduced: the probe emitter parses the transcript and the
# census/scalar files directly (reference_measured — no committed oracle).
#
# Runs as: openroad -no_init -no_splash flow_probe_cts_ref.tcl
# (invoked by flow_probe.sh chain-ref with cwd /work/tests/designs/jpeg).
# Reads only the pinned jpeg.placed.def + jpeg.sdc; writes only under
# runs/flow-probe/chain-ref/. Never mutates committed artifacts.
#
# read_sdc uses plain committed jpeg.sdc, NOT a propagated-clock variant:
# set_propagated_clock inside CTS input would be circular (the tree does not
# exist yet). Every post-CTS consumer reads the derived propagated SDC.

read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def /work/tests/designs/jpeg/jpeg.placed.def
read_sdc /work/tests/designs/jpeg/jpeg.sdc

set block [ord::get_db_block]
foreach inst [$block getInsts] { set pre([$inst getName]) 1 }

clock_tree_synthesis -root_buf sky130_fd_sc_hd__clkbuf_16 -buf_list "sky130_fd_sc_hd__clkbuf_8 sky130_fd_sc_hd__clkbuf_4 sky130_fd_sc_hd__clkbuf_2" -wire_unit 20
repair_clock_nets
set_wire_rc -layer met2
estimate_parasitics -placement

report_cts_config
report_cts
report_clock_skew -setup -digits 6
report_clock_skew -hold -digits 6
set wcs_setup [worst_clock_skew -setup]
set wcs_hold [worst_clock_skew -hold]

# report_clock_skew prints only the worst skew pair, so max/min insertion
# delay is collected per pin here: the propagated rise arrival at every
# register clock pin (the active edge — fall arrivals sit a half-period out
# and are not the insertion delay), max corner, matching the -setup skew
# surface.
set_propagated_clock [get_clocks *]
set lat_max -1.0
set lat_min 1.0e9
set sink_pins 0
foreach cell [all_registers] {
    foreach p [get_pins -of $cell] {
        if {[get_property $p is_clock] == 1} {
            incr sink_pins
            set a [get_property $p arrival_max_rise]
            if {$a > $lat_max} { set lat_max $a }
            if {$a < $lat_min} { set lat_min $a }
        }
    }
}

# Inserted-instance census: master + output-net ITerm count (unconnected
# output reads as the literal object NULL; fanout <= 1 is the dummy-load
# classifier).
set fp [open "/work/tests/designs/jpeg/runs/flow-probe/chain-ref/cts_census.txt" "w"]
foreach inst [$block getInsts] {
    if {[info exists pre([$inst getName])] == 0} {
        set outfan 0
        foreach it [$inst getITerms] {
            if {[[$it getMTerm] getIoType] eq "OUTPUT"} {
                set n [$it getNet]
                if {$n ne "NULL"} { set outfan [llength [$n getITerms]] }
            }
        }
        puts $fp "[$inst getName] [[$inst getMaster] getName] $outfan"
    }
}
close $fp

# Every net attached to an inserted instance is on the clock tree: the root
# net through the root buffer's input, the subnets between buffers, and the
# leaf nets to the sinks and dummy loads.
array set is_clk_net {}
foreach inst [$block getInsts] {
    if {[info exists pre([$inst getName])] == 0} {
        foreach it [$inst getITerms] {
            set n [$it getNet]
            if {$n ne "NULL"} { set is_clk_net([$n getName]) 1 }
        }
    }
}
set clk_hpwl_dbu 0
set signal_nets 0
foreach net [$block getNets] {
    if {[$net isSpecial] == 0} {
        incr signal_nets
        if {[info exists is_clk_net([$net getName])]} {
            set bbox [$net getTermBBox]
            incr clk_hpwl_dbu [expr {[$bbox xMax] - [$bbox xMin] + [$bbox yMax] - [$bbox yMin]}]
        }
    }
}
set clock_net_count [llength [array names is_clk_net]]

set fp [open "/work/tests/designs/jpeg/runs/flow-probe/chain-ref/cts_scalars.tcl" "w"]
puts $fp "set def_components [llength [$block getInsts]]"
puts $fp "set def_signal_nets $signal_nets"
puts $fp "set wcs_setup $wcs_setup"
puts $fp "set wcs_hold $wcs_hold"
puts $fp "set lat_max $lat_max"
puts $fp "set lat_min $lat_min"
puts $fp "set sink_pins $sink_pins"
puts $fp "set clock_net_hpwl_dbu $clk_hpwl_dbu"
puts $fp "set clock_net_count $clock_net_count"
close $fp

write_def /work/tests/designs/jpeg/runs/flow-probe/chain-ref/jpeg.cts.def
exit
