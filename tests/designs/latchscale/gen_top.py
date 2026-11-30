#!/usr/bin/env python3
"""Emit the latchscale_<size> top-level wrapper for latchpipe.

Usage: gen_top.py <name> <W> <D> [inst_w] > latchscale_<name>.v

The wrapper exposes scalar ports in<l>/out<l> plus clk (the names the
latchscale.sdc wildcard selectors and counts file assume) and instantiates
latchpipe with the bus ports tied to them. The wrapper adds no logic:
each in<l> is a wire onto din[l], each out<l> a wire off dout[l].

inst_w (optional, default W) is the number of lanes per latchpipe
instance. W=64..256 synthesizes fine as a single instance, but the
yosys AST frontend's generate unrolling is superlinear in per-module
latch count: the 512x64 single-instance top sat in `read_verilog`
derive for >25 min (2026-12-01) while the same lane/stage counts as
256 instances of latchpipe #(.W(2)) finished synthesis in ~4 min.
Post-flatten it is the same feed-forward latch-array shape (cone
variety keys on the per-instance lane index, so patterns repeat every
inst_w lanes — immaterial for a scale bench).
"""

import sys


def main() -> None:
    name, w, d = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    iw = int(sys.argv[4]) if len(sys.argv) > 4 else w
    if w % iw != 0:
        raise SystemExit(f"W={w} not divisible by inst_w={iw}")
    n_inst = w // iw

    ports = ["    input  clk,"]
    ports += [f"    input  in{i}," for i in range(w)]
    ports += [f"    output out{i}{',' if i < w - 1 else ''}" for i in range(w)]
    print(f"module {name} (")
    print("\n".join(ports))
    print(");")

    if n_inst == 1:
        print(f"    wire [{w - 1}:0] din, dout;")
        for i in range(w):
            print(f"    assign din[{i}] = in{i};")
        for i in range(w):
            print(f"    assign out{i} = dout[{i}];")
        print(f"    latchpipe #(.W({w}), .D({d})) u (")
        print("        .clk(clk),")
        print("        .din(din),")
        print("        .dout(dout)")
        print("    );")
    else:
        for k in range(n_inst):
            print(f"    wire [{iw - 1}:0] din{k}, dout{k};")
        for k in range(n_inst):
            for j in range(iw):
                g = k * iw + j
                print(f"    assign din{k}[{j}] = in{g};")
                print(f"    assign out{g} = dout{k}[{j}];")
        for k in range(n_inst):
            print(f"    latchpipe #(.W({iw}), .D({d})) u{k} (")
            print("        .clk(clk),")
            print(f"        .din(din{k}),")
            print(f"        .dout(dout{k})")
            print("    );")
    print("endmodule")


if __name__ == "__main__":
    main()
