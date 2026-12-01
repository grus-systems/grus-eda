# e7-antenna — Docs

What gets written where, and the honesty requirements from
AGENTS §2 / the spec.

## `docs/e7-drc.md`

Extend the E7 DRC doc (the subset checker's home) with an antenna
section:

- **Semantics source**: pinned OpenROAD `check_antennas`
  (`openroad-2026-02-17`, commit `3193955f`), BSD-3 studied-not-
  copied; note the master/pinned divergence (`avoidPinIntersection`
  subtracts pin shapes; per-node→per-iterm `gate_info`; two-chain
  CAR) so future readers don't re-derive from master.
- **Algorithm summary** — pointer to the design doc's
  `algorithm.md` plus a compact pipeline description.
- **LEF coverage** — the parsed keyword set and the unmodeled
  counter policy (`lef.md` summary).
- **Residuals** — the named approximations, each with its census
  number from `tests.md` §census: rect-union vs gtl polygon
  point-touch/hole behavior, first-node ordering, DEF-vs-OpenDB
  wire-rect equality (already established for the 50-rule subset —
  cite it).
- **Failure posture** — `antenna::check` refusals (unmodeled LEF
  `ANTENNA*` data, invalid derived stack) are `Err` at the API but
  non-fatal in `grus-eda drc`: the section reports `unavailable` /
  `"antenna": null` + `"antenna_error"`, a stderr `warning:` names
  the refusal, and the 50-rule report/exit code are unaffected.
- **Gate posture** — the decision recorded after the reference-join
  runs: correctness-gate only if picorv32 joins exactly; otherwise
  report-only with the measured delta and root cause.

## `docs/results.md`

Append comparison rows (date, design, reference value, ours,
difference, our runtime) for every run actually executed:

- `gcd.routed.def`: reference 0/0 vs ours.
- `picorv32.routed.def`: reference 19 net / 19 pin + per-net layer
  sets vs ours — including **failed/divergent runs with root
  cause**, per AGENTS §2. The violated-layer histogram verified
  against `antenna_per_net` in the committed golden: **met1 ×11,
  met2 ×4, met3 ×4** — 19 layer entries over 19 nets, exactly one
  violated layer per net. (An earlier entry recorded
  met1×10/met2×5 — a transcription error; the committed JSON is
  authoritative. Correct it in place.)
- `gcd.drt.ours.routed.def`: 0/0.
- `picorv32.drt.ours.routed.def` (if regenerated): 115/184 +
  per-net — or the explicit record that the DEF was absent and the
  surface untested.
- Runtime of `antenna::check` per design (cold, cache removed per
  lesson 10 if a cache is involved — antenna has none, but say so).
- Mutation-check outcomes (which breaks moved which counts).
- The non-fatal verification run actually executed (tests.md §24):
  `grus-eda drc` on LEF inputs carrying an injected unmodeled
  `ANTENNA*` keyword — record the command, the stderr `warning:`,
  and that the 50-rule report plus `"antenna": null` /
  `"antenna_error"` JSON were still produced.

If counts diverge: name the root cause before loosening anything;
integer counts get no tolerance (lesson 5).

## `docs/status.md` / `docs/roadmap.md`

- `status.md`: antenna row under the DRC/E7 section — implemented
  families unchanged at 50; antenna reported as an additive
  sibling check with its gate posture and residual list.
- `roadmap.md`: mark the antenna item per its actual outcome
  (done / report-only / deferred with reason).

## Spec discrepancy to record

`kurena/tasks/e7-antenna/spec/` quotes picorv32 ours-surface counts
as 106/152; the committed
`tests/designs/picorv32/picorv32.drt.ours.reference.json` says
**115 net / 184 pin**. The committed file is authoritative — the
design targets 115/184 and `docs/e7-drc.md` notes the spec text is
stale (do not silently "fix" the spec; flag it in the docs and in
the final report to the user).

## CLI/report surface (code-adjacent doc notes)

- `grus-eda drc` prints an `antenna:` section after the rule table:
  `antenna <design>: N net violations, M pin violations` plus the
  per-net/per-pin/per-layer detail at the same verbosity the
  reference `-verbose` gives (the reference prints every analyzed
  net's block only for violators; mirror that) — **or**, when
  `antenna::check` refuses, `antenna <design>: unavailable —
  <reason>` plus a stderr `warning:` naming the refusal. A refusal
  never aborts the command: the 50-rule report, `--reference`
  deltas, `--json`, and exit code are produced exactly as without
  the antenna check.
- `--json` output gains additive top-level `"antenna"` (the report
  object on success, `null` on refusal) and `"antenna_error"` (the
  refusal reason, absent on success). No existing key changes.
- No `Family`/`Measured`/`IMPLEMENTED_RULES`/`magic_per_rule`
  changes — state this explicitly in `docs/e7-drc.md` so the
  claim boundary stays honest.
