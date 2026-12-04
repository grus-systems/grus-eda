# docs — results.md entry + e6-drt.md amendment

## 1. `docs/results.md` — new dated entry at the end

Append `### 2026-12-XX — drt-unrouted-analysis-s4: root-cause
decomposition of the s4+displacer residual` after the last entry
(currently `perf-drt-closure-pairs`, 2026-12-04). House format:
prose lead naming what was measured and how, tables, named
deltas, prioritized/next-mechanism lists, prove-it-red note,
output-invariant record, "What was run". Version stays
unbumped — test+docs only, no `Cargo.toml` change (spec `##
Files` omits it).

### Required content (acceptance mapping)

**a) s4 decomposition tables** — one per design, both with
`class | pins | nets` columns exactly like the
`drt-unrouted-analysis` entry (~11330): all 13 `RootCause`
classes literal, `**total**` row, and the standing note that the
`nets` column is distinct nets carrying ≥1 pin of the class and
does not sum to the total. Values come from the green measure
runs' `class_counts()`/`net_counts()` output (printed by
`probe_report_lines` as `{name}: {class}={pins} nets={nets}`).

**b) Steered-default comparison** — a second small table or a
paired column layout putting s4 next to the recorded
steered-default pins so shrink/persist/grow is explicit:

- picorv32 steered-default (v0.16.1-era re-pin, still current —
  the default route has not moved since): `neg_attach_stub`
  1,077 / `neg_wave` 1,477 / `geom_met3_bridge` 466 /
  `geom_pocket` 73 / `neg_wave_obs_frontier` 51 /
  `neg_wave_unattributed` 44 pins on 1,814 nets / 3,188 pins.
- gcd steered-default: `neg_attach_stub` 40 / `neg_wave` 40 /
  `geom_pocket` 4 on 70 nets / 84 pins.
- s4 totals: picorv32 1,452 nets (pin total measured), gcd 53
  nets (pin total measured).

For every class state **shrank / persisted / grew** vs the
steered default — growth is called out loudly, not smoothed
(a class that grows under s4 is a negotiation-order side effect
of res-hist/displacer, not a floor). Classes at 0 on both
postures stay listed at 0.

**c) True-floor candidates** — name explicitly which classes
survived s4 essentially intact (the residual the posture cannot
reach: expected candidates are the geometric classes
`geom_met3_bridge`/`geom_pocket` — foreign marks were never
their blocker — plus any negotiation class whose pins stayed
because the marks that killed them are load-bearing under every
posture). "Floor" is a claim about this posture pair, stated as
such.

**d) Next-mechanism recommendation per dominant class** — named
residuals, not implementation, using the goal's mapping:

- `neg_attach_stub` → ordering/rip-up work (`try_pin_paint`
  re-entry with foreign marks priced; the displacer already
  prices rip-up — residual argues for attach-stage negotiation,
  e.g. the attach-census skip evidence joined per class).
- `neg_wave*` → wave/path-cost or reach work (ordering, history
  pricing beyond step-4, or attach-offer reach — the crosstab's
  `not_attempted_pre_attach` vs `empty`/`reject_exhausted`
  split says whether extraction was even reached).
- `geom_*` → access/attach geometry (met2–met3 transition domain
  for `geom_met3_bridge`; pocket walls for `geom_pocket`;
  guide-coverage for `geom_no_in_region`/`geom_disjoint`).

Rank by s4 pin counts; where a class shrank to ~0 under s4, say
the mechanism already paid for it (res-hist/displacer evidence)
rather than recommending a new mechanism.

**e) Output-invariant record** — state plainly:

- picorv32 s4: `unrouted=1452`, DEF sha256
  `3804c7bf94a113a3a58192cd96a91ad7d3f1b653ccdfc2cde9594bf5ce46cb6c`
  (re-verified by `shasum -a 256` on the DEF emitted by the
  test leg; in-test xxh3 pin `PICORV32_S4_DEF_XXH3` guards
  byte-identity going forward), `guided=6744`,
  `iterations=8`, `route_ms≈993,871` (cite the
  `perf-drt-closure-pairs` entry, not a re-measurement).
- gcd s4: `unrouted=53`, DEF sha256 `facb82e3…`, `guided=269`.
- Probe is post-pass only — `route_nets` never calls it; the
  s4 route is produced by `MazeConfig` alone, so "unchanged"
  means unchanged vs the recorded CLI legs, proven by the
  digest/xxh3 pins.
- `probe_ms` for both legs (printed by `probe_report_lines`).

**f) What was run** — exact commands: the two `cargo test
--release -p grus-eda-core --test drt test_unrouted_probe_*_s4
-- --ignored --nocapture` invocations (measure + green-proof),
the `shasum -a 256` checks, `cargo test --workspace --profile
verify`, `cargo clippy --workspace --all-targets -- -D warnings`.
Name what was NOT run (e.g., no re-run of the CLI s4 legs — the
in-process route is the same config; no jpeg/other designs).

## 2. `docs/e6-drt.md` — probe paragraph amendment

Extend the "Root-cause probe" paragraph (~line 991) with 2-3
sentences, no restructuring:

- The probe legs now cover two postures: the shipped
  steered-default and the opt-in s4+displacer config
  (`test_unrouted_probe_{gcd,picorv32}_s4`, ignored measurement
  legs; decompositions in `docs/results.md`
  `drt-unrouted-analysis-s4`).
- Posture-agnosticism, one line of mechanism: the probe's
  `route_one_net` re-attempt carries `hist = 0` +
  `ResHist::default()` and no rip-up context; with no `Net`/`Pin`
  marks in the probe occupancy, res-hist demand cannot
  accumulate and the `ripup` bad-set rule never applies — so
  the same probe serves any `MazeConfig`, and class movement
  between postures reflects only the changed `u.failed` input
  set.

Do not duplicate the results tables into e6-drt.md — it already
defers measured decompositions to `docs/results.md`.

## 3. Commit plan

- Commit 1 (after gcd measure + picorv32 measure launch): leg
  infra + both tests with known asserts + measured literals +
  `.log` extracts if ready — or split wip/ final per whatever
  lands first; each logical unit commits immediately (AGENTS §5).
- Commit 2: `docs/results.md` entry + `e6-drt.md` amendment.
- No version bump, no `Cargo.toml`.
