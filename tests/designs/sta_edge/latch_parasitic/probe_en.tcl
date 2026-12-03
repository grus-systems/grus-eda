read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def /work/tests/designs/sta_edge/latch_parasitic/latch_parasitic.def
read_sdc /work/tests/designs/sta_edge/latch_parasitic/propagated.sdc
puts "===== from u_lb2 all max ====="
report_checks -path_delay max -from [get_cells u_lb2] -format full -endpoint_path_count 8 -group_path_count 100000 -digits 6
puts "===== from u_la3 all max ====="
report_checks -path_delay max -from [get_cells u_la3] -format full -endpoint_path_count 8 -group_path_count 100000 -digits 6
exit
