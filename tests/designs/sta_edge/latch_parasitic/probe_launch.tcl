# sta-launch-pairing probe (OpenSTA reference, scratch — not a golden input).
# Run per mode: LP_SPEF=0|1 openroad -no_init -no_splash probe_launch.tcl
# Sections: B.3 Q-pin vertex arrivals (both modes), B.1 min-side
# report_checks per named endpoint (both modes), B.2 max-side
# report_checks at the off-cone endpoints (both modes — zero-wire max
# detail was missing startpoint/skew fields in probe_borrow.txt).

read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def /work/tests/designs/sta_edge/latch_parasitic/latch_parasitic.def
read_sdc /work/tests/designs/sta_edge/latch_parasitic/propagated.sdc
set spef $env(LP_SPEF)
if {$spef eq "1"} {
    read_spef /work/tests/designs/sta_edge/latch_parasitic/latch_parasitic.spef
}
puts "===== MODE spef=$spef ====="

puts "===== VERTEX ARRIVALS (per-vertex max/min) ====="
foreach pn {u_lb2/Q u_lb3/Q u_lc3/Q u_lc4/Q u_la2/Q u_lb1/Q u_la0/Q u_lb0/Q u_lb3/D u_lb1/D u_lc4/D u_la2/D u_fa0/D u_fa1/D u_fb0/D} {
  set pin [get_pins $pn]
  if {$pin eq ""} { puts "$pn: none"; continue }
  set out ""
  foreach v [$pin vertices] {
    catch {set a [sta::time_sta_ui [$v arrival max]]} a
    catch {set b [sta::time_sta_ui [$v arrival min]]} b
    append out "  max=$a min=$b"
  }
  puts "$pn$out"
}
puts ""

puts "===== MIN PATHS (report_checks -path_delay min -format full) ====="
foreach ep {u_lb3/D u_lb1/D u_lc4/D u_la2/D} {
  puts "########## MIN $ep ##########"
  if {[catch {
    report_checks -path_delay min -to [get_pins $ep] -format full \
        -endpoint_path_count 8 -group_path_count 100000 -digits 6
  } err]} {
    puts "report_checks -to failed: $err"
  }
}
puts ""

puts "===== MAX PATHS (report_checks -path_delay max -format full) ====="
foreach ep {u_fa0/D u_fa1/D u_fb0/D u_la2/D u_lb3/D u_lc4/D u_lb1/D} {
  puts "########## MAX $ep ##########"
  if {[catch {
    report_checks -path_delay max -to [get_pins $ep] -format full \
        -endpoint_path_count 8 -group_path_count 100000 -digits 6
  } err]} {
    puts "report_checks -to failed: $err"
  }
}
exit
