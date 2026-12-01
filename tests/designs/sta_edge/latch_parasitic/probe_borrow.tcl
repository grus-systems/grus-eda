read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def /work/tests/designs/sta_edge/latch_parasitic/latch_parasitic.def
read_sdc /work/tests/designs/sta_edge/latch_parasitic/propagated.sdc
puts "===== VERTEX ARRIVALS (max/min over transitions) ====="
foreach pn {u_la0/Q u_la1/Q u_la2/Q u_la3/Q u_lb0/Q u_lb1/Q u_lb2/Q u_lb3/Q u_lc0/Q u_lc1/Q u_lc2/Q u_lc3/Q u_lc4/Q u_la3/D u_la2/D u_lc4/D u_lc3/D u_lc2/D u_fb0/D u_fa0/D u_fa1/D u_ffn/D} {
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
puts "===== PER-ENDPOINT MAX PATHS (slack arr req pol) ====="
foreach ep {u_lc0/D u_lc1/D u_lc2/D u_lc3/D u_lc4/D u_fb0/D u_la0/D u_la1/D u_la2/D u_la3/D u_fa0/D u_fa1/D u_ffn/D} {
  puts "########## $ep ##########"
  set paths [find_timing_paths -path_delay max -to [get_pins $ep] -endpoint_path_count 8 -group_path_count 100000]
  foreach p $paths {
    puts "  slack=[sta::time_sta_ui [$p slack]] arr=[sta::time_sta_ui [$p data_arrival_time]] req=[sta::time_sta_ui [$p data_required_time]] pol=[$p end_transition]"
  }
}
exit
