# Verification — final gates

## Always (both landing shapes)

- [ ] `cargo test --workspace --profile verify` green
      (`workflow.toml` verify command).
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` clean.
- [ ] `git status` clean of `crates/` unless Phase B shipped a fix
      in the same commit; clean of `tests/` except committed
      `mbwu.*` if kept.
- [ ] Every measurement leg `cmp`-clean across two processes
      (ours: `.json`/`.rep2.json`; OR probes: filtered stdout ×2).
- [ ] `docs/results.md` entry: date, design, reference/tool
      value, our value, delta, runtime — **including failed and
      divergent legs**; partial script reruns named explicitly
      (AGENTS.md §7 rule 9).
- [ ] `docs/status.md` N7 row updated to the sweep outcome.
- [ ] `docs/roadmap.md` N7 residual text sharpened per verdict.
- [ ] `census.md` per-item table complete: magnitude, tolerance,
      fixture, verdict — no TBD cells left.
- [ ] Ephemeral instrumentation reverted; patch sha256 +
      revert confirmation recorded if any patch was applied.
- [ ] No hand-typed reference values: every golden number traces
      to a committed script run or a `/tmp` leg artifact quoted
      into `docs/results.md`.

## Phase A specific

- [ ] `preregistration.md` committed before first leg (check
      `git log` ordering).
- [ ] Item 1: 3 density misses + prob_one misses + `_04922_/Y`
      quantified from committed trajectory/golden data;
      adaptive-cap evaluated per the two-stage rule (trajectory
      k* distinctness confirmed → Stage 1 run; Stage 2 only on
      survival).
- [ ] Items 2–3 measured on committed goldens/fixtures + gcd
      legs.
- [ ] Items 4–7 each measured on the smallest exercising fixture;
      OR probes used where a golden was needed.
- [ ] Controls checked on shippable-candidate legs (O-pico +
      O-gcd-* `cmp`-clean).

## Phase B specific (only if entered)

- [ ] Exactly one fix; selection + demotions recorded.
- [ ] Real magnitude vs tolerance; named mechanism.
- [ ] Controls green: gcd +0.5 %-class, picorv32
      `inst_feed_total_w` not regressed, E8 `irdrop.rs` gate green.
- [ ] Golden changes carry prove-red; determinism `cmp`-clean.
- [ ] Version bump in the same commit as the functional change.

## Self-review checklist before landing

- [ ] Every number in `docs/results.md`/`census.md` traces to a
      leg artifact or committed file — spot-check three.
- [ ] Verdict categories match `preregistration.md` definitions
      exactly (no invented fourth category).
- [ ] "Unmeasured" items (5, 6) now have measured values or an
      explicit "not expressible" record — none left unmeasured.
- [ ] Chat/docs distinguish ran-vs-unrun explicitly.

## Files

- Verification touches no files directly; it gates the landing
  set: `kurena/tasks/n7-residual-sweep/design/`,
  `docs/results.md`, `docs/status.md`, `docs/roadmap.md`, and —
  Phase B only — `crates/`, `tests/designs/microbench/mbwu.*`,
  `Cargo.toml`, `Cargo.lock`.
