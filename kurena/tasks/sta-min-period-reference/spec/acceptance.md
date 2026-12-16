# Acceptance — sta-min-period-reference

- [ ] A small committed `tests/designs/sta_edge/min_period/` fixture exists
      with at least one positive-edge `dfxtp_1` and one negative-edge
      `dfrtn_1` in a valid STA design.
- [ ] The patched sky130hd Liberty is generated deterministically into a
      scratch/gitignored location by a committed structural patch script; no
      original or patched PDK library content is committed.
- [ ] The patch script fails loudly if the expected cells, pins, or insertion
      points are absent, and does not rely on fixed line numbers.
- [ ] Committed reference JSON is emitted directly by the committed
      `generate_ref.sh` from OpenSTA/OpenROAD output in the pinned LibreLane
      image; no reference value is hand-written.
- [ ] The fixture evidence separately states whether each goal hypothesis is
      confirmed, refuted, or not measured: rise-arc/pin-attribute precedence,
      duplicate conditional-arc ordering, pin-attribute fallback, fall-only
      arc behavior, both-table selection, uncertainty behavior, and propagated
      clock behavior.
- [ ] Precedence controls are discriminatory: contradictory synthetic values
      make a wrong ordering or selection rule visible in the measured rows.
- [ ] The violating-clock reference captures the full min-period row set;
      any nonviolating/default-report visibility limitation is documented.
- [ ] Actual, required, and slack values are recorded per row with enough
      precision to test the `actual - required` sign and magnitude rule.
- [ ] The committed goldens reproduce byte-for-byte when the exact committed
      generation script is rerun, and that check is recorded.
- [ ] `tests/designs/README.md` documents the public sky130hd provenance and
      the synthetic nature of the patched input.
- [ ] The monthly results-shard entry states exact commands, runtime, row
      counts, patch variants, and what was not run.
- [ ] No production Rust files, `Cargo.toml`, or `Cargo.lock` are modified.
- [ ] No README/status support claim is added.
- [ ] `cargo test --workspace --profile verify` and clippy `-D warnings`
      pass.
