# legs — aes s4 probe leg, determinism, jpeg gating, Phase-B matrix

Phase A needs exactly one new routing leg: an **in-process**
aes route under the s4 posture that exposes
`RouteDb.blocker_ext` (extension-window owner names/outcomes)
— data no CLI log prints (overview §decision 2). Everything
else reuses eval artifacts.

## aes s4 probe leg (`crates/grus-eda-core/tests/drt.rs`)

Mirror the `test_unrouted_probe_{gcd,picorv32}_s4` /
`drt-neg-attach-residual` leg pattern:

- Leg cell: `AES_S4_LEG: OnceLock<RoutedLeg>` beside
  `GCD_S4_LEG`/`PICORV32_S4_LEG` (~`tests/drt.rs` 1469-1473)
  with an `aes_s4_leg()` accessor; route through
  `shared_leg_cfg`/`s4_leg_for`-equivalent plumbing
  (`route_nests_with_progress`, `emit_leg`,
  `write_routed_def` — locate by name; `s4_leg_for` currently
  panics on `"aes"`, so either add the match arm or a
  dedicated builder — implementer's choice, record it).
- Config: the s4 posture exactly as the eval CLI leg —
  `res_hist_step=4`, `ripup_mode=Displacer`, all other
  `MazeConfig` fields default (occ=enabled, `MAX_ITERS=8`,
  wave_steer on, `steer_surcharge=relative-min`). aes has no
  `--max-iters` cap (that was jpeg-only).
- Inputs: `aes.placed.def` + `aes.guide` + shared TLEF/LEF —
  all verified present; `design_dir("aes")` resolves them.

Test body (`#[test] #[ignore]`, name e.g.
`test_drc_regression_probe_aes_s4`):

1. Route via the leg; print `route_ms`, iteration count
   (`iter_stats`/whatever census field the sibling legs
   print), `route_digest(&leg.route)` (the pinned-digest
   function used at ~5474/5492).
2. Print unrouted census in the **CLI-identical format** —
   `  unrouted <name>` per net plus the `unrouted=`/`routed=`
   totals and `unrouted_kinds`/`unrouted_blockers` lines — so
   `drc_posture_diff.py`'s census parser works unchanged on
   this log (analysis.md §Per-finding tags). Source: the same
   `RouteDb` fields the CLI census reads.
3. Print the `EO|` ext-owner census (format below), then a
   `EO| summary` line: windows fired, owners total,
   per-`ExtOutcome` counts, `surviving_walls` per
   `WallClass`.
4. Emit DEF via `emit_leg`+`write_routed_def` to
   `design_dir("aes").join("runs/drt-s4-drc-regression/
   aes.s4.def")` (`create_dir_all` first; `runs/` is
   gitignored); honor a `GRUS_DRT_REGRESSION_OUT` env-var
   override for the output dir so the DEF can land directly
   in the main checkout `runs/` (acceptance: long-leg
   artifacts in main-checkout `runs/` only); print
   `sha256`, `xxh3`, byte size — the sha256 gate vs eval
   `aes.s4.def` (analysis.md §eo_member; record
   the eval sha256 actual in the entry — it is in the eval's
   results.md/log, not assumed).
5. Assertions: structural only pre-measurement (leg builds,
   route completes, `blocker_ext` shape sane). **No numeric
   literals** — pin-after-measure per house convention; any
   pins added later must cite this run's extract.

`EO|` line format (one per owner; deterministic order —
`owners` is already join-ordered, print in stored order):

```
EO| window=<w> fired_iter=<i> net=<name> attach_src=<0|1> wave_src=<0|1> outcome=<Moved|Recommitted|FailedReroute> commit_iter=<n>
EO| wall class=<ExtMoved|ExtRecommitted|ExtFailed|WindowNew|WindowRecommit|Standing> net=<name>
EO| summary windows=<n> owners=<n> moved=<n> recommitted=<n> failed=<n> walls=<n>
```

Field names map to `ExtWindowReport{fired_iter, soft_iters,
owners}` / `ExtOwnerOutcome{net, attach_src, wave_src,
pre_hash, commit_iter, outcome}` / `WallClass` — read the
actual struct fields at `maze.rs` ~1227-1332 and adapt; the
format contract is what the script consumes, field order is
not sacred.

### Determinism (acceptance: 2 processes per changed posture)

Phase A changes no posture, but the leg is the only new
routing we do — run it **twice as separate processes**:

```sh
cargo test --release -p grus-eda-core --test drt \
  test_drc_regression_probe_aes_s4 -- --ignored --nocapture \
  2>&1 | tee <run1 log>
# …and again for run2
```

(`--release` matches sibling-leg practice for multi-minute
routes; verify against how `drt-neg-attach-residual` invoked
its legs — measurement.md there.) The two extracts must show
identical `route_digest` and DEF `sha256`; any difference is
a determinism finding — stop, root-cause (AGENTS §2).

Wall estimate: eval route_ms 1,789,413 ms ≈ 30 min; post-B1
s4 routes are faster on the small designs — expect ≤ ~30 min
per process, ~1 h total serial. Budget honestly; it is the
long pole of Phase A.

### Artifact handling (kurena#39)

The test runs in the **worktree** (only place the code
exists). After each run: copy the emitted DEF + full log to
the main checkout
`tests/designs/aes/runs/drt-s4-drc-regression/` so they
survive worktree deletion; the committed extract is the
filtered `.log` (same grep discipline as
`drt-s4-posture-eval/design/measurement.md` §extract — keep
`EO|`, `unrouted`, census, digest, sha lines verbatim).

### sha256 gate outcome

- DEF sha256 == eval `aes.s4.def` ⇒ `EO|` owners are **exact**
  for the regression route — strongest attribution.
- Mismatch ⇒ owners join eval findings **by net name** as
  `ext_window_proxy` (analysis.md); additionally run
  `grus-eda drc --json` on the HEAD DEF (DRC leg template,
  ~1 min) and diff HEAD-s4 vs eval-default as a secondary
  exact sample. Record which world the verdict rests on.

### Fallback (only if leg plumbing fails disproportionately)

If the aes leg cannot be built in reasonable effort (missing
input plumbing, not a code bug): proceed with the three
artifact-only tags (`same_net`, `s4_only_routed`,
`changed/identical/partial`), mark `ext_window` as
**unattributed — named residual**, and say so in the
verdict. Do NOT patch `main.rs`/src to print owners — that is
spec-gated to Phase B.

## jpeg — gated, cost stated

Spec: jpeg legs run only if Phase A motivates them.

- **Artifact diff** (`jpeg.{default-i2,s4-i2}` pair — DEFs,
  logs, JSONs all exist): ~minutes, zero routing. Runs ONLY
  if the aes verdict is mechanism-attributable with a
  signature expected to transfer (e.g. ext-window or
  s4-only-routed concentration); a diffuse aes verdict
  touches nothing jpeg.
- **Route leg** (needed solely for `EO|` owner names on
  jpeg): requires a new `jpeg.s4-i2` leg cell
  (`--max-iters 2` + posture → `MazeConfig` arm) and costs
  the recorded eval wall — `jpeg.s4-i2` route_ms =
  13,663,058 ms ≈ **3.8 h** (capped@2 base + all 3
  extension windows fired → `iterations=14`), plus DRC
  ~min. State this cost in
  the verdict entry either way; run it only if the jpeg
  artifact diff shows the mechanism signature AND owner-level
  attribution is decision-relevant. Default: not run.

## picorv32 / gcd — non-regression scope

- **Phase A**: artifact diffs only (free corroboration,
  analysis.md §corroboration). No legs.
- **Phase B** (if a fix ships): the non-regression matrix
  (decision.md) requires fresh legs on the postures the fix
  can touch. If the fix is displacer-gated, BothParties is
  byte-identical by construction — proven by the existing
  pinned `route_digest`/DEF-sha tests staying green, no new
  default legs. Displacer-side: `gcd.s4` (~10 s) and
  `picorv32.s4` (~35–55 min in-test; eval route_ms
  2.0–3.1 M ms) probe legs re-run ×2
  processes each for the determinism acceptance, plus DRC on
  their emitted DEFs vs the eval pair to prove the DRC gain
  survives. aes.s4 leg re-runs as the fix's target measure.
- jpeg is NOT re-routed for Phase B unless Phase A showed a
  jpeg-specific mechanism — named residual otherwise.

## Files

- `crates/grus-eda-core/tests/drt.rs` — `AES_S4_LEG` +
  ignored probe test + `EO|` printer + post-measurement pins
- `tests/designs/aes/aes.drt.s4-drc-regression.*.log` —
  committed leg extracts (run1/run2)
- `tests/designs/aes/runs/drt-s4-drc-regression/` (main
  checkout) — DEFs, full logs, EO file (gitignored)
- `crates/grus-eda-core/src/drt/*`, `crates/grus-eda/src/*` —
  untouched in Phase A
