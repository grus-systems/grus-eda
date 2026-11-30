# Acceptance — drt-res-hist

- [ ] `ResKey`/`ResHist`/`shape_cells` implemented per
      `docs/e6-negotiation.md` §2.1–2.2: `i32` `div_euclid` segs,
      half-open buckets, committed rects with square endcaps,
      `w/2 + s` band line lookup via `coords_*` `partition_point`.
- [ ] Read side: unconditional `res_hist` term in `edge_cost` for
      every covered cell, gated `!hard && mode == OccMode::Enabled`;
      blocked edges skip lookup; `OccMode::Disabled` output
      byte-identical to pre-change.
- [ ] Write side: `demand(h)` cell-intersection formula per foreign
      `Hit`, deterministic `BTreeSet` dedup, +1 per key per soft
      iteration; hard iteration neither reads nor updates.
- [ ] Plateau metric: `iter_prov` tails on gcd + picorv32 recorded
      before/after; descending/shrinking accepted, rising tail
      reported as the §2.4 escalation trigger.
- [ ] K2 sweep {4, 8, 16, 32} on gcd + picorv32: unrouted/route_ms
      table in the results entry with the chosen value.
- [ ] Determinism pin: route digest identical across thread counts.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass; goldens regenerated via committed scripts.
- [ ] `docs/results.md` dated entry + `docs/e6-drt.md` /
      `docs/status.md` in step.
