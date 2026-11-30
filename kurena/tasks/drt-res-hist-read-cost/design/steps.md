# steps — ordered plan

Profile → fix-by-measurement → re-measure → gate. Each numbered
step is one logical commit (measurement legs produce doc commits,
not code). Conventional Commits, English, explicit paths only
(never `git add -A`), agent trailer on every commit. Workspace
version bumps patch on the first functional (non-docs) commit per
AGENTS §5 — the instrumentation commit counts.

## Step 0 — Preconditions

- HEAD = `9319326` on `kurena/drt-res-hist-read-cost`; tree clean.
- Confirm `tests/designs/picorv32/` artifacts are seeded
  (`workflow.toml` `worktree_seed`) — legs need
  `picorv32.placed.def`, `picorv32.guide`,
  `picorv32.drt.reference.json`.
- PDK paths per `docs/results.md` convention (`$HOME/.ciel/sky130A/…`
  — same as prior legs).

## Step 1 — `ResStats` instrumentation (commit: `feat:` or `chore:`)

Per `profile.md` §1–2, all inside `maze.rs`:

- `ResStatsSlot`/`ResStats` beside `ScanStats` (reuse
  `STAT_SLOTS`/`STAT_TICKET`/`STAT_SLOT`); counters per the table.
- `ResHist` gains `stats: ResStats` (`#[derive(Default)]` preserved
  via manual `ResStats::default`).
- Increments: `pops` in `extend_once`'s PQ loop; `ecalls`/
  `ecalls_res`/`edges_priced`/`cells_edge`/`keys_edge`/`gets` in
  `edge_cost`; `cells_attach`/`keys_attach`/`attach_cands`/`gets`
  in `try_pin_paint`; `cells_write`/`keys_write` via
  `cells_sorted`'s call into `cells`; `fhits`/`demand_keys` in
  `record_hits`/`apply`.
- `cells()` site attribution: `CellSite` tag param or per-site
  bumps at call sites — whichever diff is smaller.
- Emission: per-iteration `drt: res iter=N` deltas in the existing
  `if timing` block; `drt: res totals` at exit; cumulative
  `res pops=… ecalls=… gets=… att=…` appended to both
  `drt:   net[…]` print sites.
- Smoke: `cargo check --workspace`, clippy clean (the counters
  must not trip `-D warnings`), `cargo test --profile verify
  -p grus-eda-core --lib` (unit pins incl. `assert_sync_send`).

## Step 2 — Profile legs (measurement; `docs:` commit for results.md)

Per `profile.md` §3, sequential where wall matters:

1. gcd step-4 full leg — counters validated on a finishing leg.
2. picorv32 step-0 full leg — baseline counts + acceptance
   baseline (`route_ms`, RSS, unrouted, `iter_prov`).
3. picorv32 step-4 bounded leg — `sample` windows during iter-2,
   kill per the criteria, record partial counters.

Append the **pre-fix profile split** to `docs/results.md` (dated
entry, `profile.md` §5 shape) — this satisfies acceptance item 1
*before* any fix is chosen. Commit `docs:`.

## Step 3 — Fix selection + implementation

Apply the `options.md` decision matrix to the recorded profile.
Implement the chosen option(s) in `maze.rs` (+ `tests/drt.rs` pins
if the surface moves). If R1 is chosen, it may land as its own
commit ahead of the profile-driven pick — it is
output-invariant on both step values. Each fix is its own commit;
record the decision-matrix row and the profile evidence in the
commit body.

## Step 4 — Re-measure

- gcd `--res-hist-step 4` full leg: unrouted census, `route_ms`,
  `iter_prov` tail, peak RSS vs the step-0 leg (acceptance:
  gain preserved or honestly regressed — numbers either way).
- picorv32 `--res-hist-step 4` full leg — must complete; record
  `route_ms`, unrouted census, `iter_prov` tail, peak RSS vs the
  step-0 leg from Step 2.
- If the cost model moved (R2a/R3a/R3c): gcd-only step sweep
  {2,4,8}.
- Step-0 spot-check on the final binary: `GCD_ROUTE_DIGEST`,
  `GCD_OCC_OFF_DIGEST`, routed-DEF digest — byte-identity proof
  (the verify-profile tests cover this; one release gcd leg
  confirms `iter_prov`/counts unchanged).

## Step 5 — Gate + docs + verify

- Gate decision per `overview.md`: bound met + evidence good →
  prepare the default-flip **decision card** (data table, no
  silent flip); else `RES_HIST_STEP_DEFAULT = 0` stands, reason
  recorded.
- `docs/results.md`: dated entry — profile split (already in),
  fix chosen + why, before/after table, gate outcome.
- `docs/e6-negotiation.md`: §2 constants table + §6 knobs for any
  moved knob; §2 mechanism text only if semantics changed.
- `docs/e6-drt.md` §7: res-hist paragraph for cost-model/read-path
  changes (memo, cap, quantum, storage).
- `docs/status.md`: only if the gate flips the default or the
  mechanism status line moves.
- Verify trio per `workflow.toml`: `cargo test --workspace
  --profile verify`, `cargo clippy --workspace --all-targets --
  -D warnings`, and `sta-regression` only if a spec `## Verify`
  selects it (environment failure → report, don't mark verified).
- Re-card with `kurena show drt-res-hist-read-cost`.

## Files

Same superset as `overview.md` §Files.

- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/tests/drt.rs`
- `crates/grus-eda/src/main.rs`
- `Cargo.toml`
- `docs/results.md`
- `docs/e6-negotiation.md`
- `docs/e6-drt.md`
- `docs/status.md`
- `kurena/tasks/drt-res-hist-read-cost/`
- `kurena/tasks/drt-res-hist-read-cost/design/`
