# acceptance: drt-jpeg-residual-census

- [ ] `test_unrouted_probe_jpeg` (+ s4 variant if needed)
      exists, is `#[ignore]`d like siblings, and reproduces
      the CLI jpeg route byte-identically (digest/xxh3 or
      DEF-hash evidence recorded).
- [ ] jpeg s4+displacer `capped@2` probe leg completes on
      HEAD (~4 h budget acknowledged) with committed `.log`
      extract; shipped-default leg run if affordable, else
      the skip is justified.
- [ ] `docs/results.md` carries the full census: per-class
      pin/net counts (`neg_wave*`/`neg_attach_stub`/`geom_*`/
      `pocket_clean`/unattributed), `WB|` owner-kind
      histogram, `WE|`/`NW|` window outcomes, and the
      ripupable/window_exhausted/pocket_geometric split.
- [ ] Verdict names the dominant residual class and whether
      any mechanism input covers a meaningful share; any
      suggested fix is recorded as a named follow-up, not
      implemented.
- [ ] If census is infeasible at jpeg scale, the measured
      limit (memory/time/numbers) is recorded and partial
      results land honestly.
- [ ] Existing gcd/picorv32 probe legs stay green;
      `cargo test --workspace --profile verify` + clippy
      `-D warnings` green.
- [ ] Long legs in main checkout `runs/` only.
