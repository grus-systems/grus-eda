# perf-activity-cyclic — verification battery

## Gates (acceptance item 6)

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
cargo test -p grus-eda-core --lib bool_expr::       # new equivalence battery
cargo test -p grus-eda-core --lib power::           # mb/mbw/mba/mbs/cp goldens
cargo test -p grus-eda-core --test irdrop           # gcd+picorv32 maps + N7 diagnostic
```

`power::` lib tests assert: `test_saif_power_mb_matches_opensta`,
`test_when_power_mbw_matches_opensta`, the `mba` activity golden
(strict per-pin {density, prob} + group tolerances),
`test_seqcone_activity_mbs_matches_opensta` (asserts
`cyclic_unconverged == 0` and exact origin counts), and
`test_constant_cone_cp_matches_opensta`. These are the committed
fixtures the acceptance names.

## Bit-identity evidence

1. **`--json` `cmp`** — `grus-eda power --json` before/after on
   picorv32 + gcd placed DEFs (and the four microbench DEFs if
   CLI-runnable): byte-identical files prove identical reports,
   including `diagnostics.cyclic_unconverged` and
   `activity_origin_counts`. Strongest single check — run it.
2. **Golden tolerances** — where goldens are tolerance-based rather
   than `cmp` (OpenSTA print precision), the lib tests' existing
   bounds apply; any delta must be itemized in `docs/results.md`.
   Expected: zero deltas — compiled evals are bit-identical by
   construction, so even last-ulp drift is a bug, not a tolerance.
3. **`cyclic_unconverged` counts** — picorv32 **5922**, gcd **0**,
   `mbs` sessions **0**, before and after. Reported in results.md;
   also covered by `cmp`.
4. **Unconverged-iterate parity** — the picorv32 AFTER totals
   (`inst_feed_total_w` ours = 1.689834e-2, delta −17.4% vs OpenSTA)
   must reproduce exactly: iterates frozen ⇒ totals frozen.
   `test_n7_power_decomposition` before/after prints verify.
5. **Determinism** — repeat the picorv32 `--json` run twice on the
   after binary; `cmp` clean (compiled eval is single-threaded and
   order-preserving; O3, if it ships, must additionally pass
   `RAYON_NUM_THREADS=1` vs default `cmp`).

## Fail-proof (repo rule: prove the test can fail)

After green, mutate the compiled path deliberately — e.g. swap the
`then`/`els` children at compile, or evaluate `els` with weight `px`
— rebuild, run `cargo test -p grus-eda-core --lib power::` (and the
new `bool_expr` battery): must go red. Restore, re-verify green.
Record the mutation and the red test name in `docs/results.md`.

## Profile-patch hygiene

The `GRUS_CYCLIC_PROFILE` instrumentation is **ephemeral**: applied
uncommitted for the profile runs, reverted before the functional
commit (`git checkout` the file; keep `/tmp/cyclic-profile.patch`
until the results entry lands). If a durable phase key is wanted it
is `timing::phase("power.activity.cyclic")` inside
`cyclic_fixed_point` — env-gated, zero-cost when off, one call site.
No profiling code ships in the commit.
