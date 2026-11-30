read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def /work/tests/designs/gcd/gcd.placed.def
read_sdc /work/tests/designs/gcd/gcd.sdc
puts "PROBE cells=[llength [sta::all_cells]]"
puts "PROBE pins=[llength [sta::all_pins]]"
puts "PROBE nets=[llength [sta::all_nets]]"
set c [lindex [sta::all_cells] 0]
puts "PROBE cell0=$c"
puts "DONE"
