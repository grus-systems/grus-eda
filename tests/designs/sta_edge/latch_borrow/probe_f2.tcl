read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def /work/tests/designs/sta_edge/latch_borrow/latch_borrow.def
read_sdc /work/tests/designs/sta_edge/latch_borrow/delay_ln.sdc
puts "===== u_f2/D max ====="
report_checks -path_delay max -to [get_pins u_f2/D] -format full -endpoint_path_count 6 -group_path_count 100000 -digits 6
puts "===== u_lp/D max ====="
report_checks -path_delay max -to [get_pins u_lp/D] -format full -endpoint_path_count 6 -group_path_count 100000 -digits 6
exit
