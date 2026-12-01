# Acceptance — drt-wave-steer

- [ ] Design doc (in `kurena/tasks/drt-wave-steer/design/`)
      specifies the attach-pricing mechanism inside wave search:
      where the price enters (`NetAdj`/`extend_once` or named
      alternative), determinism argument, cost model, and
      interaction with `res_hist`/provisional attach.
- [ ] Implemented per design; `test_net_graph_rebuild_identity`
      and rayon/determinism pins hold.
- [ ] gcd + picorv32 measured: unrouted census, `route_ms`,
      `iter_prov`/`iter_progress` tails, peak RSS; `drt::probe`
      re-run with negotiation-share delta and any new residual
      classes named.
- [ ] Honest posture: default-on only if evidence supports it;
      opt-in/negative result reported with numbers otherwise.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
