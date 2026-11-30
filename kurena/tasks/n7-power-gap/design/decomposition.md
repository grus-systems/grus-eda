# n7-power-gap — Gap decomposition

The acceptance requires the attribution table in `docs/results.md`
*before* fixes, split by power group and attributed to the named
residuals with measured contributions. This file specifies the
instrument; the BEFORE numbers are already measured (overview.md table)
and are re-recorded through the committed path in step 1 so every figure
is reproducible (AGENTS.md §7 rule 1).

## What the decomposition must show

For `gcd` and `picorv32`, ours vs OpenSTA `report_power`:

1. **Group split** — Sequential / Combinational / Clock ×
   internal / switching / leakage / total. Answers "which group carries
   the −43~72 %".
2. **Component attribution to the named residuals** — the measured
   answer: the gap is carried almost entirely by the *unknown-net
   semantics* residual, specifically that our `propagate` is a single
   Kahn pass leaving every sequential-feedback cone `Unknown {0,0}`
   (zero switching, zero combinational internal downstream). The other
   named residuals contribute measurably smaller terms, quantified after
   the fix lands (decomposition.md §After).
3. **Top instance divergences** — per-instance component join, printed
   by the diagnostic test, to catch a residual the group split hides
   (e.g., one cell type misattributed).

## Instrument changes — `tests/designs/generate_irdrop_ref.sh`

Step A already runs `report_power -digits 6` (group table lands in
`irdrop_a.log`) and step B already parses every `inst_power.rpt` row's
four floats (`internal switching leakage total name`) — it currently
keeps only `total`. Both extensions are parse-only; **no new OpenROAD
process is needed** and the embedded/STA/zeroed solve legs are
untouched.

**Step B additions:**

- Parse the `report_power -digits 6` group table out of `irdrop_a.log`
  (rows `Sequential|Combinational|Clock|Macro|Pad` plus the `Total`
  row, fields `internal switching leakage total pct`). Emit
  `power_groups` into `step_a.json`:
  ```json
  "power_groups": {
    "Sequential":    {"internal_w": …, "switching_w": …, "leakage_w": …, "total_w": …},
    "Combinational": {…}, "Clock": {…}, "Macro": {…}, "Pad": {…},
    "Total":         {…}
  }
  ```
  Parser asserts the exact row set — an unrecognized group or a missing
  `Total` row fails the script (same no-default-fill rule as the rest of
  step B).
- Emit `runs/irdrop/inst_power.components.tsv` beside `inst_power.tcl`:
  one line per report row, `name<TAB>internal<TAB>switching<TAB>leakage
  <TAB>total` reusing the already-parsed floats (names may contain `[`/`]`
  escapes — TSV fields are literal, no Tcl bracing needed). Size check:
  picorv32 ≈ 10 205 rows × ~70 B ≈ 0.7 MB — under the 1 MB golden rule;
  the script asserts `< 1_000_000` bytes and fails loudly otherwise
  (fallback would be per-cell-type aggregation, decided only if the
  assert fires).

**Step D additions:**

- Copy the TSV to `<design>.irdrop.inst_power.components.tsv` and record
  `components_file`, `components_size_bytes`, `components_sha256_16`
  inside `inst_power_feed` (mirroring the existing `feed_*` triple).
- Copy `power_groups` verbatim into the reference JSON top level.

Regenerate both designs with the committed script (container legs, same
as the E8 reference flow); `git diff` must show only the new keys/files —
the voltage CSVs and `inst_feed_total_w` are invariant under this change
(the feed itself is untouched). If any golden scalar moves, the run is
invalid and the cause is investigated before proceeding (E0 rule 1).

## Diagnostic test — `crates/grus-eda-core/tests/irdrop.rs`

New `#[test] fn test_n7_power_decomposition()` (diagnostic, prints —
same role as `test_irdrop_reference_power_axis`, which stays
untouched):

- Reuse `load_design(name)` — it already returns `report.groups`,
  `report.instances` (per-instance `internal_w/switching_w/leakage_w`),
  `n7_total_w`, `feed_total_w`, and the parsed reference JSON. Extend
  `LoadedDesign` with `power_groups` (from the new JSON key) and
  `components` (parsed TSV → `BTreeMap<name, (f64,f64,f64,f64)>`), with
  the same fail-loud missing-input discipline.
- Print, per design, a markdown-ready table: rows = power group,
  columns = ours int/sw/leak/total vs OpenSTA int/sw/leak/total vs delta
  — the exact shape of the results.md entry.
- Per-instance join: ours `instances[i]` ↔ TSV row by DEF cell name;
  print the top-10 |Δtotal| divergences with component splits. Assert
  only structural facts (row counts match `num_cells`, TSV total column
  sums to `inst_feed_total_w` within 1e-12 — the same check the feed
  already performs), never value tolerances — this is a measurement
  instrument, not a gate.

## The BEFORE record

`docs/results.md` gains a dated entry containing:

- The group table above (ours vs OpenSTA, both designs) — already
  measured; re-emitted through the committed test so the recorded
  numbers are tool output, not transcription.
- The attribution paragraph: measured origin counts
  (`unknown=232` gcd / `6602` picorv32 vs OpenSTA `unannotated 931` gcd
  resolving to `propagated`), the per-pin probe result, and the named
  residual assignment — **unknown-net semantics / sequential-feedback
  propagation** carries the gap; zero-wire switching, state-weighted
  `when` leakage, per-pin annotation, override precedence, and
  user-input accounting are quantified *after* the fix as the residual
  table (they cannot be isolated before it, because the unknown cones
  mask them).
- `inst_feed_total_w` before-deltas: gcd `2.849576e-4` vs
  `1.036152e-3` (−72.5 %), picorv32 `8.127580e-3` vs `1.439582e-2`
  (−43.5 %) — recomputed by the test from the committed artifacts.

## After the fix — residual re-decomposition

The same test re-run post-fix produces the AFTER table. Expected shape
(prediction, not a claim): switching and combinational internal move
from ~0 to OpenSTA's magnitudes; remaining deltas get attributed to the
still-named residuals with measured contributions — e.g., the
~2–4 % sequential-internal driver-pin-cap delta already recorded on
`mb`, any `when`-leakage state-weighting gap now visible on real cells,
and whatever the cyclic iteration leaves unconverged (autonomous cones
OpenSTA also marks unknown should now agree). Whatever cannot be
closed is named in `docs/status.md` N7 + `docs/results.md` with numbers.
