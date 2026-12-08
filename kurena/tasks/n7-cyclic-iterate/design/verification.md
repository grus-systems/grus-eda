# n7-cyclic-iterate — verification battery

## Gates (spec hard constraints + workflow.toml)

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

`--profile verify` is the repo's release-speed/dev-assertions test
profile (root `Cargo.toml`); the `irdrop` tests inside it recompute
gcd+picorv32 power feeds — the sensitive consumers of any activity
drift.

## Targeted runs (faster signal)

```sh
cargo test -p grus-eda-core --lib power::   # mb/mbw/mba/mbs/cp goldens
cargo test -p grus-eda-core --test irdrop   # E8 gate + N7 diagnostic
```

`activity.rs` has no `#[cfg(test)]` module — behavior is covered
through the `power::` goldens (`mbs` asserts `cyclic_unconverged ==
0`) and the `irdrop` integration tests.

## Phase-A hygiene (measurement only)

1. **Ephemeral patch reverted** — `git status --short` shows no
   `crates/` changes after the legs; `/tmp/n7it-instr.patch` retained
   until the `docs/results.md` entry lands.
2. **Determinism per leg** — every `power --json` and every dump
   artifact (`.traj.tsv`, `.census.tsv`, `.nets.tsv`,
   `.summary.txt`) produced by two processes, `cmp` clean; any
   non-determinism is a failed leg, recorded not averaged.
3. **Consistency gates** (`measurement.md` §3) all pass *before*
   classification: output invariance, L0 census scalars, trajectory
   prefix-consistency across caps, L0 finals == ours TSV.
4. **Pre-registration honored** — `preregistration.md` committed
   before the first trajectory run; any deviation is an explicit
   amendment in its §8, never silent.
5. **No committed fixtures from Phase A** — dumps/JSONs in `/tmp`;
   `tests/designs/**` untouched. The only committed data records are
   `design/trajectory.tsv` + `design/classification.md`.
6. **GPL boundary** — no OpenSTA source; the golden is the committed
   `picorv32.activity.reference.json` output only.

## Phase-B evidence (only on `iteration-semantics`)

1. **`inst_feed_total_w` before/after, same session** — picorv32 ours
   `total_w` vs OpenSTA feed `1.439582e-2 W`, delta both conventions,
   `s` recomputed against the L0 baseline; must reach `s ≥ 0.20`.
2. **gcd control** — `power --json` `cmp`-clean ×2; `inst_feed_total_w`
   delta +0.5 % class; `cyclic_unconverged=0`; ~34-sweep convergence.
3. **E8 IR-drop gate** — `cargo test -p grus-eda-core --test irdrop`
   green on both designs; if the feed moved, committed ours CSVs
   regenerated via release `grus-eda irdrop` and byte-identity is the
   proof (`phase-b.md` §Landing).
4. **Determinism** — after-change `power --json` ×2 on both designs,
   `cmp` clean.
5. **Runtime** — `power.activity.cyclic` phase ms before/after;
   >2× needs written justification, >4× disqualifies.
6. **Version bump** — patch bump in `Cargo.toml` + `Cargo.lock` in
   the same commit as the functional change.

## Fail-proof (repo rule: prove the test can fail)

- **Golden re-pin**: if any committed golden moves (microbench power
  JSON, irdrop ours CSVs, activity fixtures), first mutate the change
  deliberately (e.g. flip the cap to a neighboring `K` member, revert
  the order swap) → confirm the affected test goes red → restore →
  green. Record mutation + red test name in `docs/results.md`.
- **Trajectory consistency gates**: prove they can fail — e.g. run
  the prefix-consistency check against a deliberately perturbed dump
  row during development, or rely on the natural check that a wrong
  `in_set` filter produces a row-count mismatch. Record which gate
  was exercised.

## Recording

`docs/results.md` entry must include: date, design, reference value,
our value, delta, runtime — **including failed/divergent legs** —
plus the trajectory-table location, classification summary, verdict,
and the gate values that decided it. `docs/status.md` N7 row updated;
version bump iff Phase-B output changes (same commit).
