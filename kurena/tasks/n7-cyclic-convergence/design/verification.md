# n7-cyclic-convergence — verification battery

## Gates (spec hard constraints)

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

`--profile verify` is the repo's release-speed/dev-assertions test
profile (root `Cargo.toml`). The irdrop tests inside it recompute
gcd+picorv32 power feeds — they are the sensitive consumers of any
activity drift.

## Targeted runs (faster signal during implementation)

```sh
cargo test -p grus-eda-core --lib power::    # mb/mbw/mba/mbs/cp goldens
cargo test -p grus-eda-core --test irdrop    # E8 gate + N7 diagnostic
```

(`activity.rs` has no `#[cfg(test)]` module — its behavior is covered
through the `power::` goldens and the `irdrop` integration tests.)

`power::` lib tests assert the microbench goldens (`mb`, `mbw`, `mba`,
`mbs` — `mbs` asserts `cyclic_unconverged == 0`) and the constant-cone
`cp` fixture. These are the committed fixtures most likely to move if
a Phase-B change alters iteration semantics on small cyclic cones.

## Phase-A hygiene (measurement-only)

1. **Ephemeral patch reverted** — `git status --short` shows no
   `crates/` changes after the legs; `/tmp/n7-cyclic-instr.patch`
   retained until the `docs/results.md` entry lands (same discipline
   as `GRUS_CYCLIC_PROFILE`).
2. **Determinism per leg** — every `power --json` run twice, `cmp`
   clean; any non-determinism is recorded as a failed leg, not
   averaged away.
3. **No committed fixtures from Phase A** — dumps, TSVs, and JSONs
   live in `/tmp`; `tests/designs/**` untouched.
4. **GPL boundary** — no OpenSTA source read; only committed golden
   outputs (`*.irdrop.reference.json`, `*.irdrop.inst_power.tcl`,
   `*.irdrop.inst_power.components.tsv`) and `test_n7_power_decomposition`
   output.

## Phase-B evidence (only on `iteration-scheme`)

1. **`inst_feed_total_w` before/after, same session** — picorv32 ours
   `total_w` vs OpenSTA feed `1.439582e-2 W`, delta reported both
   conventions (ours−OpenSTA and docs OpenSTA−ours), `s` share
   recomputed against the L0 baseline.
2. **gcd control** — `power --json` `cmp`-clean across 2 processes
   preferred; `inst_feed_total_w` delta stays +0.5 % class;
   `cyclic_unconverged=0`; 34-sweep convergence unchanged.
3. **`cyclic_unconverged`** — picorv32 count reported before/after
   (5922 baseline); a cap raise must show it materially reduced.
4. **E8 IR-drop gate** — `cargo test -p grus-eda-core --test irdrop`
   green on both designs. If the feed moved, the committed ours CSVs
   were regenerated via `grus-eda irdrop` (release binary,
   `phase-b.md` §Controls) and the test's byte-identity check is the
   proof; per-pin `max(5% |V_ref|, 1 mV)` and worst-drop/bounce
   `max(5%, 5 mV)` bounds must hold on all four maps.
5. **Determinism** — repeat the after `power --json` on both designs;
   `cmp` clean.
6. **Runtime** — `GRUS_PHASE_TIMING=1` `power.activity.cyclic` phase
   ms before/after; > 2× growth needs written justification, > 4×
   disqualifies (`phase-b.md`).

## Fail-proof (repo rule: prove the test can fail)

- **Golden re-pin**: if any committed golden moves (microbench power
  JSON, irdrop ours CSVs), first mutate the change deliberately (e.g.
  flip the damping `α`, revert the order swap) → confirm the
  affected test goes red → restore → green. Record the mutation and
  red test name in `docs/results.md`.
- **New/changed assertion**: if Phase B adds a diagnostic or tightens
  a bound, prove the new check can fail before trusting it.

## Recording

`docs/results.md` entry must include: date, design, reference value,
our value, delta, runtime — **including failed/divergent legs** — plus
the verdict and the gate values that decided it. `docs/status.md` N7
row updated; version bump iff output changes (same commit).
