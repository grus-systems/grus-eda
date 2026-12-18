# Acceptance: pdk-gf180-cts-quality-probe

- [ ] `tests/designs/gf180mcu/cts_quality_probe.sh` and `emit_cts_quality_probe.py` implement the four phases (artifacts / ours / analyze / compare+census) with the capture-invalidation discipline of the existing probes: a failed or re-run phase never leaves stale downstream evidence.
- [ ] The committed `cts_quality_probe_census.json` is emitted by the committed pipeline run as written, and every number in it traces to a capture under `runs/cts-quality-probe/`.
- [ ] The analyze leg runs the identical Tcl for both DEFs inside the pinned container `ghcr.io/librelane/librelane:3.0.16`, differing only in the DEF path; both captures include `check_placement`, worst clock skew setup/hold, insertion latency, WNS/TNS.
- [ ] The census records: both skews + delta, both latency ranges, both legality violation counts, the analysis-only reference re-measurement next to the committed in-CTS values, both buffer censuses, input provenance with hashes, `first_blocking_class` with verbatim evidence where not `none`.
- [ ] The `inv_4`-for-`inv_6` substitution is recorded in the census.
- [ ] No metric appears for a leg whose analysis failed; missing sides are null with reasons.
- [ ] `docs/results/2026-12.md` has the comparison entry in the established format.
- [ ] No production Rust, `Cargo.toml`, `Cargo.lock`, or existing harness/census files are modified; the diff stays inside the declared `## Files` list plus the ticket's spec/design docs.
- [ ] `cargo test --workspace --profile verify` and the clippy lane pass.
