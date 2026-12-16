# run-record — e7-antenna-refresh (implement stage, 2026-12-09)

Worktree: `/Users/q0tzly/dev/github.com/grus-systems/grus-eda/.kurena/wt/e7-antenna-refresh`
(branch `kurena/e7-antenna-refresh`, base `9926096`).
All commands run from the worktree root unless noted. Host:
macOS arm64; docker via Colima already running; image
`ghcr.io/librelane/librelane:3.0.16` cached
(`sha256:02d50f25…`). PDK at `~/.ciel/sky130A`.

## WP0 — pre-flight

- `git status` clean except `kurena/tasks/e7-antenna-refresh/`
  and `tests/designs/picorv32/__pycache__/` (untracked, ignored).
- Inputs verified present: both `<d>.placed.def`, `<d>.guide`,
  `<d>.drt.reference.json`, `<d>.drc.reference.json`,
  `<d>.drt.ours.reference.json`; TLEF/LEF/magicrc under
  `~/.ciel/sky130A`.
- `picorv32.placed.def` provenance (the seeded artifact the
  emit consumes): sha256
  `538df08e67d287c859e20887be17aa15a005051f2681e4b08b52c22d159da9a9`,
  1,738,906 B, mtime Nov 15 17:27:59 2026 — same size the
  e6-drt-e2e-picorv32 leg recorded; not regenerated.
- gcd DEF snapshot for the diff:
  `git show HEAD:tests/designs/gcd/gcd.drt.ours.routed.def >
  tests/designs/gcd/runs/drt-ours/gcd.drt.ours.prev.def`
  (sha256 `ec48baaf68881b1f…`, == working tree).
- Cheap oracle `cargo test -p grus-eda-core --test drt
  test_e2e_ours_def_deterministic_gcd` — **ok** (20.11 s,
  debug profile): predicted byte-identical emit; confirmed by
  WP2.

## WP1 — picorv32 emit (detached, no `--verify`)

```
nohup bash tests/designs/generate_drt_ours.sh picorv32 \
  > tests/designs/picorv32/runs/drt-ours/emit-driver.log 2>&1 &
# pid 77249 (wrapper); grus-eda drt pid 78524
```

- Launched ~02:21:52 JST; cargo release build 24.78 s (mostly
  cached); route started ~02:22:16; DEF written 02:34:11;
  script exited 02:34:29 — **wall ≈ 12.6 min**.
- `route_ms=713898` (~11.9 min) vs v0.16.2's 2,755,283 (~46 min).
- Census: `guided=6744 routed=4930 unrouted=1814 projected=135
  collisions=0 area_patches=13 area_residuals=1 iterations=8
  hull_masked=8912407 notch_fills=18005 notch_residuals=0
  hole_residuals=0`.
- `unrouted_kinds NoPath=2111 Unattachable=1077`;
  `unrouted_blockers l0Obs=8 l0ObsPin=30 l1Obs=420 l1ObsPin=2
  l1Net=929 l2Obs=2 l2Net=340 l3Pin=11`;
  `iter_progress=6744,6261×7`; `iter_prov=378248×7,0`.
- DEF: sha256 `cc96fe38a035446d542d8337a4f5f5306a65714f0a9a4b55e0c8a9c974f89dc8`,
  5,380,125 B (gitignored; `input_def_sha_prefix` in the JSON
  matches the first 16 hex).
