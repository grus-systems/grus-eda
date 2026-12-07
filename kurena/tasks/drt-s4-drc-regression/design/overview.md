# drt-s4-drc-regression — overview

Phase-A attribution ticket: explain **why** the opt-in
s4+displacer posture (`--res-hist-step 4 --ripup-mode displacer`,
shipped literally as `--preset quality`, v0.18.14) regresses
DRC/antenna on aes (and conditionally jpeg), then — only if a
mechanism is named — land one bounded Phase-B fix. Measurement-
only landing is an acceptable outcome (named residual).

Eval baseline being explained (`drt-s4-posture-eval`,
2026-12-06, `docs/results.md` ~18735+):

| design | unrouted nets d→s4 | DRC findings d→s4 | antenna d→s4 | route_ms d→s4 |
|---|---|---|---|---|
| aes | 3,122 → 2,028 | 3 → 9 | 205/214 → 235/266 | 246,208 → 1,789,413 (7.27×) |
| jpeg (capped@2) | 12,647 → 4,411 | 29 → 39 | 377/550 → 417/618 | 2,198,462 → 13,663,058 (6.2×) |

Postures (labels per `drt-s4-posture-eval/design/overview.md`):
`default` = bare `grus-eda drt` (steered default,
`ripup=both-parties`); `s4` = `--res-hist-step 4
--ripup-mode displacer`. `RipupMode::Displacer` is the only
consumer of the extension-window gate — under `both-parties`
`RouteDb.blocker_ext` is `None` by construction.

## What exists (verified this session)

