# perf-drt-res-hist-mem: attribute and bound the picorv32 s4 memory blow-up

Follow-up from the 2026-12-03 s4 re-measurement (`docs/results.md`):
`grus-eda drt --res-hist-step 4 --ripup-mode displacer` on
`picorv32.placed.def` reached a **53 GB physical footprint** on a
16 GB host by iter 6 — memory-bound (rayon workers idle, sustained
swap), killed before census. gcd completes the same config in ~5 s
route_ms, so the blow-up is scale-dependent, not config-broken.

With `drt-closure-cost` having removed the old wall-time
objection, **memory is now the binding constraint** on whether
res-hist step-4 + displacer can ever be a default posture — this
ticket owns the attribution and a bounded fix.

## Scope

1. **Attribute first** (`kurena/tasks/perf-drt-res-hist-mem/design/`):
   - Instrument or sample per-iteration/phase memory: which
     structure grows — `ResHist` `BTreeMap<ResKey,u32>` cell count,
     `ResStats`, the displacer `bad`/`probe_collisions` records,
     the `drt-jpeg-2` S5b `(NetGraph, NetAdj)` attempt-pair cache
     (250 K-node / 32 MiB / 1.5 GiB gates — does it accumulate
     across attempts?), per-net `hist`, route/occ snapshots.
   - Establish the growth curve: footprint vs iteration and vs
     res-hist cell count; identify the dominant term with numbers,
     not guesses.
2. **Bound the dominant term(s)** — output-invariant fixes only
   (capacity caps that evict losslessly, arena/pool allocation,
   dedup, smaller key types, lazy structures). If the honest fix
   changes routed output, it is out of scope — record it as a
   named residual instead.
3. **Re-measure**: picorv32 s4 leg must complete iter-8 + census
   on the 16 GB host (or a documented lower bound on required RAM
   if completion is infeasible — say which).

## Hard constraints

- Output-invariant: DEF digest / unrouted census / work counters
  identical before/after on gcd (and picorv32 iters 1–5 if
  comparable). Memory fixes must not change routing decisions.
- Determinism preserved.
- Long legs run in the **main checkout** (`tests/designs/*/runs/`,
  gitignored) — never inside `.kurena/wt/` (kurena#39: merge-time
  worktree deletion orphans them).
- `cargo test --workspace --profile verify` + clippy `-D warnings`.

## Files

- `crates/grus-eda-core/src/drt/` (res_hist/maze/graph/probe —
  wherever the dominant structure lives)
- `docs/results.md`, `docs/status.md`, `docs/e6-drt.md`
- `tests/designs/*/runs/` outputs are gitignored — commit extracts
  per the established `.log` convention
