# Acceptance: pdk-gf180-flow-integration-probe

- [ ] `tests/designs/gf180mcu/flow_integration_probe.sh` and `emit_flow_integration_probe.py` implement the six phases (artifacts / chain-ours / route-ours / chain-ref / analyze / compare+census) with the capture-invalidation discipline of the existing probes: a failed or re-run phase never leaves stale downstream evidence.
- [ ] The chain-ours leg is genuinely composed: CTS consumes the grus-eda `place` output from the same run, and the guide is generated from the post-CTS design — evidenced by input hashes/artifacts in the capture, not by assertion.
- [ ] The committed `flow_integration_probe_census.json` is emitted by the committed pipeline run as written; every number traces to a capture under `runs/flow-integration-probe/`.
- [ ] Both routing legs run inside the pinned container `ghcr.io/librelane/librelane:3.0.16`; the analysis Tcl for both routed DEFs is identical modulo the DEF path; the parasitics command is recorded.
- [ ] The census records: per-stage completion matrix, DRC/antenna/via/wirelength censuses per chain, skew and WNS/TNS comparisons, the routed-vs-unrouted skew shift against the quality probe's committed values, `first_blocking_class` with verbatim evidence where not `none`, input provenance with hashes.
- [ ] No metric appears for a stage or chain that failed; missing sides are null with reasons.
- [ ] `docs/results/2026-12.md`, `docs/results.md`, and `tests/designs/README.md` are updated in the established formats.
- [ ] No production Rust, `Cargo.toml`, `Cargo.lock`, or existing harness/census files are modified; the diff stays inside the declared `## Files` list plus the ticket's spec/design docs.
- [ ] `cargo test --workspace --profile verify` and the clippy lane pass.
