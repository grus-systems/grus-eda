# measurement — what to capture and how to join it

Every number below lands in `docs/results.md` (dated entry) and
the `design/run-record.md` run record. Nothing here is
hand-derived: counts come from the emitted JSONs/logs, joins
from the named scripts/tests.

## 1. Emit leg record (per design)

From `tests/designs/<d>/runs/drt-ours/<d>.drt.ours.log` (tee'd
by `generate_drt_ours.sh`) and the driver log:

- `OURS-SHA <sha256>` of the emitted DEF; DEF byte size.
- The `guided=…` census line verbatim — `guided`, `routed`,
  `unrouted`, `projected`, `collisions`, `area_patches`,
  `area_residuals`, `iterations`, `route_ms`, `hull_masked`,
  `notch_fills`, `notch_residuals`, `hole_residuals`.
- `unrouted_kinds`, `unrouted_blockers`, `iter_progress`,
  `iter_prov` lines.
- `self_drc_verdict` / `self_drc findings_total` (picorv32's
  pinned budget is `--self-drc-tolerance 3` — the v0.16.2 emit
  was `TOLERATED findings=3`; a `CLEAN` or a >3 abort are both
  reportable outcomes).
- Wall clock of the script invocation (driver log timestamps)
  alongside `route_ms` — they differ when legs overlap.
- `OURS-DETERMINISTIC <sha>` for gcd `--verify`; for picorv32
  record explicitly that `--verify` did not run and why
  (decisions.md §1), plus which determinism evidence exists
  instead (gcd byte-compare test, serial/parallel identity
  tests, the v0.12.9 `OURS-DETERMINISTIC` record).

## 2. Check-leg record (per design)

`check_drt_ours.sh` prints `DRC-SUMMARY …` and writes
`runs/drt-ours/runtime.json`:

```
{"antenna": <s>, "magic_ours": <s>, "magic_placed": <s>,
 "magic_broken": <s>, "assembly": <s>}
```

From the regenerated `<d>.drt.ours.reference.json`:

- `input_def_sha_prefix` / `input_def_size_bytes` — must equal
  the emit's DEF sha256_16 / size (golden scores the measured
  file, not a re-emit).
- `ours_router.grus_eda_version` — expect `0.18.20` (the
  `Cargo.toml` workspace version the script stamps).
- `openroad.antenna_violations` / `antenna_pin_violations` /
  `len(antenna_per_net)` — OpenROAD `check_antennas` on our DEF.
- `magic.count_flat` / `count_total` / `bbox_total`,
  `magic.lef_expressible` nonzero `ours` rows (the surface the
  acceptance calls "Magic `lef_expressible` surface delta" —
  report old→new per rule id), `magic.magic_only` rows,
  `magic.unclassified_fired`.
- `sanity_control.new_rules_vs_clean` /
  `violated_rules_in_checked_deck` — the mutation arm must
  stay live.
- `delta.vs_delegated` / `delta.vs_baseline` —
  `total_wirelength_um`, `via_count_total`,
  `antenna_violations`, `antenna_pin_violations`,
  `signal_nets_routed` (already computed by step E).
- `ours_router` census fields (`routed`, `unrouted_count`,
  `unrouted_kinds`, `unrouted_blockers`, `unguided`,
  `notch_fills`, residual vectors) — old→new comparison.

## 3. `grus-eda drc` ours runs (the §20 surface)

Command per steps.md WP4. From each `grus_drc.<d>.log` /
`.json`:

- stdout `antenna <design>: N net violations, M pin violations`
  — **our** `drc::antenna` counts on our DEF.
- JSON `antenna.violating_nets` / `violating_pins` (must agree
  with stdout) and the `antenna: unavailable` /
  `antenna_error` refusal case.
- `rules[]` summary if needed for the lef_expressible
  cross-check (our checker vs Magic's — a secondary surface;
  report only if it diverges interestingly, the Magic numbers
  from §2 are authoritative for the acceptance).
- Runtime of the drc leg (wall time; the JSON's
  `runtime_ms.antenna` is the in-process figure).

