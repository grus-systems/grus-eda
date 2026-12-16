# Docs & versioning design

## `docs/e3-sta.md`

Two touch points:

1. **Check-family note (~L284–291)**: the paragraph listing evaluated
   vs. unsupported check arcs currently names `min_pulse_width` as the
   evaluated family and lumps everything else into exclusions. Update
   it so `minimum_period` is named as a second evaluated family
   (`StaReport::min_period_checks`), keeping the exclusion list
   honest — `minimum_period` arcs that are non-self-related,
   non-scalar, or on non-sequential/non-latch carriers remain
   unsupported and counted.

2. **New compact paragraph** (same section, or immediately after):
   the measured semantics, stated as measurement not spec:

   - Only self-related `minimum_period` arcs on sequential/latch
     cells and pin-level `min_period` attributes participate.
   - A scalar `rise_constraint` on the winning arc beats the pin
     attribute regardless of magnitude (measured: arc 0.5 over attr
     0.7).
   - Duplicate conditional arcs group by exact `when` text — first
     arc per group, first arc of the last distinct group wins
     (`u_lt/GATE_N` → 2.900). `when` is never Boolean-evaluated;
     unconditional duplicates are unmeasured mechanics.
   - No usable rise arc → pin attribute; fall-only arcs are inert.
   - An arc with both rise and fall scalar tables reports the rise
     table (rise-vs-`max(rise,fall)` is not distinguished).
   - `actual` = check pin's clock-domain period; uncertainty,
     propagated delay, slews, derates excluded; no clock-domain
     annotation → named skip, never first-clock fallback.
   - Rows are an independent family — never in `endpoints`, WNS/TNS,
     violation counts, or critical paths.
   - Exclusions: non-scalar constraint tables, generated clocks,
     multi-clock pins, non-sequential carriers — all counted loudly
     via `skipped.min_period_unsupported`, never evaluated.
   - Cite the fixture: `tests/designs/sta_edge/min_period/` +
     `docs/results/2026-12.md` entry.

Keep it to ~one paragraph plus the note edit — this doc records
measured semantics, not a tutorial.

## `docs/architecture.md`

Keep struct documentation in step (AGENTS §7.8):

- `TimingType`: add `MinimumPeriod` to the variant list/comment.
- `LibPin`: `min_period` field.
- `LibTimingArc`: `when` field.
- `StaReport`/report structs section: `min_period_checks` +
  `MinPeriodCheckReport` alongside `pulse_width_checks`.

## `docs/results/2026-12.md`

New dated entry (`### 2026-12-XX — sta-min-period-checks: ...`)
following shard conventions:

- **What ran**: exact commands —
  `cargo test --workspace --profile verify`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  targeted `cargo test -p grus-eda-core --profile verify
  sta::analysis::tests::min_period` etc.
- **Fixture comparison**: 16 runs (4 variants × 4 SDCs) vs
  `min_period.reference.json`; 12 violating runs full-row-set match,
  4 `ideal` runs worst-row match; tolerance ≤ 1e-6 ns (state the
  value used); row counts (golden: 30 `rows` + 16 `worst_row`).
- **Runtime**: wall time of the new integration tests (they spawn
  `patch_min_period.py` 4× and run 16 STAs on a 5-cell design —
  expect low seconds; measure, don't guess).
- **Mutation checks**: which rules were broken to prove red
  (per steps.md §6).
- **Not run**: gf180mcuD recheck (separate ticket), OpenSTA rerun
  (golden is committed), non-sky130 PDKs, multi-corner sweep on the
  min-period fixture.
- **Version**: `v0.18.21`.

## `docs/results.md` index — deliberately NOT edited

Precedent (`sta-min-period-reference` entry): the monthly shard is
the record; the index's "Latest dated entries" list is updated only
when a human/release flow chooses. Spec Files list does not include
it. Note the omission in the results entry if desired.

## `docs/status.md`, `README.md` — deliberately NOT edited

Spec: "Do not update README/status support claims beyond the narrow
E3 semantic note." `minimum_period` is a new evaluated family but
the status tables track stage-level design coverage, not Liberty
check-type coverage — no row changes.

## Version bump

`Cargo.toml` `[workspace.package] version`: `0.18.20` → `0.18.21`
(patch — new evaluated check family is a backward-compatible
feature; 0.x convention per AGENTS §5). `cargo check` updates
`Cargo.lock`. Same commit as the code.

## Files

- `docs/e3-sta.md`
- `docs/architecture.md`
- `docs/results/2026-12.md`
- `Cargo.toml`, `Cargo.lock`
