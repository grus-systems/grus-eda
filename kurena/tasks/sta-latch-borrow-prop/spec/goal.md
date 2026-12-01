# sta-latch-borrow-prop: fix latch-Q borrow-launch arrival propagation

`sta-latch-parasitic` (fixture `tests/designs/sta_edge/
latch_parasitic/` — latch-dominant sky130 DEF + SPEF + SDC,
OpenSTA reference in the pinned container) exposed a real
pre-existing engine bug that every prior fixture missed: **latch-Q
borrow-launch propagation emits systematically late arrivals**.
Measured on the committed fixture vs the OpenSTA golden:

- `u_la3/D` max arrival ours **4.25 ns** vs ref **2.13 ns** (~2×
  late); strict golden mismatches 27 fields (zero-wire) / 101
  (SPEF)
- `wns_max` ours −0.70 vs ref −0.31; `hold_violations` 2 vs 0
  under SPEF
- the borrow-launch path is the mechanism: data launched through
  a latch's D→Q arc while borrowing propagates with the wrong
  arrival state — the reviewer assessed the fix "requires
  per-launch-event arrival state"

This is a correctness bug in merged code (borrowing model,
R5 `v0.1.68`), not a tolerance issue — it only stayed hidden
because no latch-heavy + parasitic fixture existed until now.

## Scope

1. **Reproduce + localize.** Run `grus-eda sta` on
   `latch_parasitic.def` + `propagated.sdc` + `latch_parasitic.
   spef` vs `latch_parasitic.reference.json`; find where the
   borrow-launch arrival is computed (`sta/analysis.rs` —
   latch enable-to-output arc, `D -> Q` combinational arcs,
   `latch_borrow` state) and identify exactly which state is
   missing or double-counted (per-launch-event arrival vs a
   shared/latest-arrival reuse is the reviewer's hypothesis —
   verify against the code, don't assume).
2. **Fix the model.** Implement per-launch-event arrival state
   (or whatever the localization actually requires) so
   borrow-launched arrivals match OpenSTA. Also fix the named
   adjacent low if it shares the root cause: `eval_setup`'s
   min-extreme evaluation reuses `late_time` slew instead of the
   min-arrival path's own `slew_min`.
3. **Gate honestly.** The strict golden tests in
   `sta_edge/latch_parasitic` are currently `#[ignore]`d with the
   residual named — **un-ignore them** if the fix lands inside
   the fixture tolerance; if a small residual remains, re-pin
   with lineage. `latch_borrow`, `non_dlxtn_latch`,
   `clock_gate`, and every other `sta_edge/*` fixture must stay
   green — a fix that moves them is a regression, investigate.
4. **Measure.** Before/after field-mismatch counts on the
   fixture (27/101 baseline), WNS/TNS/hold deltas, and sta wall
   time (borrowing iteration count if instrumented).

## Hard constraints

- OpenSTA is the reference — no tuning to our own output.
- Determinism preserved; no Liberty edits.
- If the true fix is larger than this ticket (e.g., requires
  arrival-state restructuring across the whole analysis), say
  so with the localization evidence and land the smallest
  correct increment — do not half-fix silently.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs` (borrow-launch
  propagation, `eval_setup` slew reuse)
- `crates/grus-eda-core/tests/` sta_edge wiring (un-ignore +
  re-pin)
- `tests/designs/sta_edge/latch_parasitic/` (reference stays
  OpenSTA-generated — never hand-edit)
- `docs/results.md`, `docs/e3-sta.md`, `docs/status.md` (E3 row)
