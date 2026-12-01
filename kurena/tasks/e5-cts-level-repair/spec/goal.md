# e5-cts-level-repair: per-pin level-shift + dummy-load repair

`cts-pin-balance` closed E5 criterion 1 (skew) on picorv32 —
38.343 vs 36.209 ps — but `docs/e5-cts.md` names what remains:
a per-pin *level* shift (our insertion range 0.719–0.758 ns vs
ref 0.758–0.794 ns, worst per-pin diff ~68 ps at the fast end,
`clknet_50_clk` sinks), criterion-3 endpoint fields still outside
floor (`mem_wdata[11].max_slack_ns` 72.5 ps, `tns_max` 2.52 ns),
and dummy-load repair (`repair_clock_nets`-class work) is
unimplemented. The `_1145x` reset-launched engine axis (≤ ~94 ps,
E3.5 cell-stage regime) is **out of scope** — name it, don't fix
it here.

## Scope

1. **Design first.** Write the repair mechanism into the task
   design docs: what "level shift" repair means physically
   (fast sinks need *more* delay — dummy loads on sink pins,
   detour/buffer-count rebalancing toward the slow end, or
   `clkbuf_16`-class sizing breadth per `docs/e5-cts.md` §5);
   how it interacts with the existing depth-balanced constructor
   and the §2.8 retarget pass; determinism; and the cost model
   (CTS runtime must stay practical on picorv32).
2. **Implement** per that design. `DesignDb` mutation API and
   the propagated-clock STA scoring path are the existing
   infrastructure.
3. **Measure honestly** on gcd + picorv32: criterion-3
   per-endpoint fields before/after (worst abs slack, `tns_max`,
   the `mem_wdata[11]` field), insertion-delay criterion 2 must
   stay met, skew criterion 1 must stay met, census/HPWL
   informational lines. If the residual shrinks but does not
   vanish, name exactly what remains and why — a partial repair
   with honest numbers beats a claimed close.

## Files

- `crates/grus-eda-core/src/cts/` (tree build, balance/repair
  passes, sink analysis)
- `crates/grus-eda-core/tests/` (CTS e2e/decomposition tests)
- `docs/e5-cts.md`, `docs/results.md`
