# Acceptance: pico-flow-integration-probe

- [ ] `tests/designs/picorv32/flow_integration_probe.sh` and `emit_flow_integration_probe.py` implement the six phases (artifacts / chain-ours / route-ours / chain-ref / analyze / compare+census) with capture invalidation: a failed or re-run phase never leaves stale downstream evidence.
- [ ] chain-ours is genuinely composed: CTS consumes the same run's grus-eda `place` output, and the guide is generated from the legalized post-CTS design — evidenced by captured artifacts and hashes, not assertion.
- [ ] Both chains contain exactly one `detailed_placement` step between CTS and routing with per-chain displacement censuses in the capture.
- [ ] The committed `flow_integration_probe_census.json` is emitted by the committed pipeline run as written; every number traces to a capture under `runs/flow-integration-probe/`.
- [ ] The census records: completion matrix, per-stage runtimes, HPWL comparison, CTS census vs committed reference values, displacement censuses, DRC/antenna/via/wirelength per chain, skew and WNS/TNS with deltas, skew shift per chain, `first_blocking_class` with verbatim evidence where not `none`, input provenance with hashes.
- [ ] No metric appears for a failed stage or chain; missing sides are null with reasons.
- [ ] `docs/results/2026-12.md`, `docs/results.md`, `tests/designs/README.md` updated; measured runtimes in `docs/benchmarks.md` only if actually captured.
- [ ] No production Rust, `Cargo.toml`, `Cargo.lock`, or existing harness/census/golden files modified; diff stays inside the declared `## Files` list plus the ticket's spec/design docs.
- [ ] `cargo test --workspace --profile verify` and the clippy lane pass.
