# measurement — leg commands, artifacts, extracts, anchors

Probe legs are **tests**, not CLI runs: they execute in the
**worktree** (`cargo test --release` builds `target/` there —
fresh build, budget ~15–30 min once) while long-leg artifacts
land in the **main checkout** gitignored
`tests/designs/jpeg/runs/drt-jpeg-residual-census/` (kurena#39
convention — survives worktree deletion). Committed `.log`
extracts are copied back into the worktree's
`tests/designs/jpeg/` before each commit. Legs are **serial** —
never two jpeg legs (or any heavy job) concurrently on the
16 GB host.

## Step 0 — prep (worktree)

```sh
cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda/.kurena/wt/drt-jpeg-residual-census
git status --porcelain          # expect clean
ls tests/designs/jpeg/jpeg.placed.def tests/designs/jpeg/jpeg.guide
cargo test --release -p grus-eda-core --test drt --no-run   # build once
mkdir -p /Users/q0tzly/dev/github.com/grus-systems/grus-eda/tests/designs/jpeg/runs/drt-jpeg-residual-census
```

Inputs verified this session: worktree `jpeg.placed.def` +
`jpeg.guide` sha256-identical to the main checkout copies the
CLI legs used (`290ff163…` / `0d838b88…`).

## Commands

```sh
# s4-i2 — REQUIRED leg (~4 h route + est. 0.5–3 h probe, attended)
GRUS_DRT_JPEG_OUT=/Users/q0tzly/dev/github.com/grus-systems/grus-eda/tests/designs/jpeg/runs/drt-jpeg-residual-census \
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_jpeg_s4 -- --ignored --nocapture \
  2>&1 | tee /Users/q0tzly/dev/github.com/grus-systems/grus-eda/tests/designs/jpeg/runs/drt-jpeg-residual-census/jpeg.s4-i2.probe.log

# default-i2 — OPTIONAL leg (decision.md §default leg); ~37 min
# route + probe. The bare filter substring-matches BOTH tests —
# run it ONLY with the s4 test skipped:
GRUS_DRT_JPEG_OUT=…same… \
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_jpeg -- --ignored --nocapture \
  --skip test_unrouted_probe_jpeg_s4 \
  2>&1 | tee …/jpeg.default-i2.probe.log
```

**Never** run `cargo test … test_unrouted_probe_jpeg` without
the `--skip` (or `test_unrouted_probe_jpeg_s4` alone is safe —
its name is not a substring of the default test's). Two legs
in one process = two OnceLock routes + two probes concurrently
→ OOM/corrupted `route_ms`.

### Instrumentation (feasibility record — spec bullet 3)

- Wrap each leg in `/usr/bin/time -l` (macOS peak RSS) — record
  `maximum resident set size` in results.md.
- During the probe phase, poll RSS: `while true; do ps -o
  rss= -p <test-pid> >> rss.log; sleep 30; done` — the chunk-0
  canary's peak is the memory-bound datum; record per-chunk
  `probe_ms` (printed) + observed RSS trajectory.
- `route_ms`/`probe_ms` have no pinned literals (session-
  dependent); the same-session s4/default ratio is the
  comparator, per eval convention. No `GRUS_DRT_TIMING`/
  `GRUS_DRT_MEM` (probe legs don't consume the timing sink;
  mem census is a route-phase tool).

### Restart protocol (eval-head precedent)

If a leg dies mid-run: rename the killed log
`jpeg.<leg>.attempt<N>.log`, rerun from scratch (the OnceLock
route is in-memory only — no checkpoint). Chunk summary lines
already printed survive in the killed log — that *is* the
partial census; record it before rerunning. Iteration markers
can't be compared across attempts (no `drt:` phase lines in
test legs) — the pre-registered route asserts at test start
are the divergence check: a rerun that passes them reproduced
the route.

## Extract contract (committed artifacts)

`tests/designs/jpeg/jpeg.drt.jpeg-residual-census.<leg>.log`
for each leg that ran — filtered verbatim, no editing:

```sh
grep -E '^(jpeg-(s4-i2|default-i2):|== |guided=|unrouted_kinds|unrouted_blockers|iter_progress|iter_prov|attach-census|def=)' \
  <raw probe log> \
  | grep -vE 'pins=\[|region_escape|NW\| pin |AR\| pin ' \
  > tests/designs/jpeg/jpeg.drt.jpeg-residual-census.<leg>.log
```

Keeps: route census lines, `== … probe ==`/`== … crosstab ==`
headers, all `name: <class>=N nets=M` class lines, `bridged_
union`/`chunk` summaries, every `WB|`/`WX|`/`WE|`/`WD|`/`WI|`/
`NW|`/`AR|`/`XT|` aggregate line, `def=`/`bytes=`/`xxh3=`/
`sha256=` line. Drops: per-net `  <net> pins=[…]` detail
(jpeg's clk-scale lines alone would add ~4K lines/~15 MB),
`NW| pin`/`AR| pin` per-pin detail (~20K+ lines),
`region_escape` pin lists (the class counts already carry the
information; `region_escape` is provenance, not a class).
Expected size: a few hundred lines — committable.

## Sanity anchors (pre-registered — divergence ⇒ stop, investigate)

All literals transcribed from the committed HEAD extracts +
DEFs; asserted in-test commit 1, not hand-measured:

| leg/metric | expected | source |
|---|---|---|
| s4 `guided`/`routed`/`unrouted` | 46,568 / 42,445 / **4,123** | `jpeg.drt.s4-posture-eval-head.s4-i2.log` emit line |
| s4 `iterations` | **14** (cap 2 + 3 windows × 4) | same |
| s4 `iter_progress` | `46568,34735,22773,15260,11657,9938,16132,10965,8887,7699,14520,9227,7496,6607` | same |
| s4 `iter_prov` | `1326557,0,616305,545284,565477,0,803256,683142,611980,0,820027,650477,560117,0` | same |
| s4 `unrouted_kinds` | `NoPath`=21,347 `Unattachable`=955 (22,302 pins) | same |
| s4 `unrouted_blockers` | l0: Obs208 ObsPin743 Net8; l1: Obs2965 ObsPin174 Net9907; l2: Obs36 Net2824; l3: Pin1 | same |
| s4 `attach-census` | pins=166,102 attached=131,026 refused=955 not_attempted=34,121 | same |
| s4 `blocker-ext` windows | 3 fired @ iters 2/6/10, `soft_iters=3` | same (`blocker-ext window=` lines) |
| s4 DEF | 48,393,971 B, sha256 `9661816a836cdcd979527b430ab52f12821f7364de17147afd744e88455592d1` | `runs/drt-s4-posture-eval-head/jpeg.s4-i2.def` |
| default `unrouted`/`iterations` | 12,647 / 2 | `…default-i2.log` |
| default `unrouted_kinds` | `NoPath`=16,613 `Unattachable`=6,106 (22,719 pins) | same |
| default `unrouted_blockers` | l0: Obs191 ObsPin447; l1: Obs1779 ObsPin178 Net8361; l2: Obs28 Net1474; l3: Pin1 | same |
| default `attach-census` | pins=166,102 attached=112,377 refused=6,106 not_attempted=47,619 | same |
| default DEF | 31,953,147 B, sha256 `43f146a1e7038d85aa18dd35145f6869b7aa8fb27126b7e5905de36f3cd13e64` | `runs/…/jpeg.default-i2.def` == perf-jpeg-2 R1 anchor |
| `route_ms` | no literal (session-dependent) | — |

`route_digest` is printed, literal-pinned in commit 2 after
the measured run (house convention: pin-after-measure).
