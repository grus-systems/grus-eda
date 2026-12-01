# sta-borrow-event-prop — docs

## `docs/results.md`

Append dated entries (English, per AGENTS.md §2 — every comparison
recorded, failures kept):

1. **Census entry** (step 3): date, fixtures (`latch_parasitic`
   zero-wire, `latch_parasitic` SPEF, `latchscale` s1), cone pin
   counts, event distribution (max/mean/p50/p99 + histogram), cap-demand
   table for `{4,8,16,32}`, uncapped-vs-capped `eval_sta` wall time,
   chosen `EVENT_CAP` + one-line justification.
2. **Step-4 delta entry**: per moved fixture (`latch_parasitic` both
   modes, `latch_borrow`, `latchscale`), WNS/TNS/hold + endpoint-field
   deltas vs pre-change baseline, `sta` wall time.
3. **Final entry**: strict-test outcome (green or re-pinned + residual
   field list with magnitudes), `u_la3/D` arrival before/after
   (4.251 → ~2.130 ns expected), full `sta_edge` matrix status,
   `cargo test --workspace --profile verify` + clippy results, wall
   time vs baseline, cap-sensitivity result for `latchscale`.
4. Any escalated residual (slew-reuse reappearance, cap accuracy loss)
   gets its own entry with root cause — never folded silently into a
   pass.

## `docs/e3-sta.md`

Update the latch/borrow paragraph (the section that currently
describes the collapsed-arrival residual — find via the `latch` /
`borrow` mentions around the E3 latch discussion): state that
per-launch `ArrivalEvent` state now lives on the borrow cone, latch-`D`
endpoints are scored per launch event, `EVENT_CAP` bounds the table,
and point at the `results.md` census + delta entries. Keep it to what
the code does — no claims beyond the recorded numbers.

## `docs/status.md`

E3 row: update the latch-borrow residual line — the
`latch_parasitic` strict-test status (green or pinned-with-lineage),
remaining named residuals only. Cross-check tolerances table needs no
change unless a tolerance moved (it shouldn't — the fix improves
accuracy toward OpenSTA, not away).

## Version

`Cargo.toml` `[workspace.package] version` `0.17.3` → `0.17.4` and
`Cargo.lock` in the same commit as the first output-changing code
(steps.md step 4 or earlier if an earlier step changes behavior).
Per AGENTS.md §5 the bump rides the functional commit, not a separate
one.

## Files

- `docs/results.md`
- `docs/e3-sta.md`
- `docs/status.md`
- `Cargo.toml`, `Cargo.lock`
