# n7-residual-sweep acceptance

## Phase A (required)

- [ ] Design doc pre-registers the inventory verdict categories
      (`bounded-fixable` / `named-residual-sharpen` /
      `out-of-scope`) before measurement.
- [ ] Item 1 (cap misses): the 3 density misses + `prob_one`
      misses + `_04922_/Y` trickle row quantified from the
      committed trajectory/golden data; an adaptive-cap mechanism
      evaluated only if the trajectory data supports distinct
      k* values.
- [ ] Items 2–3 (zero-wire switching, state-weighted `when`
      leakage): magnitude measured on the relevant committed
      goldens/fixtures.
- [ ] Items 4–7 (annotation gap, `unknown`-net semantics,
      precedence choices, `user`/`input N` accounting): each
      measured on the smallest exercising fixture; OpenROAD probe
      legs used where a golden is needed.
- [ ] Per-item census table in the design doc: magnitude,
      tolerance, fixture, verdict candidate.
- [ ] Every leg `cmp`-clean across two processes; controls
      checked on shippable-candidate legs.
- [ ] `git status` clean of `crates/` unless Phase B is entered.

## Phase B (conditional — at most one fix)

- [ ] The selected item clears: real magnitude vs tolerance,
      named mechanism, controls green (gcd +0.5 %-class,
      picorv32 `inst_feed_total_w` not regressed), E8
      `irdrop.rs` gate green.
- [ ] Golden changes carry prove-red; determinism `cmp`-clean.
- [ ] Version bump in the same commit as the functional change.
- [ ] If nothing clears: measurement-only landing — census table
      in `docs/results.md`, sharpened residual text in
      `docs/status.md`/`docs/roadmap.md`; no `crates/` change,
      no version bump.

## Always

- [ ] `cargo test --workspace --profile verify` green;
      `cargo clippy --workspace --all-targets -- -D warnings`
      clean.
- [ ] `docs/results.md` entry with date/design/reference/our
      value/delta/runtime, including failed legs.
- [ ] `docs/status.md` N7 row updated to reflect the sweep
      outcome.
