# Acceptance — drt-provisional-attach

- [ ] Provisional attach gated exactly on `!hard &&
      mode == OccMode::Enabled`; `OccMode::Disabled` and the hard
      iteration are byte-identical to pre-change behavior.
- [ ] Clean candidates strictly precede provisional ones across the
      pooled Proj+Access list (prove-it-red: a cheap-scoring
      provisional candidate never beats a clean one); `Proj` wins
      score ties.
- [ ] Safety invariant pinned: every provisional attach produces ≥1
      `prov`/`prov_pins` collision at commit and the attaching net
      re-queues; no provisional attach reaches emit unresolved.
- [ ] Tried-set discipline: immovable (`Obs`/`ObsPin`) refusals
      consume tries; `ClosureResult::Reject` consumes the painted
      candidate's try; foreign-hit evaluation alone consumes none.
- [ ] `neg_attach_stub` re-measured via `drt::probe` on picorv32
      before/after — the class count and the negotiation share are
      recorded in the results entry; new residual classes named.
- [ ] Unrouted census, `route_ms`, peak RSS on gcd + picorv32
      recorded; hard-iteration wall time noted (serial mode).
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass; goldens regenerated via committed scripts.
- [ ] `docs/results.md` dated entry + `docs/e6-drt.md` /
      `docs/status.md` in step.