- **`OURS-SHA` was never printed**: the emit exits nonzero —
  `self_drc_verdict VIOLATIONS findings=4 tolerance=3`
  (`self_drc findings_total=4 exceeds --self-drc-tolerance 3`).
  Findings: `met1.2`×3 — the same pinned sites `_04161_`,
  `_02942_`, `_03041_` — plus `met3.6`×1 `_02807_`
  area=190500 < bound=240000, which the emit census names
  verbatim as `area_residual _02807_ met3 area=190500
  bound=240000 region=RectDbu { xl: 234665, yl: 41655, xh:
  235250, yh: 41985 }` (the census's only `area_residuals=1`).
- Decision (deviation from steps.md WP1 exit-handling, recorded
  per overview.md): the leg **completed** — a complete DEF
  exists — so the "cannot complete → pending" fallback does not
  apply. The nonzero exit is a *finding about the DEF*
  (correctness finding: new `met3.6` min-area residual beyond
  the pinned tolerance), recorded not fixed; the DEF was
  measured by WP3/WP4 like any other emit. The sha256 above
  was computed directly since the script prints `OURS-SHA`
  only on success.
- `--verify` not run (decisions.md §1): spec releases it; a
  second ~12 min route was not spent. Determinism evidence:
  gcd `OURS-DETERMINISTIC` + `test_e2e_ours_def_deterministic_gcd`
  (both profiles), serial/parallel identity tests, v0.12.9
  record.
- Overlap note: the emit ran concurrently with the gcd legs
  and the verify-profile build/tests; `route_ms` is internal
  so correctness is unaffected (gcd's inflated 3171 vs 2237
  shows the contention).

## WP2 — gcd emit + verify

```
nohup bash tests/designs/generate_drt_ours.sh gcd --verify \
  > tests/designs/gcd/runs/drt-ours/emit-driver.log 2>&1 &
# pid 78469
```

- Blocked ~1 min on the cargo build lock held by WP1's build,
  then ~10 s of script time (02:22:12→02:22:22).
- First emit: `guided=269 routed=199 unrouted=70 projected=8
  collisions=0 area_patches=0 area_residuals=0 iterations=8
  route_ms=3171 hull_masked=227182 notch_fills=417
  notch_residuals=0 hole_residuals=0`; self_drc CLEAN
  findings=0.
- Verify rerun: same census, `route_ms=2237`;
  **`OURS-DETERMINISTIC
  ec48baaf68881b1fdcbdb601b5223b33209de9d2b66062c9d844a1b19b88714b`**
  — emit and rerun DEFs byte-equal AND equal to the committed
  `gcd.drt.ours.routed.def` (cmp vs WP0 snapshot: identical).
  No DEF diff to explain; every router change since `02d6ce4`
  is default-inert on gcd.
- Oracle test also passed post-hoc (see WP0 — it ran before
  WP2 finished; both agree).

## WP3 — check legs (container)

```
bash tests/designs/check_drt_ours.sh gcd       # ~02:23–02:24 JST
bash tests/designs/check_drt_ours.sh picorv32  # pid 91847, 02:41→02:43:31 JST
```

- gcd: `DRC-SUMMARY ours count_flat=0 count_total=305
  lef_expressible_nonzero=0 magic_only_rows=3 unclassified=0
  antenna=0 wirelength_um=4263.039 vias=1060`;
  runtime.json `{"antenna":1,"magic_ours":0,"magic_placed":1,
  "magic_broken":0,"assembly":0}`. JSON diff vs HEAD: only
  `grus_eda_version` 0.18.0→0.18.20 and the emit `route_ms`
  census line 2401→3171.
- picorv32: `DRC-SUMMARY ours count_flat=0 count_total=8124
  lef_expressible_nonzero=3 magic_only_rows=3 unclassified=0
  antenna=119 wirelength_um=159383.66 vias=29674`;
  runtime.json `{"antenna":2,"magic_ours":10,"magic_placed":2,
  "magic_broken":11,"assembly":1}` (~2.5 min wall).
  Step-E assertions all passed (JSON written, no `fail()`).
- `input_def_sha_prefix`/`size` verified == emit sha256_16/size
  for both (`ec48baaf68881b1f`/190843,
  `cc96fe38a035446d`/5380125); `ours_router.
  grus_eda_version` = 0.18.20 on both.

## WP4 — `grus-eda drc` on the ours DEFs (host release binary)

```
target/release/grus-eda drc --tlef $TLEF --lef $LEF \
  --def tests/designs/gcd/gcd.drt.ours.routed.def \
  --json tests/designs/gcd/runs/drt-ours/grus_drc.gcd.json
# antenna gcd: 0 net violations, 0 pin violations
# runtime_ms: load=10.40 assemble=0.96 check=28.12 antenna=2.02

target/release/grus-eda drc --tlef $TLEF --lef $LEF \
  --def tests/designs/picorv32/picorv32.drt.ours.routed.def \
  --json tests/designs/picorv32/runs/drt-ours/grus_drc.picorv32.json
# antenna picorv32: 119 net violations, 236 pin violations
# runtime_ms: load=30.69 assemble=7.83 check=14577.81 antenna=41.85
```

- Join script `/tmp/e7-antenna-join.py` (net → sorted pin
  labels + violated layers vs `openroad.antenna_per_net`,
  Tcl-escape unescaped) — validated first on the proven case:
  `grus_drc.picorv32.routed_ref.json` (drc on
  `picorv32.routed.def`, 19/19) vs `picorv32.drc.reference.json`
  → **exact 19/19**.
- picorv32.drt.ours join vs the regenerated
  `picorv32.drt.ours.reference.json` → **exact 119/119**
  (common=119, exact=119, only_ours=0, only_openroad=0).
- Antenna-net vs unrouted census: 0/119 overlap with the
  1814 unrouted nets, 0/67 unguided — all violations on
  routed nets; unrouted nets verified conns-only in the DEF
  (no ROUTED/NEW/COVERED/FIXED/SHAPE geometry).

## WP5 — dependent-golden repin

`lef_expressible` nonzero `ours` rows moved on picorv32 only:

| rule | old | new | disposition |
|---|---|---|---|
| li.3 | 19 | 19 | unchanged |
| met1.2 | 150 | 198 | same mechanism (same-net pin-access clusters; self_drc still sees exactly the 3 pinned component sites `_04161_`/`_02942_`/`_03041_`), count grew with routed 4607→4930 — re-pin |
| met3.6 | 0 | 5 | **new rule id** — mechanism named: the emit's own `area_residual _02807_` (one met3 component 190500 < 240000 DBU²); Magic tiles it into 5 bbox fragments (Magic units = DEF DBU/5 — fragment y-range 8331–8397 ×5 = 41655–41985 == DEF bbox y-range exactly). Not a silent re-pin: recorded as a correctness finding in results.md; our subset checker counts the same single component (self_drc met3.6 findings=1, identical bbox). |

- `PINNED_LEF_RESIDUALS` → (li.3,19)/(met1.2,198)/(met3.6,5);
  stale v0.12.9/`505baea2`/`unrouted=2016`/`met1.2`=146
  comments refreshed to the v0.18.20 emit
  (`crates/grus-eda-core/tests/drt.rs`).
- `cargo test -p grus-eda-core --test drt e2e_ours` —
  **3/3 ok** (`test_e2e_ours_reference_{gcd,picorv32}`,
  `test_e2e_ours_def_deterministic_gcd`).
- gcd needed no repin (all-zero surface, DEF byte-identical).
- `gcd_drt_ours_counts` (antenna.rs) unaffected — gcd DEF
  unchanged, still 0/0.

## WP6 — docs

- `docs/results.md` — new dated entry appended (emit legs,
  self-DRC finding, gcd no-diff, check legs, lef_expressible
  delta table, antenna table + join, determinism, version).
- `docs/e7-drc.md` §20 — "antenna surface untested" residual
  replaced with the measured 119/236 + exact-join record;
  stale 106/152 parenthetical dropped (the corrected numbers
  are stated instead).
- `docs/e6-drt.md` §9 — one-clause refresh appended to the
  picorv32 paragraph (v0.18.20 emit, census, pins, antenna,
  pointer to results.md).
- `docs/status.md` — Last-updated prepend; numbered item 4
  rewritten to the measured outcome; E7 row clause appended;
  E6 row's stale "106 net / 152 pin" antenna quote corrected
  to the measured 119/236 (living status doc, not a
  historical artifact).
- This run record.

## WP7 — gate

- `cargo test --workspace --profile verify` — **green**
  (all binaries ok; run while the picorv32 route was still
  in flight, re-run after the JSON/repin commits — see below).
- `cargo clippy --workspace --all-targets -- -D warnings` —
  clean (Finished dev profile, no warnings).
- Version: no bump — `Cargo.toml` untouched.

## Commits

- `86fd16c` test: Refresh gcd.drt.ours.reference.json at v0.18.20 (C1)
- `3c1c8a8` test: Refresh picorv32.drt.ours.reference.json at v0.18.20 (C2 — JSON + PINNED_LEF_RESIDUALS repin/comments)
- C3 docs+run-record — this change set.

## Deviations from steps.md

1. WP1 exit-handling: emit exited nonzero (self_drc
   VIOLATIONS findings=4) but produced a complete DEF —
   proceeded to WP3/WP4 measurement instead of the
   pending-note fallback; rationale recorded above and in
   results.md. The correctness finding (met3.6
   `area_residual _02807_`) is named, not fixed, per the
   spec's Phase-B-none clause.
2. WP4 join tooling: wrote `/tmp/e7-antenna-join.py` (not
   committed — one-off measurement; validated 19/19 exact on
   the proven `picorv32.routed.def` case first).
3. `docs/status.md` E6 row stale antenna quote (106/152)
   corrected in passing — living doc, same stale figure the
   spec flagged for §20.
4. picorv32 `--verify` not run (decisions.md §1, spec-
   sanctioned); gcd `--verify` ran and is byte-equal.
