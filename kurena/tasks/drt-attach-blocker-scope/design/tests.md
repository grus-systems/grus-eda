# drt-attach-blocker-scope — Tests

## Unit tests (`maze.rs` test module)

- `steer_offers` helper (~12074): update to per-node `blk` rows
  mirroring production; assertions on prices/cls unchanged.
- `attach_fx` callers (~11803–11973): unchanged — they pass a
  throwaway `AttachBlockers`.
- No existing unit test asserts `blk_*`/`blk_nets` contents or the
  offer-class census fields — nothing to re-pin here. (The
  `foreign_gate_off` skip-count asserts at ~10705 stay valid:
  collection still happens on hard verdicts.)

## Probe legs (`tests/drt.rs`)

| Leg | Ignored? | Expected movement |
|---|---|---|
| `test_unrouted_probe_picorv32_s4` | yes (release) | route_digest, `PICORV32_S4_DEF_XXH3`, unrouted nets/pins, class counts, crosstab cells + `refusal_skips`, bridged-union counts, `offer-blk blk_net`/`blk_pin` lines — all re-measured and re-pinned |
| `test_unrouted_probe_gcd_s4` | yes (release) | same, vs `GCD_S4_*` consts (~2489) |
| `test_unrouted_probe_picorv32` | yes (release) | **no literal moves** — digests/DEF/class/crosstab pins hold; only printed `offer-blk` lines shrink |
| `test_unrouted_probe_gcd` | no | same non-regression; must pass in the normal suite unchanged |
| `test_unrouted_probe_{gcd,picorv32}_steer` | yes | duplicate default-posture legs — same non-regression expectation |
| `test_unrouted_probe_deterministic_gcd` | no | green; compares full `AttachCensus` across runs — narrowed sets must be deterministic |
| `test_maze_determinism{,_picorv32}` | no | green; `leg.attach` census equality across double runs |
| `test_emit_determinism`, `test_e2e_ours_def_deterministic_gcd` | no | green — DEF emission path untouched |

Re-pin procedure: run the leg, read the assertion diff, update the
literal/const **only** where the route legitimately moved (s4
postures). Record old → new in the commit message and
`docs/results.md`. Never hand-derive a digest — copy the printed
value from a green run's output. Also update the legs' doc
comments that cite the v0.18.8 numbers (e.g. gcd s4's "collapses
35 -> 10 pins" ~3300, picorv32 s4's "unrouted=1094" ~3401) —
stale comments are a docs-drift violation (AGENTS §7.8).

`attach_crosstab_lines` (~2809) asserts `census_missing == 0` and
cell-sum coverage — structural, unaffected. The `offer-blk` lines
(~2822–2832) are print-only; capture the before/after sums as the
blocker-count evidence for `docs/results.md` (this is the spec's
"measured blocker counts before/after").

Optional-but-recommended: assert the `offer-blk blk_net` total for
`neg_attach_stub` pins on the two s4 legs — it is the direct,
pinned evidence of the narrowing. If added, it goes through the
same re-pin discipline.

## Determinism

- s4 legs reproduce identical `route_digest` + DEF xxh3 across the
  baseline (Step-0) and post-change (Step-6) process runs — two
  independent processes per posture.
- `test_unrouted_probe_deterministic_gcd` + `test_maze_determinism*`
  cover in-suite double-run including full-census equality.

## DRC / antenna

`grus-eda drc --tlef <tlef> --lef <lef> --def <pre|post s4 DEF>
--reference tests/designs/<d>/<d>.drc.reference.json --json <out>`
for both designs, pre vs post s4 DEFs from
`tests/designs/<d>/runs/drt-attach-blocker-scope/`. Compare
`findings_total` per rule and antenna net/pin counts — must not
introduce findings vs the same posture pre-change (spec
acceptance). Reference the v0.18.8 committed baselines in
`docs/results.md` (gcd s4: 0 findings/0 antenna; picorv32 s4:
`met1.2` pinned residual + antenna counts — re-derive from the
committed `.drc.reference.json`, don't quote memory).

## Prove-red (AGENTS §7.7)

Widen the fold to all-node owners → gcd s4 `route_digest` must
revert to `0xb6216427a729cd1a` (`GCD_S4_ROUTE_DIGEST`) → restore.
Cheap leg chosen deliberately; record both runs.

## Suite gates

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
- Baseline legs: main checkout `dev` (pre-change, outputs survive
  merge). Post-change legs: worktree, **attended** — `approve =
  "on_pass"` deletes the worktree at merge, so no leg may still be
  in flight (kurena#39). Committed `.log` extracts are copied into
  `tests/designs/<d>/` before the run can merge; green-proof runs
  only.
