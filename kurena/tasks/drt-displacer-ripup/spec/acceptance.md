# Acceptance — drt-displacer-ripup

- [ ] `bad` construction uses the displacer set (committers with
      ≥1 recorded `probe_collisions` hit) per §2.4; both-parties
      baseline still measurable for A/B.
- [ ] Step-0 AND `--res-hist-step 4` measured on gcd + picorv32:
      unrouted census, `iter_prov` tail shape, `route_ms`, peak
      RSS — before/after tables in `docs/results.md`.
- [ ] Commit-order bias and stranded-victim costs explicitly
      checked against the census/probe evidence; verdict stated.
- [ ] Ship posture (always-on / flag / res-hist-only / not at
      all) presented as a decision with data — default routing
      not changed silently.
- [ ] Determinism preserved; `cargo test --workspace --profile
      verify` and clippy `-D warnings` pass.
