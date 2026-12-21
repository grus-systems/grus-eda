# cts-drive-strength — Documentation checklist

## `docs/e5-cts.md`

- **§2.5 Buffer sizing** — rewrite: keep the `c_est` description,
  add the wire-severity term (`group_wire_tau_ns` formula, units,
  centroid choice), `WIRE_UPGRADE_TAU_NS` threshold + where its
  calibration lives, the `[root_buf] ++ buf_list` dedup'd candidacy,
  strongest-admitted fallback, `MacroId` return. Rationale paragraph:
  the committed variance-probe slope evidence (0.298 vs 0.062
  ps/µm), wire R → arrival variance mechanism, why `root_buf` reuse
  (strongest configured member, zero config surface). Replace the
  stale "all non-root buffers are clkbuf_8 at construction" outcome
  sentence with the measured post-change mix.
- **§2.8** — one line: interior `clkbuf_16` may now appear at
  construction; strength order unchanged, pos-0 buffers are never
  down-targets.
- **§2.9** — no change expected; cross-check the dummy-cap
  description still reads correctly (pin caps only).
- **§2.10** — note under `--root-buf`: the flag's macro is also the
  interior upgrade member when severity clears the threshold (no new
  flag; behavior note only).
- **§3 report schema** — `tree_buffers` row: interior clkbuf_16 now
  possible; no schema change.
- **§4 tests** — add the new test rows to the table.
- **§5 gaps** — update whichever bullets the measurement moves (the
  level-shift bullet references "construction-time sizing" as a
  needed operator — this ticket is drive-strength sizing, not level
  padding; state precisely what improved and what remains).
- **§6 e2e table** — re-measured gcd/picorv32 values; floor lineage
  sentence extended with this ticket's re-pins if any.
- Header/version note per file convention (check how prior tickets
  dated their edits).

## `docs/results/2026-12.md` + `docs/results.md`

- New dated entry per `measurement.md` §4 (calibration histogram,
  threshold, before/after table for both designs and every
  acceptance metric, iteration record, golden regen, floor lineage,
  determinism hashes, verify-lane summary, not-run list).
- `docs/results.md`: month count 107 → actual (`rg -c "^#{2,3}
  2026-" docs/results/2026-12.md`), prepend latest-entry line.

## `docs/status.md`

- E5 row: update only if the measured outcome changes a verdict or
  named residual (the strict-bound status likely stays PARTIAL —
  say what moved).
- Follow-up #4 ("construction-time sizing or uniform level
  padding"): this ticket ships construction-time *drive-strength*
  sizing — update the line to record what it bought and what
  residual mechanism remains (e.g., level shift vs drive strength
  are different operators).

## `tests/designs/README.md`

- `gcd.cts.ours.def` row: new buffer/component/net counts **iff** the
  golden regenerated.
- No other rows — probe harnesses and census JSONs are untouched by
  acceptance.

## Explicitly not touched

- `tests/designs/jpeg/cts_probe*.sh`, `emit_cts_probe*.py`,
  `cts_*_probe_ref*.tcl` — measurement-only, hash-pinned.
- `tests/designs/jpeg/cts_probe_census.json`,
  `cts_variance_probe_census.json` — historical records.
- `kurena/tasks/*/spec|design` of other tickets; `.kurena/` config.
