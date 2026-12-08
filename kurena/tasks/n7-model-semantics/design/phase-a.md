# Phase A — instrumentation protocol

Phase A is **measurement only**. No estimator output may change: every
instrument is an ephemeral env-gated patch to `activity.rs`, reverted
before the run is recorded, exactly like the `GRUS_CYCLIC_*`
instrumentation `n7-cyclic-convergence` used (docs/results.md
2026-12-08). Nothing Phase A produces is committed except the numbers
in `docs/results.md` and the verdict in `decision.md`.

## 1. Ephemeral patch spec

One patch to `crates/grus-eda-core/src/activity.rs`, saved as
`/tmp/n7-model-instr.patch`. Every knob defaults to shipped behavior —
with all env vars unset the patched binary must reproduce `ours_base`
bit-identically (the L0 leg proves this against the expected
`1.689834e-2 W`).

### 1.1 Env knobs

Parsed **once** per `resolve_activity` call (a small `ModelKnobs`
struct threaded into `propagate` → `cyclic_fixed_point` /
`eval_producer`; invalid values `panic!` with the offending string —
never silently fall back). `eval_producer` gains the knobs as
parameters; its Kahn call site passes the same values (the model
elements apply uniformly in both phases).

- `GRUS_SEQ_CLIP`: `off` → force `seq_clip_eff = f64::INFINITY`
  (makes `min(d_D, ∞) = d_D` — the existing latch path already does
  verbatim copy, so `off` needs no new eval branch); `<k>` positive
  f64 → clip bound becomes `k·seq_clip_eff`; unset/`ship`/`1` →
  shipped.
- `GRUS_UNKNOWN_SUPPLY`: resolved once into a concrete
  `UnknownSupply` value — unset/`ship`/`zero` → `Zero { p: 0.0,
  d: 0.0 }` (shipped), `Fair { p: 0.5, d: 0.0 }`, `Seed { p: 0.5,
  d: f_clk/10 }` (density in transitions/s, matching the shipped
  input-seed default; the CLI regime always uses default overrides
  so `f_clk/10` *is* the effective seed — API callers with custom
  `overrides.input` are out of scope for the measurement, noted in
  the patch comment). Applied at every `eval_producer` input read
  where `r.origin == ActivityOrigin::Unknown`: the comb arm's
  `p_in.push((p, d))` and the seq arm's `data` read. `input_live`
  is unchanged (Unknown already supplies). Stored records and
  `when`-literal consumers are untouched.
- `GRUS_CYCLIC_ORDER`: unset/`topo-then-netid` → shipped Gauss-Seidel;
  `jacobi` → inside the sweep loop, snapshot `nets` (`let snap =
  nets.to_vec()` — `ResolvedActivity` is `Copy`, ~360 KB transient
  per sweep on picorv32) and pass `&snap` as `eval_producer`'s
  `nets` argument; writes still go to `nets[n]` (each candidate is
  evaluated once per sweep, so `nets[n]` still holds the previous
  iterate at eval time — the change test reads `snap[n]` for
  exactness). `failed`/doomed semantics unchanged. The final
  labeling pass stays shipped Gauss-Seidel — it is a one-shot
  relabel+eval, not the iterated map (recorded caveat). Costs one
  clone per sweep; no cumulative memory.
- `GRUS_CYCLIC_MAX_SWEEPS`: positive integer overriding
  `CYCLIC_MAX_SWEEPS` for the persistence legs (unset → 512).

### 1.2 Census instrumentation (`GRUS_MODEL_DUMP=<prefix>`)

Two artifacts, both written once at the end of `propagate`
(cyclic labeling pass done — origins are stable for the Unknown
set; doomed candidates are still `Default` there and correctly
*not* counted as Unknown readers, since `input_live` blocked them
rather than reading `{0,0}`).

- **Read accumulator** (both phases): `eval_producer` already sees
  every input read; under the dump flag it additionally records, per
  evaluated candidate net and per phase (`kahn` / `cyclic`), whether
  any dep had `origin == Unknown` at read time, and whether any seq
  arm took the clip bound (`copy.clip && data.eff_toggles >
  seq_clip_eff`). A small `HashMap<NetId, PhaseFlags>` threaded
  through `propagate` → `eval_producer` alongside the knobs — this
  is what makes the U-leg skip rule and the clip census cover the
  Kahn phase too, not just `in_set`.
- **Tarjan SCC** over `in_set` producer→dep edges (comb `input_nets`
  filtered to `in_set`, seq `data_net`) — same construction as the
  previous ticket (~60 lines); records `scc_id`, `scc_size` per
  candidate and identifies the giant SCC (max size).
