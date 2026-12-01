# perf-drt-jpeg — make the jpeg-scale route tractable: overview (rev 2)

**Status: third design pass — post-rebase revision.** The first
design's implementation *completed and measured* on the old base:
`d8c34dd` (instrumentation + `GRUS_DRT_HARD_PROBE`) and `8133650`
(`ecost` memo + after-fix legs) are on `kurena/perf-drt-jpeg`, and
`docs/results.md`'s 2026-12-01 entry records jpeg L3′
33,125,481 → 6,122,973 ms (5.41×), picorv32 L1 7.53×, L2 6.84× —
all DEF-sha256 byte-identical, all work counters bit-identical,
memo hit rates 96–98.9 %. **Those findings are the deliverable and
are preserved** ([`measurement.md`](measurement.md)).

The rejection was not about the findings — it was that the branch
base `9319326` predates three dev merges that semantically overlap
the same code, and the previous design did not account for them.
This revision re-plans around dev HEAD (`97108db`; `fafd34d` on top
is spec-only). **Rev 3:** dev has since moved to `d577aae`
(`drt-wave-steer-picorv32` — `attach_block_price` — and
`drt-displacer-ripup` — `RipupMode`/`displacers`/`probe_collisions`
displacer signal — plus `e5-cts-level-repair`); the port contract in
[`port.md`](port.md) is updated for those signatures and the
merged-base legs re-baseline on `d577aae`.

## What dev HEAD already contains (verified against `dev:` sources)

| merge | what landed in `maze.rs`/`probe.rs` |
|---|---|
| `drt-wave-steer` (`d369f8a`) | `MazeConfig.wave_steer` (default off), `attach_offers`/`attach_w` surcharge inside `extend_once`, `stats.steer_paid`/`steer_blocked`, `wave_steer` param on `route_one_net` + probe call sites |
| `drt-attach-refusal-census` (`eb79da9`) | `AttachAttemptCensus` param on `route_one_net` (per-pin `AttachPinTally` records), `fold_attach_census`, `AttachCensus` return + `attach_crosstab` in `probe.rs`, ~8 test call sites |
| `drt-res-hist-read-cost` (`67d9b57`, impl `fd108d0`+`63c1152`) | **`NetRun.cost_cache: HashMap<u32, Option<u32>>` — the same per-attempt `edge_cost` memo we built as `ecost: Vec<u64>`** — plus `res_hist.stats` bumps (`pops`, `cost_calls`, `cost_hits`, `ecalls`, `gets`, …), `res_hist.phase` `PhaseStats` (wave/extract/attach/close/tail ns), and the `drt: res iter=` / `drt: phase iter=` / `drt: res totals` / `drt: phase totals` lines |

Consequence: **the dominant sink our profile named (repeat
`edge_cost` → occupancy scan) is already memoized on dev**, as a
`HashMap`. Our branch's remaining perf delta is the dense-`Vec`
upgrade of that memo plus the instrumentation itself. The recorded
5–7× wins are old-base evidence that the *mechanism* works — they
corroborate dev's own R1 entry (~88–96 % eval removal) — but they
are **not** a claim about the merged tree. The merged-base delta
(Vec vs HashMap) is unmeasured and must be measured, not assumed
([`candidates.md`](candidates.md), [`measurement.md`](measurement.md)).

## The plan from here

1. **Port, don't hunk-stitch.** Rebase `kurena/perf-drt-jpeg` onto
   dev and resolve semantically per [`port.md`](port.md) — the
   contract is exact signatures, the `ArmOutcome.census` field,
   both arms passing `ac` + `cfg.wave_steer` + `ph`, HEAD's
   `fold_attach_census` calls and enriched `res_hist` eprintln
   preserved inside the `ArmOutcome` structure, and our
   `RoutePhases`/`ecost`/`SlowNet` machinery alongside the
   `res_hist.stats` bumps. Gate: `cargo check --all-targets` +
   `cargo test -p grus-eda-core drt` green (the reviewer's
   pre-resubmit check), then the workspace verify suite.
2. **Re-baseline cheaply.** Post-memo legs are now fast (picorv32
   L1 ≈ 27 min, L2 ≈ 26 min, jpeg L3′ ≈ 1.7 h on the M4 host — the
   old-base after-fix numbers). Run the picorv32 pair on dev HEAD
   (HashMap) and on the merged build (Vec) same-session; jpeg L3′
   detached if budget allows. This isolates the Vec-vs-HashMap
   delta — the only functional difference the merge introduces.
3. **Decide by measurement.** Keep `ecost` if it wins; the honest
   fallback is dev's `cost_cache` unchanged with the instrumentation
   as the deliverable plus an "irreducible/absorbed" verdict —
   per the spec's honesty clause. Expectation, not assumption:
   post-fix jpeg iter-3 shows ~20.45 G memo hits/iter; a SipHash
   `HashMap` probe at that volume is plausibly a large share of the
   residual `wave`, so the Vec may still matter — measure it.
4. **Preserve the record.** `docs/results.md` entries stay,
   annotated with their pre-merge base; merged-base deltas get
   their own dated section. `docs/e6-drt.md` keeps both
   instrumentation descriptions with `cost_cache` → `ecost`
   updated where the Vec replaces the map.

## Invariants (unchanged)

- **Byte-identical output** on every touched design: route digests,
  goldens, unrouted census, emitted DEF sha. Speed comes from doing
  the same work cheaper — never different work. The merge itself
  must not change routing semantics: `wave_steer` stays default-off,
  census stays observational, `cost_cache`→`ecost` is the same pure
  memo denser.
- **Determinism preserved**: fixed thread count ⇒ identical output.
- **Honest measurement**: every number names its leg and its base
  commit; probe legs are artifacts; failed/divergent runs stay in
  the log.
- **No semantics change to buy speed.**
- Version bump: dev is at `0.17.3`; the merged functional change
  bumps `[workspace.package]` to `0.17.4` (patch — internal perf +
  observational instrumentation, no API break) in the same commit.

## Documents

- [`port.md`](port.md) — **the semantic merge contract**: target
  signatures, per-region merge rules, full call-site inventory,
  docs/Cargo merge notes. Read first.
- [`instrumentation.md`](instrumentation.md) — what the merged
  instrumentation surface looks like (target state on dev HEAD).
- [`measurement.md`](measurement.md) — preserved old-base findings
  (annotated) + the merged-base re-measurement legs.
- [`candidates.md`](candidates.md) — post-merge candidate
  evaluation: the Vec upgrade, deferred closure fixpoint, rejected
  options.
- [`verification.md`](verification.md) — identity battery on the
  merged tree, determinism pins, prove-it-red, gates.
- [`steps.md`](steps.md) — commit sequence and gates.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (the port: signatures,
  `ArmOutcome`, both arms, `NetRun.ecost`, timing lines)
- `crates/grus-eda-core/src/drt/probe.rs` (call-site args +
  `RoutePhases` import; keep `AttachCrosstab`)
- `crates/grus-eda-core/tests/drt.rs` (only if a focused test is
  warranted — dev's version already carries the census call sites)
- `docs/e6-drt.md`, `docs/results.md`, `docs/benchmarks.md`
- `Cargo.toml`, `Cargo.lock`
