// Latch-pipeline array for the STA scale bench (tests/designs/latchscale).
//
// W independent lanes x D feed-forward stages. Stage s of lane l is a
// transparent latch whose D input is a small combinational cone over
// stage s-1's Q in the same lane; stage 0 samples the lane's input.
// Data flows strictly stage s -> s+1 inside a lane: there are no
// cross-lane edges and no wrap-around, so the netlist is acyclic by
// construction. The STA engine rejects cyclic latch logic
// (docs/status.md), so do not turn this into a ring.

module latchpipe #(
    parameter W = 4,
    parameter D = 4
) (
    input  wire        clk,
    input  wire [W-1:0] din,
    output wire [W-1:0] dout
);
    genvar l, s;

    generate
    for (l = 0; l < W; l = l + 1) begin : lane
        reg  [D-1:0] q;
        wire [D-1:0] d;

        // Stage-0 D: input-side depth is a buf (even lanes) or an
        // inverter (odd lanes); yosys folds constant-only cones to wires.
        assign d[0] = (l & 1) ? ~din[l] : din[l];

        for (s = 1; s < D; s = s + 1) begin : cone
            if (s == 1) begin : c2
                // Two operands (q[0], din[l]); (l + s) & 3 picks the gate.
                assign d[s] = ((l + s) & 3) == 0 ? (q[0] ^ din[l])
                            : ((l + s) & 3) == 1 ? (q[0] & din[l])
                            : ((l + s) & 3) == 2 ? (q[0] | din[l])
                            : ~(q[0] & din[l]);
            end else begin : c3
                // Three operands (q[s-1], q[s-2], din[l]); (l + s) % 6
                // picks the cone. Single-gate cones dominate so the
                // latch share of the cell census stays >= ~40 %.
                assign d[s] = ((l + s) % 6) == 0 ? (q[s-1] ^ q[s-2])
                            : ((l + s) % 6) == 1 ? (q[s-1] & q[s-2])
                            : ((l + s) % 6) == 2 ? (din[l] ? q[s-1] : q[s-2])
                            : ((l + s) % 6) == 3 ? ((q[s-1] | q[s-2]) ^ din[l])
                            : ((l + s) % 6) == 4 ? ~(q[s-1] & din[l])
                            : (q[s-1] ^ q[s-2] ^ din[l]);
            end
        end

        // One transparent latch per stage bit (vector assign — a
        // procedural for-loop is not unrolled by proc_dlatch). Enable
        // polarity alternates by lane parity so the mapped netlist
        // carries both dlxtp-class (GATE) and dlxtn-class (GATE_N) cells.
        if (l & 1) begin : latch_n
            always_latch begin
                if (!clk) q <= d;
            end
        end else begin : latch_p
            always_latch begin
                if (clk) q <= d;
            end
        end

        assign dout[l] = q[D-1];
    end
    endgenerate
endmodule
