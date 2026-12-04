# drt-neg-wave-blockers — Tests

## Unit tests (`maze.rs` test module)

- `UnroutedNet`/`blockers` literal constructors in the test
  module (~10693+ `fx_tally`/`attach_fx` helpers and any
  `NetOutcome::Failed` fixtures): update tuple literals to
  `WaveBlocker` — add a small `wb(layer, kind, owner)` helper if
  several sites need it.
- `test_maze_pin_collision`-adjacent assertions on
  `u.blockers.contains(&(0, 3))`-style tuples → field reads
  (`.layer`/`.kind`); strengthen with `.owner` where the fixture
  pins a known net (steps.md Step 1).
- No existing unit test asserts blocker *contents* beyond kind —
  the owner field is additive; nothing else to re-pin.

## Probe legs (`tests/drt.rs`)

| Leg | Ignored? | Expected movement |
|---|---|---|
| `test_unrouted_probe_picorv32_s4` | yes (release) | route_digest, `PICORV32_S4_DEF_XXH3`, unrouted nets/pins, class counts (`neg_wave` 1,499 → measured), crosstab cells + `refusal_skips`, `WB|` census aggregates — all re-measured and re-pinned |
| `test_unrouted_probe_gcd_s4` | yes (release) | same, vs `GCD_S4_*` consts; `neg_wave` 33 → measured |
| `test_unrouted_probe_picorv32` | yes (release) | **no literal moves** — BothParties gate keeps routes byte-identical; only record shape + `WB|` lines are new |
| `test_unrouted_probe_gcd` | no | same non-regression; must pass in the normal suite unchanged |
| `test_unrouted_probe_{gcd,picorv32}_steer` | yes | duplicate default-posture legs — same non-regression expectation |
| `test_unrouted_probe_deterministic_gcd` | no | green; compares full `AttachCensus` across runs — extension input change must be deterministic |
| `test_maze_determinism{,_picorv32}` | no | green; double-run byte-identity incl. the extended window |
| `test_emit_determinism`, `test_e2e_ours_def_deterministic_gcd` | no | green — DEF emission path untouched |

Re-pin procedure: run the leg, read the assertion diff, update the
literal/const **only** where the route legitimately moved (s4
postures). Record old → new in the commit message and
`docs/results.md`. Never hand-derive a digest — copy the printed
value from a green run's output. Update the legs' doc comments
citing the v0.18.9 numbers (picorv32 s4's "1,499 pins / 1,091
unrouted" ~3441–3455, gcd s4's class literals ~3281+) — stale
comments are a docs-drift violation (AGENTS §7.8).

`attach_crosstab_lines` (~2809) asserts `census_missing == 0` and
cell-sum coverage — structural, unaffected (wave-dead pins were
already `NotAttempted`-marked; the census shape doesn't change).

New pinned evidence (Step 2): the `WB|` owner-census aggregates on
the two s4 legs — paired/unpaired net counts, distinct kind-2
owner count, overlap vs the attach-census owner universe. These
are the acceptance's "per-pin/per-iteration numbers" made
reproducible; pin them as literals alongside the class counts.

## Determinism

- s4 legs reproduce identical `route_digest` + DEF xxh3 across
  the baseline (Step-0, main checkout) and post-change (Step-6)
  process runs — two independent processes per posture.
- `test_unrouted_probe_deterministic_gcd` + `test_maze_determinism*`
  cover in-suite double-run including full-census equality.
- The extension union is `BTreeSet`-canonical over
  `unrouted`/`u.blockers` order — thread-count independent
  (hard arm is serial; soft-arm snapshot commits don't feed the
  hard-iter `unrouted`).

## DRC / antenna

`grus-eda drc --tlef <tlef> --lef <lef> --def <pre|post s4 DEF>
--reference tests/designs/<d>/<d>.drc.reference.json --json <out>`
for both designs, pre vs post s4 DEFs from
`tests/designs/<d>/runs/drt-neg-wave-blockers/`. Compare
`findings_total` per rule and antenna net/pin counts — must not
introduce findings vs the same posture pre-change (spec
acceptance; same-rule instance growth on a legitimately changed
route is acceptable if disclosed, per card #135 precedent).
Reference the v0.18.9 committed baselines in `docs/results.md`
(re-derive from the committed `.drc.reference.json`).

## Prove-red (AGENTS §7.7)

Drop the wave-owner union (or restrict to a never-matching kind)
→ the cheap s4 leg's `route_digest` must revert to its v0.18.9
literal → restore. If the union legitimately doesn't move gcd s4,
prove-red on picorv32 s4 or prove the record red (drop `owner`
capture → census lines lose attribution) — decide from Step-6
evidence, name the choice in `docs/results.md`.

## Suite gates

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
- Baseline legs: main checkout `dev` (pre-change, outputs survive
  merge). Post-change legs: worktree, **attended** — `approve =
  "on_pass"` deletes the worktree at merge, so no leg may still be
  in flight (kurena#39). Committed `.log` extracts are copied into
  `tests/designs/<d>/` before the run can merge; green-proof runs
  only.
