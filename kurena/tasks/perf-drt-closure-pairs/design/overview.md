# overview — perf-drt-closure-pairs

> Status: design stage. No code changes yet; this directory is the
> deliverable.

## Problem

picorv32 `--res-hist-step 4 --ripup-mode displacer` post-fix leg
(`tests/designs/picorv32/runs/drt-res-hist-mem-fix2/route.log`,
extract `picorv32.drt.res-hist-mem.postfix.log`) iter-6 `drt:
phases`:

- `closure=5757.7s` of `route=6146.4s` — the straggler iteration is
  ~78 % of the whole 8-iter `route_ms=7,475,236`.
- `cl_pairs=2,838,378,295` — this is the printed name of
  `RoutePhases::cl_pair_evals`, incremented **once per `cand`
  pop** (`maze.rs` ~5924), not once per `notch_axis` call inside
  `LayerPieces::add`.
- `cl_fills=423,414`, `cl_fill=808ms`, `cl_build=38ms`,
  `closure_calls=3,369`.

## Correction to the spec arithmetic (must be resolved first)

The goal's "~423 K fills × ~6.7 K-piece map ≈ 2.8 G pair tests"
equates `cl_pairs` with the `add` scan volume. The code does not:

- `LayerPieces::add` (~5789) scans **every** `map` entry per
  committed fill and calls `notch_axis` on each — that is
  `fills × map_size` evaluations, but only `Some` + not-`seen`
  pairs reach `cand`.
- `cl_pair_evals`/`cl_pairs` counts **pops** of `cand`. For it to
  reach 2.8 G, `add` must have *generated* ≥2.8 G candidate
  insertions — i.e. the pops are (mostly) pairs that were genuine
  `notch_axis` positives at generation time.
- `cl_fill=808ms` over `cl_fills=423,414` bounds `cl_try_fills`
  to roughly fill-order volume, so the overwhelming majority of
  the 2.8 G pops can only be `cl_seen_skips` — `cand` entries
  that pop, fail `seen.insert`, and `continue`. `cl_seen_skips`,
  `cl_notch_pairs`, `cl_try_fills`, `cl_pieces` already exist as
  `RoutePhases` fields but are **never printed**.

Two different diseases fit the same headline number, and they need
opposite fixes:

| regime | meaning | fix |
|---|---|---|
| scan-reject dominated | `notch_axis` evals ≫ `cl_notch_pairs`; most map entries are non-candidates | spatial index on `add` (same `cand`) |
| seen-skip dominated | `cl_pair_evals ≈ cl_seen_skips`, `cl_try_fills` small | dedup `cand` by adjudicated rect-key (fewer pops) or cheaper pop path |

`attribution.md` names the counters and the leg that separates
them; `options.md`/`decision.md` hold the gated choices. The spec's
"bound the `add` scan" is the right shape **only if** attribution
shows the scan rejects most pairs; if pops are seen-skips, the scan
bound alone cannot move `cl_pairs` or the wall.

## Scope

1. **Attribute** — print the existing internal counters
   (`cl_notch_pairs`, `cl_seen_skips`, `cl_try_fills`, `cl_pieces`)
   plus new volume counters (`cl_pair_tests`, per-`LayerPieces`
   map/cand maxima) on the `GRUS_DRT_TIMING` phase lines; run the
   picorv32 s4 straggler iteration instrumented.
2. **Fix** — one bounded, output-invariant change chosen by the
   attribution (`options.md`); default = current behavior, no new
   user-facing knob unless a route-affecting variant is needed
   (none is planned).
3. **Measure** — picorv32 s4 iter-6 A/B (full leg if feasible),
   gcd s4 parity legs, DEF sha256 + routing-decision counters.
4. **Record** — `docs/results.md`, `docs/e6-drt.md`,
   `docs/status.md`.

## Hard constraints (from spec/acceptance, still binding)

- Identical fill sequence → identical DEF. picorv32 s4 DEF sha256
  must remain
  `3804c7bf94a113a3a58192cd96a91ad7d3f1b653ccdfc2cde9594bf5ce46cb6c`;
  unrouted census `guided=6744 routed=5292 unrouted=1452`; routing
  -decision counters identical.
- `cand` contents and pop order, `PieceKey.next` assignment, and
  the `seen` gate application must be **argued identical** in the
  design doc — an option that changes literal `cand` contents
  (O2) must prove the *adjudication-relevant* stream is unchanged
  and is gated on that argument, not asserted.
- Observational counters (`cl_pairs`, `cl_notch_pairs`,
  `cl_seen_skips`, `cl_try_fills`, `cl_*_ns`) may legitimately
  drop — that is the point — and the drop is documented like the
  res-hist-mem entry did for `cl_pairs`.
- Determinism preserved; no hashmap iteration order leaks.
- Long legs run in the **main checkout**
  (`/Users/q0tzly/dev/github.com/grus-systems/grus-eda`,
  `tests/designs/*/runs/` gitignored) — never inside `.kurena/wt/`
  (kurena#39). Committed extracts only.
- `cargo test --workspace --profile verify` +
  `cargo clippy --workspace --all-targets -- -D warnings`.
- Version bump: output-invariant internal perf fix → patch →
  `0.18.5` → `0.18.6` in `Cargo.toml` `[workspace.package]` +
  `Cargo.lock`, same commit as the functional change.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `RoutePhases` fields +
  `AddAssign`, phase-line emission, `LayerPieces` (`new`/`add`),
  `close_self_spacing`/`close_voids` call sites, whichever option
  lands, unit pins in `mod tests`.
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md` — records.
- `tests/designs/{gcd,picorv32}/` — committed `.log` extracts of
  the measurement legs (raw logs stay in gitignored `runs/`).
- `Cargo.toml`, `Cargo.lock` — patch bump in the functional commit.
- `kurena/tasks/perf-drt-closure-pairs/design/` — this file set.