All route+DRC raw artifacts live in the **main checkout**
`tests/designs/<d>/runs/drt-s4-posture-eval/` (gitignored,
survives worktree deletion — kurena#39):

- aes: `aes.{default,s4}.{def,log,drc.json,drc.log}` — complete pair.
- jpeg: `jpeg.{default-i2,s4-i2}.{def,log,drc.json,drc.log}` +
  `jpeg.s4-i2.attempt1.log`.
- gcd/picorv32/ibex pairs likewise (picorv32/gcd usable as
  free corroboration — see analysis.md §corroboration).
- Committed extracts `tests/designs/<d>/<d>.{drt,drc}.
  s4-posture-eval.<leg>.log` strip per-finding bbox lines —
  the `runs/` JSONs are the source of truth for diffing.
- `tests/designs/aes/` inputs for a test leg verified present:
  `aes.placed.def`, `aes.guide`, `aes.floorplan.def`.

## Phase plan

- **A0 freshness** — re-run `grus-eda drc --json` on the aes
  DEF pair with the current release binary into
  `runs/drt-s4-drc-regression/`; assert finding-set equality
  vs the eval JSONs (DRC code path unchanged since eval —
  `git log` shows only maze/probe/tests/main-preset changes;
  the re-run is the guard, ~1–2 min).
- **A1 diff** — committed script `tests/designs/
  drc_posture_diff.py` produces the per-rule/per-net/per-bbox
  finding diff + antenna diff + classification (analysis.md).
- **A2 window attribution** — one aes s4 probe-test leg in
  `crates/grus-eda-core/tests/drt.rs` (~30 min ×2 processes)
  that routes aes under the s4 posture in-process and prints
  the `RouteDb.blocker_ext` owner census — the only evidence
  source for "extension-window re-queued net" (legs.md).
- **A3 verdict** — join owner names into the finding
  classification; record mechanism-attributable vs diffuse in
  `docs/results.md` (decision.md).
- **B (conditional)** — one bounded fix + non-regression
  matrix, only if A3 names a mechanism (decision.md).

Phase-A leg budget ≈ 1–1.5 h serial (two ~30 min aes s4
processes + minutes of DRC/script work). No jpeg route legs
unless A3 motivates them — cost stated in legs.md §jpeg.

## Key decisions (and rejected alternatives)

1. **Diff the eval artifacts; do not re-route for Phase A.**
   Spec mandate. The eval DEFs/JSONs/logs are complete; the
   only missing evidence is `blocker_ext` owner *names*, which
   no CLI log prints — hence decision 2.
2. **Window-owner attribution via an in-test probe leg, not a
   CLI print.** `RouteDb.blocker_ext`
   (`maze.rs` ~1227-1332: `BlockerExtReport{windows,
   surviving_walls}`, `ExtWindowReport{fired_iter, soft_iters,
   owners}` of `ExtOwnerOutcome{net, attach_src, wave_src,
   pre_hash, commit_iter, outcome}`,
   `WallClass{ExtMoved/ExtRecommitted/ExtFailed/WindowNew/
   WindowRecommit/Standing}`) is populated on displacer
   postures and already consumed by tests (the `WE|`/`WX|`
   census lines, `tests/drt.rs` ~4440-4520). A
   `GRUS_DRT_TIMING`-gated owner-name print in `main.rs` would
   be a shipped-surface change for a one-off analysis and
   `main.rs` is spec-gated to Phase B — rejected. The probe
   leg mirrors `test_unrouted_probe_{gcd,picorv32}_s4` /
   `drt-neg-attach-residual` precedent.
3. **Post-B1 caveat handled by a sha256 gate, not a re-route
   of the eval.** `drt-neg-attach-residual` (v0.18.16,
   `extend_clean_miss`, displacer-only) landed after the eval
   DEFs were routed — HEAD s4 routes differ (gcd s4 12→10,
   picorv32 s4 literals re-pinned). BothParties/default routes
   are byte-stable by construction, so eval `default` DEFs
   remain valid. The probe leg prints its emitted DEF's
   sha256/xxh3: **match** eval `aes.s4.def` ⇒ window owners are
   exact for the regression route; **mismatch** ⇒ owners join
   eval findings *by net name* (names are design-stable) as a
   strong proxy, and the HEAD-route finding diff is reported
   as a secondary exact sample. Either way the deliverable
   stands; the residual is named honestly.
4. **Classification is a tag multiset, not a single label.**
   A finding can be `same_net` AND `eo_member=ext_window` AND
   in a region cluster; the spec's four classes are reported as
   tag counts plus a precedence-assigned primary class
   (analysis.md §Per-finding tags). This satisfies "with counts"
   without hiding multi-cause findings.
5. **jpeg is gated twice.** Spec: "only touches jpeg if aes
   yields a mechanism that clearly transfers." The jpeg
   *artifact* diff costs ~0 (existing JSONs/DEFs/logs) but
   still runs only under that gate; a jpeg *route* leg
   (needed only for window-owner names) costs a new leg cell
   + ~3.8 h+ wall — stated explicitly either way (legs.md).
6. **picorv32/gcd artifact diffs are free corroboration.**
   Their eval pairs exist; diffing them tests whether the
   mechanism signature also explains picorv32's DRC *gain*
   (resolved findings on the same tags). Zero legs.

## Risks / honest-runtime notes

- **aes s4 leg wall ≈ 30 min ×2** (eval route_ms
  1,789,413 ms; post-B1 unknown, likely less). Serial, in the
  worktree (only place the new test code exists); DEF+log
  copied to main-checkout `runs/` afterward (kurena#39).
- **Leg-cell plumbing risk**: `s4_leg_for` (`tests/drt.rs`)
  supports only `gcd`/`picorv32` and panics otherwise; aes
  needs the same input set (`aes.placed.def`+`aes.guide`+
  TLEF/LEF — verified present). If the leg builder hits a
  missing piece, the fallback is NOT a src change — it is
  recording the window-attribution gap as a named residual
  and classifying by the three artifact-only tags. Flagged in
  legs.md §fallback.
- **DEF parse approximation**: the Python DEF parser computes
  per-net wirelength/vias approximately; it self-checks
  against the route log's `via.* ours=`/`wirelength_um ours=`
  totals (analysis.md §defparse). Deltas, not absolutes, are
  the evidence.
- **Main-checkout binary freshness**: DRC re-runs use
  `cargo build --release -p grus-eda` in the main checkout;
  no routing code changes are expected in Phase A, so the
  eval DEFs stay the measurement target.

## Files

- `kurena/tasks/drt-s4-drc-regression/design/` — this design set
- `tests/designs/drc_posture_diff.py` — new committed analysis script
- `tests/designs/aes/aes.drc.s4-drc-regression.*.log`,
  `tests/designs/aes/aes.drt.s4-drc-regression.*.log` —
  committed extracts (diff report, leg census)
- `tests/designs/jpeg/…`, `tests/designs/picorv32/…` —
  conditional extracts only if those diffs run
- `crates/grus-eda-core/tests/drt.rs` — aes s4 probe leg +
  post-measurement pins (Phase A); fix-regression legs (Phase B)
- `crates/grus-eda-core/src/drt/*`, `crates/grus-eda/src/*` —
  **Phase B only**
- `docs/results.md` — attribution entries (the deliverable)
- `docs/e6-drc.md`, `docs/e6-negotiation.md`, `docs/status.md` —
  residual/mechanism recording
- `Cargo.toml` — version bump only if Phase B ships a functional
  change (patch, same commit)
- `tests/designs/*/runs/drt-s4-drc-regression/` — gitignored
  scratch (main checkout + worktree copies)