### Per-net join vs `antenna_per_net`

For each design, join our `antenna.nets[]` against the same
DEF's `openroad.antenna_per_net[]` in the regenerated
`<d>.drt.ours.reference.json`:

- Key: net name. OpenROAD prints Tcl-escaped names (`a\[0\]`) —
  unescape `\[`/`\]` before joining (same as
  `picorv32_per_net_matches_reference`).
- Value triple per net: sorted pin labels, sorted violated
  layer names. Our side: `pins[].pin` labels (strip the
  ` (…)` suffix the report appends — the test does
  `pin.label.split(" (").next()`), violated layers = layers
  where `par|car|psr|csr.violated`. OpenROAD side:
  `pins[]` + `violated_layers[]` verbatim.
- Report: exact join / count of matched nets / divergent net
  names with the differing triple. "Where comparable" — if a
  structural difference (e.g. OpenROAD lists non-violating
  gate_info pins our report omits) makes the pin sets
  incomparable, join on (net, violated_layers) and name the
  comparability limit explicitly rather than forcing it.
- Reference point: the same join is exact (19/19 + per-net)
  for `picorv32.routed.def` vs `picorv32.drc.reference.json` —
  cite that as the method's proven case.

## 4. gcd DEF diff methodology (only if bytes differ)

Inputs: `runs/drt-ours/gcd.drt.ours.prev.def` (WP0 snapshot)
vs new `gcd.drt.ours.routed.def`.

1. `cmp -l | head` for the first differing byte; `diff` hunk
   count for scale.
2. Per-net attribution — parse both DEFs' `NETS` sections
   (the `check_drt_ours.sh` step-D grammar or
   `tests/designs/recount_unrouted.py` conventions): for each
   net name compare the sorted set of (layer, point-pair)
   segments + via tokens. Output: nets whose geometry changed,
   nets added/removed, count of unchanged nets.
3. Map moved nets to candidate causes: `git log --oneline
   02d6ce4..HEAD -- crates/grus-eda-core/src/drt
   crates/grus-eda/src/main.rs` — the post-golden-emit
   commits. Census/perf/s4-gated/preset-opt-in changes are
   expected-inert on the default posture; any commit that can
   move default emit bytes must be named. If the diff
   correlates with nothing nameable → stop condition
   (overview.md).
4. Record in results.md: DEF sha before/after, moved-net
   count + names (or count if large), attributed change,
   and the new `guided=` census deltas.

For picorv32 there is no committed DEF to diff (gitignored);
the comparison is old-JSON census/antenna/Magic numbers →
new-JSON numbers, all from §2 fields.

## 5. Antenna comparison table (results.md)

Per design, one row set:

| checker | on DEF | net viol | pin viol | notes |
|---|---|---|---|---|
| OpenROAD `check_antennas` | ours routed (new) | `openroad.antenna_violations` | `…_pin_violations` | from §2 |
| OpenROAD `check_antennas` | delegated / baseline | `drt.reference.json` variants | same | committed, unchanged |
| ours `drc::antenna` | ours routed (new) | §3 stdout/JSON | same | the §20 surface |
| ours `drc::antenna` | `picorv32.routed.def` / `gcd.routed.def` | 19/19, 0/0 | — | existing test pins, unchanged |

Plus the `delta` block's `antenna_violations` /
`antenna_pin_violations` vs both variants (ours − reference),
and the per-net join outcome from §3. State plainly whether
ours is better/worse and by how much — the v0.16.2 picorv32
record was 115/184 vs delegated 14/16 (+269 total delta),
"surplus sits mostly on unrouted-net stub paint; named, not
fixed here" — the new numbers get the same honest treatment.

## 6. What is NOT measured here

- No re-run of `generate_drt_ref.sh` / `generate_drc_ref.sh` —
  the OpenROAD-side committed numbers are inputs, not
  regenerated.
- No `--verify` on picorv32 (decisions.md §1).
- No new Magic/OpenROAD container runs beyond
  `check_drt_ours.sh` itself.
- No antenna repair or router change — a correctness finding
  is recorded and named, never fixed in this ticket.
