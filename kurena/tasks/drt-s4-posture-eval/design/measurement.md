# measurement — leg commands, artifacts, extracts, anchors

All run artifacts land in the **main checkout**
(`/Users/q0tzly/dev/github.com/grus-systems/grus-eda`)
`tests/designs/<d>/runs/drt-s4-posture-eval/` (gitignored scratch
that survives worktree deletion — kurena#39). Committed `.log`
extracts are copied back into the worktree's `tests/designs/<d>/`
before each commit. Legs are **serial** — `route_ms` is
single-process wall time (see `drt-blocker-ext-w4/design/
measurement.md` preamble for the contention precedent).

## Step 0 — prep (main checkout)

```sh
cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda
git status --porcelain        # expect clean, on dev @ 5f572a0
cargo build --release -p grus-eda
PDK=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd
TLEF=$PDK/techlef/sky130_fd_sc_hd__nom.tlef
LEF=$PDK/lef/sky130_fd_sc_hd.lef
ls "$TLEF" "$LEF"             # both must exist
for d in gcd picorv32 aes ibex jpeg; do
  mkdir -p tests/designs/$d/runs/drt-s4-posture-eval
done
```

Inputs verified present in the main checkout (all committed or
generated-once): `<d>.placed.def`, `<d>.guide` for all five;
`<d>.drc.reference.json` for gcd and picorv32 only.

## Route-leg template

```sh
GRUS_DRT_TIMING=1 target/release/grus-eda drt \
  --tlef "$TLEF" --lef "$LEF" \
  --def   tests/designs/<d>/<d>.placed.def \
  --guide tests/designs/<d>/<d>.guide \
  --out-def tests/designs/<d>/runs/drt-s4-posture-eval/<d>.<leg>.def \
  --no-self-drc \
  [--max-iters 2] \
  [--res-hist-step 4 --ripup-mode displacer] \
  2>&1 | tee tests/designs/<d>/runs/drt-s4-posture-eval/<d>.<leg>.log
```

`GRUS_DRT_TIMING=1` is on for every leg: it gates the
`drt: blocker-ext window=N iter=I attach_blk=… wave_blk=…
failed=… soft_iters=3` fire lines (`maze.rs` ~9207-9215) and the
`drt: phases`/`drt: phase` cpu-sum census — the "iterations fired"
evidence for s4 legs. No `GRUS_DRT_MEM` (not a decision input).

Per-design argv:

| leg | extra argv | est. wall (prior measurements, this host class) |
|---|---|---|
| `gcd.default` | — | ~1–2 min total (route ~10–30 s + load/emit) |
| `gcd.s4` | `--res-hist-step 4 --ripup-mode displacer` | ~1–2 min (route_ms 7.6–9.1 K recorded) |
| `gcd.s4-det` | same as `gcd.s4`, second run | same — determinism pair |
| `picorv32.default` | — | ~45–65 min (route ~40 min + load/emit) |
| `picorv32.s4` | posture flags | ~40–60 min (route_ms 2.0–3.1 M ms recorded range) |
| `aes.default` | — | ~22 min route (2026-11-28: 1,294,823 ms, pre-steer code) |
| `aes.s4` | posture flags | unknown — expect ≥ default (ext windows likely) |
| `ibex.default` | — | ~64 min route (2026-11-28: 3,803,701 ms, pre-steer code) |
| `ibex.s4` | posture flags | unknown — expect ≥ default |
| `jpeg.default-i2` | `--max-iters 2` | ~1.7–1.9 h (perf-jpeg-2 R1: 6,098,111 ms route_ms) |
| `jpeg.s4-i2` | `--max-iters 2 --res-hist-step 4 --ripup-mode displacer` | ≥ default-i2; up to ~14 iterations if all 3 windows fire — many hours worst case |

`<leg>` naming: `default`, `s4` for gcd/picorv32/aes/ibex;
`default-i2`, `s4-i2` for jpeg — the `i2` suffix makes the
`--max-iters 2` cap explicit in the artifact name (the other
designs ride the `MAX_ITERS=8` CLI default, which needs no
suffix).

## DRC-leg template (after each design's two DEFs exist)

```sh
target/release/grus-eda drc \
  --tlef "$TLEF" --lef "$LEF" \
  --def tests/designs/<d>/runs/drt-s4-posture-eval/<d>.<leg>.def \
  --json tests/designs/<d>/runs/drt-s4-posture-eval/<d>.<leg>.drc.json \
  [--reference tests/designs/<d>/<d>.drc.reference.json] \
  2>&1 | tee tests/designs/<d>/runs/drt-s4-posture-eval/<d>.<leg>.drc.log
```

`--reference` only for gcd/picorv32 (the only designs with
`<d>.drc.reference.json`). The stdout carries `DRC <d>: N rules,
M findings`, the per-rule table, `claim boundary:`, and
`antenna <d>: X net violations, Y pin violations` (or
`antenna …: unavailable — <reason>`); the JSON carries the same
plus per-finding bboxes and the `antenna` block
(`violating_nets`/`violating_pins`). 10 DRC legs total — one per
route DEF; the `gcd.s4-det` DEF is `cmp`-verified identical so it
needs no second DRC.

## Determinism spot-check (acceptance)

After `gcd.s4` and `gcd.s4-det` both exist:

```sh
cmp tests/designs/gcd/runs/drt-s4-posture-eval/gcd.s4.def \
    tests/designs/gcd/runs/drt-s4-posture-eval/gcd.s4-det.def \
  && shasum -a 256 tests/designs/gcd/runs/drt-s4-posture-eval/gcd.s4.def
```

Byte-identical ⇒ record the sha256 in the gcd results.md entry and
the `s4-det` extract's companion note. Any difference is a finding
(route/emit nondeterminism is a bug — `generate_drt_ours.sh
--verify` precedent), stop and root-cause before proceeding.

## Extract contract (committed artifacts)

One extract per completed leg at the design root (not ignored),
copied from the raw run log — **filtered verbatim lines, no
editing, no rounding** (perf-jpeg-2 precedent).

Route extract `tests/designs/<d>/<d>.drt.s4-posture-eval.<leg>.log`:

```sh
grep -E '^(drt: (mem |topos |premark_obs |phases |iter [0-9]+ bad=|attach iter|attach-census|res (iter|totals)|phase (iter|totals)|hard done|hard top|blocker-ext|total )|== drt emit|guided=|unrouted_|self_drc_|iter_progress|iter_prov|pin_collision|area_residual)' \
  <raw log> > tests/designs/<d>/<d>.drt.s4-posture-eval.<leg>.log
```

Excluded: `drt:   net[…]` per-net progress lines and the per-net
`  unrouted <name>` / per-pin detail lines that follow the census
(jpeg alone would add ~12 K lines; the counts are the evidence).
Implementer verifies the extract reproduces the numbers quoted in
`docs/results.md` (spot-check `route_ms`, `iterations`,
`unrouted=`, `unrouted_kinds`).

DRC extract `tests/designs/<d>/<d>.drc.s4-posture-eval.<leg>.log`:

```sh
grep -vE '^    ' <raw drc log> \
  > tests/designs/<d>/<d>.drc.s4-posture-eval.<leg>.log
```

The only lines dropped are the 4-space-indented per-finding bbox
detail (`drc_finding_line` output); everything else stays
verbatim — `DRC <d>: N rules, M findings` header, the
`rule/family/layer/bound/candidates/findings` table (all ~50
rows), `claim boundary:`, the `antenna` line(s), and the
`deltas vs`/`unclaimed`/`magic_total` summary when `--reference`
ran. Full JSON stays in `runs/` for follow-up.

## Sanity anchors (pre-registered — divergence ⇒ stop, investigate)

| design/leg | expected `unrouted=` (nets) | expected pins (NoPath+Unattachable) | source |
|---|---|---|---|
| gcd.default | 70 | 84 | `test_unrouted_probe_gcd` pinned literals (non-ignored — verify-suite green on this HEAD) |
| gcd.s4 | 12 | 23 | `test_unrouted_probe_gcd_s4` pinned literals; `iterations` ≈ 20 (windows at 8/12/16, cap 8+3·4) |
| picorv32.default | 1,814 | 3,188 | `picorv32.drt.blocker-ext-w4.default-steer.log` + status.md E6 row |
| picorv32.s4 | 790 | 2,431 | `*.blocker-ext-w3/w4.s4.log`; `iterations` ≈ 20 |
| jpeg.default-i2 | 12,647 unrouted / 33,921 routed | 22,719 (16,613+6,106) | perf-jpeg-2 R1 — **conditional**: valid only if the default route path is unchanged since v0.18.0; a divergence is a finding to name, not an automatic failure |
| aes/ibex | none same-head | — | 2026-11-28 numbers (aes 3,267 / ibex 3,694 unrouted) are pre-steer-default — context only |

`route_ms` has no pinned literal (session-dependent); the
same-session s4/default ratio per design is the comparator.
`iterations` has no pinned literal either — record actuals
(default ≤ 8 or the jpeg cap 2; s4 up to cap + 12).

DEF-content cross-checks (soft anchors — the CLI `--out-def` and
the test legs' `emit_leg`+`write_routed_def` path are the same
code, pinned historically by the `*_DEF_XXH3` consts):

- `gcd.s4.def` sha256 should start `2d5b0088…`;
  `picorv32.s4.def` `9306eea7…` (`tests/drt.rs` ~2497).
  (Both prefixes are pre-`drt-blocker-ext-w3`; the
  post-w3 DEFs recorded in the 2026-12-06 entries hash
  `1fce1316…` / `0b9d6ccd…` — the entries record actuals.)
- `gcd.default.def` sha256 `ec48baaf68881b1fdcbdb601b5223b33209de9d2b66062c9d844a1b19b88714b`
  — the committed `gcd.drt.ours.routed.def` (measured on this
  HEAD); `test_e2e_ours_def_deterministic_gcd` pins it byte-equal
  to a fresh default-posture emission inside the verify suite, so
  a CLI default leg reproducing it also re-proves emit
  determinism. (The older `27f76659…` in results.md ~10496 is
  stale — pre-steer-default code.)
- picorv32 default DEF sha256 was never pinned (gitignored) —
  record actuals only.

## Leg order (serial)

Cheapest-first so the extract/harness pipeline is proven on fast
legs before multi-hour commitments; jpeg last (longest pole):

1. gcd: `default` → `s4` → `s4-det` → DRC ×2 → extracts → commit
2. picorv32: `default` → `s4` → DRC ×2 → extracts → commit
3. aes: `default` → `s4` → DRC ×2 → extracts → commit
4. ibex: `default` → `s4` → DRC ×2 → extracts → commit
5. jpeg: `default-i2` → `s4-i2` → DRC ×2 → extracts → commit
6. decision table + docs close-out (decision.md)

Each design's DRC legs may run as soon as its two DEFs exist —
still serially, never overlapping a route leg.
