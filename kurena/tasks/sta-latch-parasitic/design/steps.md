# sta-latch-parasitic — Steps

Ordered so each step leaves the tree runnable. Commit boundaries follow
the kurena one-ticket-one-commit convention; the implementer commits,
this doc only sequences the work.

## Step 0 — Fixture skeleton + OpenSTA acceptance probes

- Write `latch_parasitic.def` (fixture.md §1) and `propagated.sdc`
  (§2, initial `T = 4.0` ns, placeholder delays).
- Probe P1/P2 (`probe.md`) in the container on the DEF alone:
  endpoint census, `u_icg/GATE` presence, `report_pulse_width_checks`
  row count, borrow-window slack distribution via
  `report_checks -path_delay max -endpoint <pin>`.
- Tune period / comb depth / `set_input_delay` until latch-D arrivals
  span the window with 1–3 past the cap (probe.md P3). Record the
  final numbers for `docs/results.md`.

## Step 1 — SPEF + coupling probe

- Write `latch_parasitic.spef` (fixture.md §3) covering all signal
  nets; designated coupling net with `C ≈ 0.2–0.4` pF.
- Probe P1: `read_spef` acceptance, port-node handling, header-total
  warnings, coupling-cap delay signature vs the zero-wire run
  (`report_checks`/endpoint arrival on the victim pin).

## Step 2 — `generate_ref.sh` + golden

- Write the script per fixture.md §4 (scratch-dir intermediates,
  `zero_wire` + `spef` modes, endpoints + pulse rows).
- Run it in the container; inspect the golden: endpoint count,
  violation counts, pulse rows, per-endpoint ours-vs-OpenSTA preview.
- Commit fixture + script + golden together (golden must come from the
  committed script, run as written — AGENTS.md §7.1; rerun and
  `git diff` before committing).

## Step 3 — Golden tests

- Add the two `compare_sta_edge` tests (api.md §1).
- `cargo test -p grus-eda-core sta_edge_latch_parasitic` — iterate.
  Divergence on the pipe-interior latch-D endpoints → probe.md P4:
  this is the through-latch `dly` gap; fix or name precisely, never
  widen `Tol`.

## Step 4 — Dedicated checks test

- Add `test_sta_edge_latch_parasitic_icg_latches_spef` (api.md §2):
  skipped-count asserts, latch-D census, `u_icg/GATE` presence,
  coupling-nonzero proof (ours delta + golden delta).
- Prove the test can fail (AGENTS.md §7.7): e.g. zero the coupling cap
  in the SPEF → coupling assert must go red; restore.

## Step 5 — Measurement + docs

- probe.md P5 timing run; record wall ms + `sta.eval.walk` count +
  latch/latch-D census.
- `docs/results.md` dated entry: design, both modes' WNS/TNS/
  violations, per-endpoint worst residuals, coupling deltas (ours +
  OpenSTA), wall time, eval count, named residuals (incl. the
  through-latch `dly` status), what ran vs untested.
- `docs/e3-sta.md` "Not scheduled" latch bullet: add one sentence —
  borrowing under SPEF + ICG now covered by `sta_edge/latch_parasitic`.
- `tests/designs/README.md` `sta_edge` section: add the
  `latch_parasitic` bullet (deferred-check-arcs precedent).
- `Cargo.toml` `[workspace.package] version` 0.17.1 → 0.17.2 (+
  `Cargo.lock` via `cargo check`/`build`).

## Step 6 — Verify

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
- Rerun `tests/designs/sta_edge/latch_parasitic/generate_ref.sh`
  end-to-end → `git diff --exit-code` on the fixture dir (CI `generate`
  job does the same for all `sta_edge/*`).
