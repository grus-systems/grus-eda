# sta-corner-sweep: multi-corner WNS/TNS aggregation wrapper

`grus-eda sta` takes one setup lib + one hold lib per run
(`--lib`, hold-lib arg; R8 recorded multi-corner as out of
scope — "one `--lib` per run"). For signoff iteration across
PVT corners that means N manual invocations and hand-merged
tables. An external review asks for a thin wrapper: corner
sweep → per-corner WNS/TNS aggregation. This is a
quality-of-life task — keep it thin, do not grow it into a
signoff manager.

## Scope

1. **Choose the thinnest honest shape.** Options (pick one,
   justify):
   - a `grus-eda sta-sweep` (or `sta --corner <file>`) subcommand
     taking a corner table (name → setup lib, hold lib, SPEF,
     SDC overrides if needed) and emitting one JSON/markdown
     table: per-corner WNS setup/hold, TNS, violation counts,
     endpoint counts, wall time;
   - or a committed script under `tests/designs/`/`tools/`
     wrapping the CLI — acceptable only if the CLI surface
     stays untouched and the script is genuinely thin.
   Prefer the CLI subcommand if the arg plumbing is small;
   the deliverable is the aggregated table, not a framework.
2. **Corner table format.** Minimal TOML/JSON/CSV — name +
   paths per corner. Missing optional fields (SPEF, hold lib)
   inherit the base invocation's values; document the schema.
3. **Aggregation correctness.** Per-corner results must come
   from real `sta` runs (no caching tricks that skip work);
   the aggregate reports each corner's own WNS/TNS — plus an
   optional "worst corner" summary row. Timing reported per
   corner (contended honestly).
4. **Validate on real corners.** sky130 has multiple
   `sky130_fd_sc_hd` corners in the PDK (e.g., `tt`/`ss`/`ff`
   variants — check what the committed PDK provides); run the
   sweep on gcd or picorv32 across ≥2 real corners and record
   the table in `docs/results.md`. If only one usable corner
   exists locally, say so and validate the mechanics on a
   duplicated-corner config plus one real second corner if
   available.

## Hard constraints

- Thin: no scheduling, no caching layer, no result database —
  sweep = loop + aggregate.
- Existing `sta` CLI behavior unchanged; the sweep composes the
  existing command, it does not fork the engine.
- Determinism: same inputs ⇒ same table (modulo timing column).

## Files

- `crates/grus-eda/src/main.rs` (+ `grus-eda-core` only if a
  small shared arg type is needed)
- `docs/results.md` dated entry (real-corner table)
- `docs/` CLI docs if a user-facing surface is added
