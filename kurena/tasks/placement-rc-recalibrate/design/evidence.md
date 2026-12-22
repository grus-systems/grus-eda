# placement-rc-recalibrate — evidence plan (revision 2)

This follow-up adds exactly two kinds of evidence: the missing
strict-argmin STA leg (sweep.md) and fresh `placement_rc` residuals
for comment provenance. It does **not** re-run the sweep, change
constants, or regenerate committed goldens.

## Artifact preconditions

All inputs are gitignored probe artifacts already produced by the
landed run; verify presence before starting, do not regenerate:

- `tests/designs/gcd/runs/placement-tree-probe/
  calibration.pd.sweep.fine.jsonl` (+ `.box.jsonl`)
- `tests/designs/{gcd,picorv32,jpeg}/runs/placement-tree-probe/
  joined.*.jsonl`
- `tests/designs/{gcd,picorv32}/runs/placement-tree-probe/
  sta.<design>.pd.json` — shipped-fit `(1.04, 5.7e-5)` summaries
- placed DEFs/SDCs and routed SPEFs used by the original run

Release binaries: `cargo build --release -p grus-eda` and
`cargo test --release -p grus-eda-core --no-run`.

## A. Sweep audit evidence

1. Derive the fine-grid top-15 score/worst-case table and the
   explicit old/#2/argmin/shipped terms with the committed-helper
   snippet in sweep.md. No Rust or Python file changes.
2. Emit + STA the strict argmin per sweep.md. Preserve the
   shipped-fit `sta.<design>.pd.json` summaries before they are
   overwritten; restore `calibration.json` ×3 afterward.
3. Shard records: top-15 table, tie-break table with no blank STA
   cells for emitted candidates, the exact emitted/STA'd point list,
   and the argmin `delta_max_slack_ns` median/mean/p90 for gcd +
   picorv32.

## B. `placement_rc` residual re-measurement

Purpose: the `*_PLACEMENT` doc comments must cite residuals measured
under the shipped `(1.04, 5.7e-5)` constants, not the old
`(1.4, 3e-5)` fit. Floors are unchanged; this is provenance only.

### B.1 Host-side STA JSON

For each design `d` in `gcd picorv32 aes ibex` (jpeg stays
`#[ignore]`d, OpenSTA #582):

```bash
PDK="$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd"
target/release/grus-eda sta \
  --lib "$PDK/lib/sky130_fd_sc_hd__tt_025C_1v80.lib" \
  --tlef "$PDK/techlef/sky130_fd_sc_hd__nom.tlef" \
  --lef "$PDK/lef/sky130_fd_sc_hd.lef" \
  --def "tests/designs/$d/$d.placed.def" \
  --sdc "tests/designs/$d/$d.sdc" \
  --parasitics placement \
  --json "/tmp/grus-$d-placement-sta.json"
```

### B.2 Comparator (heredoc, not committed)

Compare `/tmp/grus-$d-placement-sta.json` against
`tests/designs/$d/$d.sta.reference.json` → `placement_rc`:

- Join endpoints by `pin`; assert equal counts and no set diff
  (same as `compare_design_files`).
- For each of the 8 endpoint fields, compute `abs(ours − ref)` and
  `abs(diff) / abs(ref)`; track per-field maxima and argmax pins.
- Summary diffs for `wns_max_ns`, `tns_max_ns`, `wns_min_ns`,
  `tns_min_ns` (absolute; TNS relative diff too for ibex).
- Collapse to comment metrics:
  `max |arr| = max(max_arr_ns, min_arr_ns abs diffs)`,
  `max |slack| = max(max_slack_ns, min_slack_ns abs diffs)`,
  `max slew rel = max(max_slew_ns, min_slew_ns relative diffs)`.

Caveat: CLI `--json` endpoints use the default worst-polarity pick;
`compare_design_files` can resolve ≤2 ps slack ties toward the
reference. Cross-check in B.3 — if the printed relative diffs match
the comparator's, the CLI numbers carry the same semantics for the
maxima being quoted.

### B.3 Rust-test cross-check

```bash
cargo test -p grus-eda-core --lib placement_rc_matches_opensta \
    -- --nocapture
```

Runs gcd/picorv32/aes/ibex (jpeg ignored). Each prints
`max relative diff per field`; compare field-for-field with the
comparator's relative maxima. Expect all four tests green inside
the existing `*_PLACEMENT` floors. If a relative max disagrees beyond
float noise, the tie-break matters — fall back to temporarily
instrumenting `compare_design_files` to print absolute diffs, run,
and revert before commit (do not commit instrumentation).

Planning-time results (release binary + the B.2 comparator +
`placement_rc_matches_opensta --nocapture`, run during design — the
implementer re-runs and quotes its own numbers): all four tests
green; CLI-measured maxima were gcd max|arr| 0.364 / max|slack| 0.312
/ slew rel 0.475, picorv32 2.357 / 2.317 / 1.643 / |TNS| diff 397.1,
aes 2.174 / 2.190 / 1.434 / |TNS| diff 295.2, ibex 6.746 / 6.715 /
2.047 / TNS rel ≈ 0.46 — every value inside its current floor
(gcd slew 0.475 vs 0.5 and ibex TNS rel ≈ 0.46 vs 0.5 are the tight
ones; quote the implementer's fresh numbers, not these).

## Shard table/doc requirements

Amend the **existing** `placement-rc-recalibrate` entry in
`docs/results/2026-12.md`; do not add a new dated entry and do not
touch `docs/results.md` (entry count and latest bullet unchanged).

Required edits:

1. **Sweep provenance**: add the top-15 fine-grid audit table and
   the explicit worst-case-term definition; state that no sweep was
   re-run for this follow-up.
2. **Shipped point and tie-break**: fill the argmin STA cells; name
   the emitted/STA'd candidates exactly (strict argmin, score #2,
   shipped box winner); correct the old-point worst-case term using
   the four-surface definition (the `(1.4, 3e-5)` worst is the
   picorv32 term, not the jpeg-only ~0.186 value); keep the
   before/after evidence numbers unchanged.
3. **Coupling share**: replace the ambiguous percentage sentence
   with the aggregate estimated-cap share
   `Σ κ·c_pf / Σ(α·w_pf + κ·c_pf)` per case-surface, old → new
   ≈ 0.245–0.269 → 0.453–0.485 (verify against the joined JSONLs).
4. **Goldens/regression**: add a short review-follow-up note —
   `*_PLACEMENT` comments re-measured under `(1.04, 5.7e-5)` with
   the new max residuals; floors/goldens unchanged. Record the
   low-item dispositions (top-15 table included; axis guard
   documented as acceptable for the committed finite invocations,
   naming the residual NaN/tiny-step gap).
5. **Not run / caveats**: update the "two emitted STA legs" phrasing
   to the actual emitted set; keep the jpeg/no-STA and gitignored
   `runs/` caveats.

## Guardrail

No ship-decision change: `CALIBRATED` stays `(1.04, 5.7e-5)`. If the
new argmin STA leg contradicts the recorded rationale, stop and
escalate per sweep.md rather than editing constants in a docs fix.
