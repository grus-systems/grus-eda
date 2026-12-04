# attribution — separating scan cost from frontier pops

The headline `cl_pairs=2,838,378,295` is `cl_pair_evals` — `cand`
pops — not the `notch_axis` evaluations inside `LayerPieces::add`.
Before choosing a fix we need the four volumes that decide between
"bound the scan" and "shrink the frontier":

| volume | definition | decides |
|---|---|---|
| pair tests | `notch_axis` calls inside `add` (+ `new`) | scan cost if ≫ `cl_notch_pairs` |
| `cl_notch_pairs` | `notch_axis → Some` generations (exists, unprinted) | candidate yield of the scan |
| `cl_pair_evals`/`cl_pairs` | `cand` pops (printed) | frontier pop volume = wall driver |
| `cl_seen_skips` | pops failing `seen.insert` (exists, unprinted) | duplicate-rect pop waste |
| `cl_try_fills` | pops reaching `try_fill` (exists, unprinted) | genuine adjudications |
| map/cand size | per-`LayerPieces` maxima | whether pops ≈ fills×map is literal |

## Counters to add/print

`RoutePhases` already carries `cl_notch_pairs`, `cl_seen_skips`,
`cl_try_fills`, `cl_pieces`, `cl_fills`, `cl_fix_rounds`,
`cl_fp_rounds`, `cl_void_calls`, `cl_void_fills`, `cl_void_ns`,
`cl_fill_ns`, `cl_build_ns`, `cl_scan_rects`. They are
`pub(crate)`, summed by `AddAssign`, and never read by a routing
decision — printing them changes no output.

New fields (same observational rules):

| field | incremented at | question |
|---|---|---|
| `cl_pair_tests` | each `notch_axis` call in `LayerPieces::new` + `add` | total pair-test volume (= fills×map + new pairs) |
| `cl_map_max` | `max(map.len())` after each `add`/`new` per layer | real map size (spec's ~6.7 K is a guess) |
| `cl_cand_max` | `max(cand.len())` after each `add`/pop drain | frontier breadth |
| `cl_add_calls` | `LayerPieces::add` entries | fills + void fills that scan |

Print on the existing `GRUS_DRT_TIMING` lines only (no new knobs):

- `drt: phases iter=` and `drt: hard done`: append
  `cl_tests={} cl_notch={} cl_skips={} cl_trys={} cl_mapmax={} cl_candmax={}`
  (`cl_pairs`/`cl_fills`/`cl_rejects`/`cl_fixr`/`cl_fpr`/`cl_voids`/
  `cl_solid` already print).
- `drt: hard top` rows already carry `cl_pair_evals`/`cl_fills`/
  `cl_rejects`/`closure_calls`; add `cl_skips`/`cl_trys` so the
  straggler net's regime is visible per-net.

`SlowNet` gains `cl_seen_skips`/`cl_try_fills` (folded like the
existing `cl_*` fields through `ArmOutcome.phases` — no shared
mutable state, rayon contracts untouched).

## Leg protocol

Reuses the res-hist-mem M1 command shape; run in the **main
checkout** with the worktree-built binary, detached:

```
cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda
TLEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
LEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
GRUS_DRT_TIMING=1 \
  nohup <worktree>/target/release/grus-eda drt \
  --tlef $TLEF --lef $LEF \
  --def tests/designs/picorv32/picorv32.placed.def \
  --guide tests/designs/picorv32/picorv32.guide \
  --out-def tests/designs/picorv32/runs/drt-closure-pairs/picorv32.drt.s4.attr.def \
  --reference tests/designs/picorv32/picorv32.drt.reference.json \
  --no-self-drc \
  --res-hist-step 4 --ripup-mode displacer \
  > tests/designs/picorv32/runs/drt-closure-pairs/route-attr.log 2>&1 &
```

- `GRUS_DRT_MEM=1` is **not** needed (no memory question); keep
  `GRUS_DRT_TIMING=1` for the phase lines.
- Iter-6 is the straggler (~97 min into the search). To avoid a
  second full leg for attribution, run `--max-iters 6` if the CLI
  supports stopping after iter-6 emit-skip, **or** accept the full
  leg once and reuse it as the pre-fix baseline for the post-fix
  A/B (preferred — one leg serves both). Verify `--max-iters`
  semantics before relying on it; the phases lines for iter-6 are
  what matter, not the emit block.
- gcd smoke first (~20 s): same command with `gcd.placed.def` /
  `gcd.guide` / `gcd.drt.reference.json` into
  `tests/designs/gcd/runs/drt-closure-pairs/` — validates the new
  fields parse and are sane before the long leg.

## Reading the result

Let `T = cl_tests`, `N = cl_notch_pairs`, `P = cl_pairs
(=cl_pair_evals)`, `K = cl_seen_skips`, `F = cl_try_fills`,
`D = cl_fills`, `M = cl_map_max`, `C = cl_cand_max`,
`A = cl_add_calls`.

| observation | reading | points to |
|---|---|---|
| `T ≈ A×M` and `N ≪ T` (scan rejects most) | pair tests wasted on non-candidates | `options.md` O1 (spatial index) |
| `P ≈ K` and `F` small (pops mostly seen-skips) | frontier full of duplicate-rect pairs | `options.md` O2 (cand rect-key dedup) |
| `P ≈ N` and `N` large with `F` large | genuine distinct-pair frontier | named residual — output-affecting to shrink |
| `C` huge relative to `F` | `cand` breadth drives pop cost | O2 and/or O3 (container) |
| `cl_void_ns`/`cl_void_fills` material | secondary term | one line in results; O4 opportunistic |

Cross-checks: `T ≥ N ≥ P_insertions ≥ P`; `P = F + K + (notch-None
pops, expected ~0)`; `D ≤ F`; `cl_fix_rounds ≈ D + cl_fp_rounds`
(existing identity, keep it green).

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `RoutePhases` fields,
  `AddAssign`, `SlowNet`, emission sites, `LayerPieces` counters.
- `tests/designs/{gcd,picorv32}/runs/drt-closure-pairs/` — leg
  outputs (gitignored); committed extracts per the `.log`
  convention.
