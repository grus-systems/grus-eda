# steps — work packages, commands, commit plan

Serial throughout — `route_ms`/wall comparisons and the
multi-hour jpeg legs do not tolerate concurrency, and the
host has 16 GB RAM (never two heavy processes). Long legs in
the main checkout `runs/` only; the probe tests themselves
run in the worktree (legs.md §plumbing).

## WP0 — prep (worktree + main checkout)

```sh
cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda/.kurena/wt/drt-jpeg-residual-census
git status --porcelain && git log --oneline -1
ls tests/designs/jpeg/jpeg.placed.def tests/designs/jpeg/jpeg.guide
shasum -a 256 tests/designs/jpeg/jpeg.placed.def tests/designs/jpeg/jpeg.guide
# expect 290ff163… / 0d838b88… (main-checkout identical — verified)
cargo test --release -p grus-eda-core --test drt --no-run
mkdir -p /Users/q0tzly/dev/github.com/grus-systems/grus-eda/tests/designs/jpeg/runs/drt-jpeg-residual-census
```

## WP1 — implement the legs (code commit)

Edit `crates/grus-eda-core/tests/drt.rs` per legs.md:

1. Two `OnceLock`s + `jpeg_default_i2_leg()` /
   `jpeg_s4_i2_leg()` accessors (~1469–1590 region).
2. `JPEG_PROBE_THREADS`/`JPEG_PROBE_CHUNKS` consts +
   `jpeg_probe_chunks` helper (subset RouteDb construction,
   per-chunk probe + summary print, merge + positional sort).
3. `test_unrouted_probe_jpeg_s4` and
   `test_unrouted_probe_jpeg` bodies: route census prints →
   pre-registered route asserts → DEF emit + sha256 assert →
   chunked probe → merged census battery → (s4) wave censuses.
   Name prefixes `jpeg-s4-i2` / `jpeg-default-i2`; DEF outputs
   `jpeg.s4-i2.def` / `jpeg.default-i2.def` under
   `GRUS_DRT_JPEG_OUT`.

Commit 1: `test: add jpeg unrouted probe legs` — code only,
pre-registered literals included (they are expectations, not
measurements). No version bump (test-only; sha2 dev-dep
already present).

Gate before WP2: `cargo test --workspace --profile verify` +
`cargo clippy --workspace --all-targets -- -D warnings` green
in the worktree (compile-check the new code; the ignored
tests do not run).

## WP2 — s4-i2 leg (REQUIRED, ~4 h route + est. 0.5–3 h probe)

Attended, serial, wrapped in `/usr/bin/time -l`, RSS polled
during the probe phase (measurement.md §instrumentation):

```sh
cd <worktree>
/usr/bin/time -l env GRUS_DRT_JPEG_OUT=<main>/tests/designs/jpeg/runs/drt-jpeg-residual-census \
  cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_jpeg_s4 -- --ignored --nocapture \
  2>&1 | tee <main>/tests/designs/jpeg/runs/drt-jpeg-residual-census/jpeg.s4-i2.probe.log
```

Watch points: pre-registered asserts fire within seconds of
leg init (route divergence = stop); DEF sha256 assert after
emit (~min 5–10 of probe phase); chunk-0 canary prints its
summary first (~15–30 min in) — check RSS trajectory before
letting bulk chunks run; if RSS approaches ~14 GB, kill and
record the measured limit (decision.md §infeasibility).

Post-run: `cmp`/`shasum -a 256` the emitted
`jpeg.s4-i2.def` vs `runs/drt-s4-posture-eval-head/
jpeg.s4-i2.def` (external byte-identity check), extract per
measurement.md §extract contract →
`tests/designs/jpeg/jpeg.drt.jpeg-residual-census.s4-i2.log`.

## WP3 — census analysis + pin commit

From the raw log + extract: build the results.md census
tables (per-class pin/net counts, `xt.cells`, WB| owner-kind
histogram, WX| 8-bucket incl. `pocket_clean`, WE|/NW| window
outcomes, `NW|` ripupable/window_exhausted/pocket_geometric/
unattributed split, WD| death census, AR| residual census,
`w4_owners`), the feasibility record (route_ms, probe_ms per
chunk, peak RSS, threads=4 rationale), and the verdict per
decision.md §census verdict criteria.

Commit 2: `test: pin jpeg s4-i2 probe census literals` —
~60 aggregate asserts (sibling field set) + `route_digest`
const + the committed extract. If the default leg also ran,
its literals pin in the same or a following commit.

Commit 3 (docs): `docs: record jpeg residual census` —
`docs/results.md` entry (commands, anchors, census tables,
feasibility, verdict, named follow-up), `docs/e6-
negotiation.md` census-verdict paragraph, `docs/status.md`
E6 residual clause update.

## WP4 — default-i2 leg (CONDITIONAL)

Only if decision.md §default leg's rule passes. Same
instrumentation; extract →
`jpeg.drt.jpeg-residual-census.default-i2.log`; literals pin
in commit 2/3. If skipped: results.md records the measured
justification (s4 wall + remaining budget).

## WP5 — close-out

`cargo test --workspace --profile verify` + clippy green;
`git status` review — only intended files
(`tests/drt.rs`, `docs/*`, `tests/designs/jpeg/*.log`,
`kurena/tasks/drt-jpeg-residual-census/design/`); no
`runs/` artifacts staged (gitignored anyway); explicit-path
`git add` only.
