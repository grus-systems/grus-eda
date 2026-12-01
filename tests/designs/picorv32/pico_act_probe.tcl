read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def /work/tests/designs/picorv32/picorv32.placed.def
read_sdc /work/tests/designs/picorv32/picorv32.sdc
foreach p {_10048_/Q _10048_/D _09872_/A _09872_/X _10079_/Q _10079_/D _09903_/X _08242_/A0 _08242_/X _07407_/A0} {
    puts "ACT $p [get_property [get_pin $p] activity]"
}
