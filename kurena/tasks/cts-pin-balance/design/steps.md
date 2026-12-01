# cts-pin-balance — Commit sequence

Three commits. The diagnosis commit lands **before** any fix so the
results.md decomposition is auditable as the decision input (goal.md
ordering, acceptance item 1).

## Commit 1 — `test:` Clock-path delay breakdown + skew-gap decomposition

- `crates/grus-eda-core/src/sta/analysis.rs` — `RD_SCALE`,
  `WIRE_SLEW_FACTOR` → `pub(crate)` (visibility only).
- `crates/grus-eda-core/src/cts/delay.rs` — **new**, gated
  `#[cfg(test)] mod delay;` in `cts/mod.rs`: `PinDelay`,
  `clock_pin_delays`, `sink_cap`/`driver_response`/`net_load`
  replicas per `diagnosis.md`.
- `crates/grus-eda-core/src/cts/mod.rs` — breakdown-vs-STA
  validation tests (ours + reference trees, gcd + picorv32),
  dummy-pin census, `test_cts_skew_decomposition_picorv32` printing
  the attribution table.
- `docs/results.md` — **"cts-pin-balance — skew-gap decomposition"**
  entry: instrument max-diff per tree, `A B C D S_r` table, both
  orderings + interaction, `D − S_r` dummy effect, extreme-pin
  table, runtime, fixture SHAs. This entry names the dominant term
  and the operator set the next commit implements.
- No version bump (test-only; no production behaviour).

Gate before committing: all new tests green; validation max-diff
recorded; `cargo clippy --workspace --all-targets -- -D warnings`
clean.

## Commit 2 — `feat:` Clock-tree latency balancing (+ `0.17.1 → 0.17.2`)

- Ungate `mod delay;` (now production code).
- `crates/grus-eda-core/src/cts/tree.rs` — `balance_clock_trees`
  pass per `balancing.md`: only the operators the diagnosis indicted
  (dummy insert and/or reparent expected; buffer resize / construction
  fallback only if named); `dummy_loads` census populated;
  `CtsReport` doc comments updated.
- `Cargo.toml` — `[workspace.package] version` patch bump **in this
  commit** (0.x rule: fix/internal improvement → patch).
- Floor constants in `cts/mod.rs` tests — re-pin **only** where
  re-measurement improves or holds them; never loosen. Each changed
  constant's doc comment cites the new results.md entry (written in
  commit 3 — acceptable forward reference; alternatively fold the
  post-fix results.md entry into this commit if the numbers are
  needed to justify the constants — prefer that).
- `tests/designs/gcd/gcd.cts.ours.def` +
  `gcd.cts.ours.report.json` — regenerate via
  `generate_cts_ours.sh gcd` **only if** `git diff` shows the tree
  changed (adopt-check predicts identical; verify). If changed:
  record why (real improvement) in results.md.
- `tests/designs/README.md` — artifact row update iff regenerated.

Gate: picorv32 e2e skew within bound **or** named residual with
measured floor; gcd within bound; clippy + `cargo test --workspace
--profile verify` green.

## Commit 3 — `docs:` Verdict records

- `docs/results.md` — post-fix entry: final spreads (ours vs ref vs
  bound), decomposition → chosen operators → measured outcome,
  per-endpoint STA residual table (re-measured), floor re-pin
  lineage (old → new → measured), `grus-eda cts` wall time before/
  after, regenerated-artifact SHAs, fail-proof record (which
  operator was disabled to prove the test goes red).
- `docs/status.md` — E5 row: skew verdict, `dummy_loads` status,
  floor list update, next-step line.
- `docs/e5-cts.md` — §2 algorithm gains the balance pass; §5 gaps
  table updated (`dummy_loads` no longer unconditionally `{}`);
  version/date note.
- `docs/roadmap.md` — E5 follow-up line if present.

## If diagnosis says "no operator helps"

Skip commit 2's balancing; commit 2 becomes `docs:`-only record of
the measured floor + named residual + floor re-pins (still honest,
still closes the ticket per acceptance's "or" clause). The breakdown
instrument stays — it is the measurement the residual stands on.