- **Per-candidate row** (`<prefix>.census.tsv`), `in_set` candidates
  only: `net, kind (comb|seq), scc_id, scc_size, still_moving,
  reads_unknown_kahn, reads_unknown_cyclic, clip_bound_evals,
  final_prob_one, final_eff_toggles_rate`.
  - `still_moving`: candidate's change test fired on the **final**
    sweep (track the last sweep's changed set — a `Vec<bool>` cleared
    per sweep, set in the `changed` branch).
  - `reads_unknown_*`: from the accumulator (a candidate can read
    Unknown in both phases).
  - `clip_bound_evals`: binding-eval count for this candidate across
    all phases (evals, not sweeps).
  - `final_*`: the stored iterate (unconverged where
    `still_moving`).
- **Summary scalars** (`<prefix>.summary.txt`):
  - `unknown_nets` (origin==Unknown count);
  - `candidates_reading_unknown` — **all phases**, split by
    {kahn-only, cyclic-resolved, cyclic-still-moving,
    cyclic-giant-SCC}; the U-leg skip rule reads the total
    (`== 0` ⇒ provable no-op);
  - `clip_bound_evals` total (all phases) +
    `clip_bound_candidates` (distinct nets, any phase);
  - giant-SCC id/size/members, `still_moving` total,
    `cyclic_unconverged`.

### 1.3 Consistency gate (run before any leg is trusted)

The L0 leg's census must reproduce the previous ticket's numbers:
`cyclic_unconverged = 5,922`, `still_moving = 5,922`, giant SCC
`6,061` members. A mismatch means tree drift or an instrumentation
bug — **stop**, root-cause, do not leg on corrupt data. (Code is
unchanged since the `n7-cyclic-convergence` merge; `git diff
47e668f..HEAD -- crates/` is verified empty in `steps.md` step 0.)

### 1.4 A-comb probe (`GRUS_MODEL_COMB=1`, conditional)

Only built/run when legs a–c leave the gap unexplained (`legs.md`
trigger). Two read-only stages appended to the same patch:

- **C1 reconvergence census**: in-set comb-ancestor bitsets computed
  in the existing topo `order` (ancestors before dependents);
  `anc(n) = ∪_{d ∈ comb inputs ∩ in_set} ({d} ∪ anc(d))`.
  Per comb candidate record `ρ(n)` = reconvergent input pairs.
  Output histogram + still-moving share with `ρ > 0`.
- **C2 exact-enumeration probe**: `K = 16` deterministic stride
  samples from the giant SCC's still-moving comb set; per gate,
  transitive fanin cone to boundary leaves (seq-copy Q nets, resolved
  non-candidates, constants — leaves carry final resolved `{P,
  d_rate}`); enumerate `2^L` assignments for `L ≤ 18` leaves; evaluate
  the cone per assignment in topo order via `bool_expr::const_eval`
  on concrete `Option<bool>` inputs (all-`Some` ⇒ exact Boolean eval).
  Per gate emit `P_exact`/`P_model`, per-input `S_i^exact` vs
  `bool_expr::sensitivity` at stored marginals, and
  `d_out^exact = Σ d_i·S_i^exact` vs stored rate. Skip-and-count
  gates whose cone exceeds `L = 18`. No PRNG — fully deterministic.
  P-channel-only fallback permitted (record which ran).

Probe scope caveat (recorded in results): leaves are treated as
independent Bernoulli — the seq-feedback *correlation* channel is not
probed; C2 measures the comb map's independence error conditional on
leaf marginals.

## 2. What each leg measures

Per `legs.md`: `inst_feed_total_w` (ours `report.total_w`), `s`,
group feed (Sequential/Combinational/Clock ours vs committed
`power_groups`), `cyclic_unconverged`, `power.activity.cyclic` phase
ms (`GRUS_PHASE_TIMING=1`), wall. Legs that diverge or corrupt
determinism are recorded as failed, not verdicted.

## 3. Boundary conditions

- **GPL**: no OpenSTA source, no copied tables. Golden outputs and
  published descriptions only (the per-pin `activity` accessor
  semantics were measured and published in docs/results.md
  2026-11-21/22 — usable as description, not source).
- **No committed code from Phase A**: the patch is reverted;
  `git status` must be clean of `crates/` before the verdict is
  recorded (Phase B excepted).
- **Determinism**: every leg's `power --json` runs twice;
  `cmp`-clean before the number is trusted.
- **Runtime honesty**: debug build, this machine, sequential runs;
  record wall per leg (variants must not regress the ~1.1 s cyclic
  phase materially — same >2×/>4× veto language as the previous
  ticket's `phase-b.md`).
