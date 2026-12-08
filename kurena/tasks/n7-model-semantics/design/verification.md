# n7-model-semantics — verification battery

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
through the `power::` goldens and the `irdrop` integration tests.
`mbs` asserts `cyclic_unconverged == 0` and carries cyclic cones —
the most likely golden to move under a clip/unknown/jacobi change.)

## Phase-A hygiene (measurement-only)

1. **Ephemeral patch reverted** — `git status --short` shows no
   `crates/` changes after the legs; `/tmp/n7-model-instr.patch`
   retained until the `docs/results.md` entry lands.
2. **Determinism per leg** — every `power --json` run twice, `cmp`
   clean; any non-determinism is recorded as a failed leg, not
   averaged away.
3. **No committed fixtures from Phase A** — dumps, TSVs, JSONs, and
   comb-probe output live in `/tmp`; `tests/designs/**` untouched.
4. **GPL boundary** — no OpenSTA source read; only committed golden
   outputs (`*.irdrop.reference.json`, `*.irdrop.inst_power.tcl`,
   `*.irdrop.inst_power.components.tsv`), `test_n7_power_decomposition`
   output, and the previously published `get_property <pin> activity`
   semantics.
5. **Consistency gate** — L0 census must reproduce
   `cyclic_unconverged = 5,922` / giant SCC 6,061 before any leg is
   trusted (`phase-a.md` §1.3).

## Phase-B evidence (only on `element-named`)

1. **`inst_feed_total_w` before/after, same session** — picorv32 ours
   `total_w` vs OpenSTA feed `1.439582e-2 W`, delta reported both
   conventions, `s` recomputed against the L0 baseline; ship threshold
   `s ≥ 0.20` at cap 512.
2. **gcd control** — `power --json` `cmp`-clean across 2 processes
   preferred; `inst_feed_total_w` delta stays +0.5 % class;
   `cyclic_unconverged=0`; 34-sweep convergence unchanged.
3. **`cyclic_unconverged`** — picorv32 count reported before/after
   (5,922 baseline at cap 512).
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
  JSON, irdrop ours CSVs), first mutate the change deliberately
  (e.g. flip the clip factor, revert the unknown-supply values,
  un-snapshot the jacobi read) → confirm the affected test goes red →
  restore → green. Record the mutation and red test name in
  `docs/results.md`.
- **New/changed assertion**: if Phase B adds a diagnostic or tightens
  a bound, prove the new check can fail before trusting it.
- **Knob self-check**: the per-leg census counters double as knob
  verification — `clip_bound_evals` must read 0 under
  `GRUS_SEQ_CLIP=off`, `reads_unknown` substitution must change the
  U-leg JSON (not bit-identical to L0), jacobi must change sweep
  dynamics (`cyclic_unconverged` or iterate values differ). A leg
  whose census says the knob never engaged is recorded as a failed
  leg, not a null result.

## Recording

`docs/results.md` entry must include: date, design, reference value,
our value, delta, runtime — **including failed/divergent legs** — plus
the verdict and the gate values that decided it. `docs/status.md` N7
row updated; version bump iff output changes (same commit).
