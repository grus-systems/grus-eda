# Instrumentation — ephemeral trajectory-dump patch

Phase A is **measurement only**. Every instrument is an
env-gated patch to `crates/grus-eda-core/src/activity.rs`, reverted
before commit — the same discipline as `GRUS_CYCLIC_PROFILE`
(`perf-activity-cyclic`), the `GRUS_CYCLIC_*` legs
(`n7-cyclic-convergence`), `GRUS_MODEL_DUMP` (`n7-model-semantics`),
and `GRUS_MODEL_DUMP`+knobs (`n7-activity-golden`). Nothing Phase A
produces is committed except the trajectory/classification records
and numbers in `docs/`.

## 1. Base patch

`/tmp/n7ag-instr.patch` — sha256
`e06ed752218de70f7b3198f91d7571cc2ba9a2ac1de40d009ee05a37f91658e2`
(the `n7-activity-golden` dump patch: `GRUS_MODEL_DUMP` →
`.census.tsv` / `.nets.tsv` / `.summary.txt`, plus knobs
`GRUS_CYCLIC_MAX_SWEEPS`, `GRUS_CYCLIC_ORDER` ∈
{topo-then-netid, jacobi}, `GRUS_SEQ_CLIP`,
`GRUS_UNKNOWN_SUPPLY`, `GRUS_MODEL_COMB`). Verified `git apply
--check`-clean against this worktree's `activity.rs` at plan time.
If absent, reconstruct per `n7-activity-golden/design/overview.md` §
"Approach in one paragraph" (the `n7-model-semantics` patch
`/tmp/n7-model-instr.patch` sha256 `5e8cd2e8…` plus the
`topo_level`/`rho`/`nets.tsv` extensions).

The base patch already supplies everything the trajectory legs need
**except** the checkpoint dump: `GRUS_CYCLIC_MAX_SWEEPS` for the
extended legs, `GRUS_CYCLIC_ORDER=jacobi` for the Phase-B order
comparison, and the per-leg `.nets.tsv` shipped-value dump. Save the
composed patch as `/tmp/n7it-instr.patch` before building.

If Phase B evaluates the remaining order variants or damping, port
the corresponding hunks from `/tmp/n7-cyclic-instr.patch` (sha256
`6808aa98…` — the `n7-cyclic-convergence` patch): it carries
`seq-then-topo` / `netid` order recomposition, `GRUS_CYCLIC_DAMP`,
and `GRUS_CYCLIC_INIT` (init was falsified there — do not port).
The order/damp hunks predate the n7-model/n7ag refactors, so port
by hand onto the patched sweep loop, not `git apply`. `GRUS_CYCLIC_DAMP`
is needed only if `phase-b.md` B4 runs; the extra orders only if B2
runs a non-jacobi variant.

## 2. New hunk: `<prefix>.traj.tsv`

Written when `GRUS_MODEL_DUMP` is set — no new env var. Inside
`cyclic_fixed_point`, after `order` is built and before the sweep
loop, open a `BufWriter` on `<prefix>.traj.tsv` and write the header:

```
sweep\tnet\tkind\tprob_one\teff_toggles_rate
```

Inside the sweep loop, **after** the per-sweep candidate loop and
after the jacobi `pending` drain — and **before** the
`changes_this == 0` / `sweep >= max_sweeps` breaks, so the cap
sweep's own checkpoint (`k = 512`/`1024`/`2048`) is captured — the
point where `nets[]` holds the post-sweep-`k` state for every
candidate (unchanged candidates keep their stored iterate). If
`sweep ∈ K` (`preregistration.md` §2 — the set is hardcoded in the
patch, not env-tunable), write one row per `in_set` candidate:

- iterate `n` in `0..num_nets` order filtered by `in_set(n)` —
  **NetId order, not `order`**, so trajectory rows are comparable
  across update-order legs;
- `kind` = `comb` / `seq` (from `comb_funcs[n]` / `seq_funcs[n]`);
- `prob_one` formatted `none` when `None`, else `{:.6e}`;
- `eff_toggles_rate` = `nets[n].eff_toggles / window_s`, `{:.6e}`
  (same convention as `write_nets_dump`).

`in_set(n)` = `leftover[n] && grounded[n]` — the same closure the
sweep loop uses; failed/doomed candidates are dumped verbatim
whatever they hold (they are excluded from the golden join anyway).

**Not written**: the post-loop labeling pass is not a sweep — leg
shipped values come from each leg's `.nets.tsv` (already emitted by
the base patch at end of `resolve_activity`). No `final` rows in
`.traj.tsv`; the trajectory-table builder joins `.traj.tsv` +
`.nets.tsv` + manifest + golden (`measurement.md` §4).

Cost: 6,538 rows × ≤30 checkpoints ≈ 200 k rows ≈ 9 MB per leg —
trivial next to the ~1.2 s cyclic phase; the dump is write-only and
cannot perturb the iterate (asserted by the output-invariance gate).

## 3. Determinism & invariance requirements

- **Output invariance**: `power --json` from the patched binary **with
  `GRUS_MODEL_DUMP` set** (traj hunk active) must `cmp`-clean against
  the unpatched binary on picorv32 **and** gcd (the n7ag patch was
  already proven; the new hunk must re-prove it — it sits inside the
  sweep loop).
- **Dump determinism**: every leg runs `power --json` + dump twice
  under different prefixes; `cmp` on `.json`, `.traj.tsv`,
  `.census.tsv`, `.nets.tsv`, `.summary.txt` — all five pairs.
- **Prefix consistency**: for `k ≤ 512`, `.traj.tsv` rows must be
  identical across the L0/S1024/S2048 legs (cap-independent
  trajectory) — verified by the join script before classification.
- **Final consistency**: L0 `.nets.tsv` `prob_one`/`eff_toggles_rate`
  for each of the 48 manifest `net`s must equal
  `picorv32.activity.ours.tsv` `prob_one`/`density` (`window_s = 1`
  makes the rate column numerically the density) — the
  shipped-semantics gate.
- **L0 census gate** (`.summary.txt`): `unknown_nets=64`,
  `in_set_candidates=6538`, `still_moving=5922`,
  `cyclic_unconverged=5922`, `sweeps_run=512`,
  `giant_scc_id=64`, `giant_scc_size=6061` — matching
  `n7-activity-golden`'s recorded census; mismatch → stop.

## 4. Revert

```sh
git apply -R /tmp/n7it-instr.patch   # or git checkout -- crates/…/activity.rs
git status --short                  # must show no crates/ changes
```

The patch archive stays in `/tmp` until the `docs/results.md` entry
lands (same discipline as prior tickets). Phase A commits contain no
`crates/` diff; Phase B re-implements the winning change as real code.

## Files

- `crates/grus-eda-core/src/activity.rs` — ephemeral patch only
  (reverted); Phase-B site per `phase-b.md`.
