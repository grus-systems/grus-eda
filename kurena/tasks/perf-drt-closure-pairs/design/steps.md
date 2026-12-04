# steps — work plan

Each step ends at a gate. Long legs run detached in the **main
checkout** (`/Users/q0tzly/dev/github.com/grus-systems/grus-eda`),
never inside `.kurena/wt/`; outputs under gitignored
`tests/designs/*/runs/drt-closure-pairs/`, committed extracts only.

## Step 1 — attribution counters + emission (observability only)

Add the `attribution.md` fields (`cl_pair_tests`, `cl_map_max`,
`cl_cand_max`, `cl_add_calls`) plus print the existing internal
counters (`cl_notch_pairs`, `cl_seen_skips`, `cl_try_fills`,
`cl_pieces`) on `drt: phases`/`drt: hard done`/`drt: hard top`.
No behavior change — counters only.

Gate: `cargo test --workspace --profile verify` + clippy green;
gcd smoke leg parses the new fields and shows sane values
(`cl_tests ≥ cl_notch_pairs ≥ cl_pairs`; `cl_fixr ≈ cl_fills +
cl_fpr` identity still holds).

## Step 2 — attribution leg (picorv32 s4)

Run the `attribution.md` command in the main checkout. Prefer the
full leg once so it doubles as the pre-fix baseline; `--max-iters 6`
is acceptable if iter-6 phases are all that is needed (iter-6 is
~97 % of the leg's closure wall). Capture iter-6 `drt: phases` +
`drt: hard top` + `drt: res`/`drt: iter` lines.

Gate: the decision table in `attribution.md`/`decision.md` names
the regime with numbers — `cl_tests`, `cl_notch_pairs`,
`cl_pair_evals`, `cl_seen_skips`, `cl_try_fills`, `cl_map_max`,
`cl_cand_max` recorded for iter-6 (and iter-5 for trend).

## Step 3 — implement the chosen option

- **O1**: `PieceIndex` (grid + `big` overflow) inside
  `LayerPieces`; `add` enumerates the `r ⊕ s` superset, then the
  unchanged `notch_axis`/`seen`/`cand.insert` body. `new` seeds the
  index, keeps its pairwise enumeration.
- **O2**: `cand_rep` dedup by seen-key keeping min `PieceKey`;
  `cand` holds representatives only; pop path removes the rep.
- Possibly both, O1 first, re-measuring between (separate commits).

Gate: unit pins green (`tests.md`), prove-it-red done, verify +
clippy green. Functional commit bumps `Cargo.toml`/
`Cargo.lock` `0.18.5 → 0.18.6` (patch — output-invariant internal
perf fix) in the same commit.

## Step 4 — parity legs

- gcd s4 (`--res-hist-step 4 --ripup-mode displacer`, ~20 s): DEF
  sha256 + `drt: res`/`drt: iter`/non-`cl_pairs` counters
  byte-identical to the pre-change baseline; `unrouted≈53`.
- picorv32 s4: iter-6 `closure=`/`cl_pairs`/`search=` A/B vs the
  attribution baseline; full leg if feasible for `route_ms` +
  `unrouted=1452` + DEF sha256 `3804c7bf…`.
- steered-default picorv32 posture: untouched by construction
  (no default-path change); spot re-verify only if a shared code
  path moved.
- Optional jpeg spot leg (`jpeg.drt.perf-jpeg-2` showed 140 M-eval
  single-net closures) if time permits — same counters, no parity
  requirement beyond no-regression.

Gate: decision.md hard gates 1–4 met or the residual row is
recorded with numbers.

## Step 5 — records + extracts

- `docs/results.md`: new dated entry — attribution numbers, chosen
  option, before/after iter-6 `closure=`/`cl_pairs`/`search=`,
  DEF sha256, counter-semantics paragraph (which `cl_*` dropped and
  why), full-leg `route_ms`/`unrouted` if run.
- `docs/e6-drt.md`: extend the closure-frontier paragraph (~880)
  with the `add`-scan bound / `cand` dedup and measured numbers.
- `docs/status.md`: posture line for s4+displacer if the residual
  changed.
- Commit extracts `tests/designs/{gcd,picorv32}/*.drt.closure-pairs.*.log`
  per the `.log` convention (raw `runs/` logs stay gitignored).

## Step 6 — commits

- `perf:` functional change (+ version bump) — maze.rs index/dedup
  + counters if not already committed separately.
- `test:` unit pins if split.
- `docs:` results/e6/status + extracts.

Gate: `git status` clean; agent trailer on every commit; no
`.kurena/` internals or `runs/` touched.

## Explicit non-goals

- No route-affecting knob, no default-posture change.
- No history rewrite; observational-counter drops are documented,
  not hidden.
- No committing multi-MB raw logs or the 6 MB DEF — digest +
  extracts only.
