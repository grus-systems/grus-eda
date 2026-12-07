# decision — pre-registered rules

Fixed before leg 1 runs; recording them here keeps the
verdict honest (the `drt-s4-posture-eval-head` precedent).

## Route divergence

Any pre-registered route assert failing (unrouted count,
FailKind fold, `iterations`, `iter_progress`/`iter_prov`,
blockers histogram, attach-census, DEF sha256) is a
**determinism/byte-identity finding** — stop, root-cause,
record in results.md. Do not re-pin silently, do not rerun
until explained. The worktree's `crates/` tree is verified
identical to the CLI legs' tree (`git diff 95043d0 HEAD --
crates/` empty), so divergence means a real bug or an
input-file difference — check `shasum` of
`jpeg.placed.def`/`jpeg.guide` first.

## Census verdict criteria

The results.md entry must name, from the measured census:

1. **Dominant residual class** — the largest
   `class_counts`/`nw.class_*` population, with pin+net
   counts.
2. **Mechanism coverage** — for each negotiation class
   (`neg_wave*`, `neg_attach_stub`), whether the existing
   machinery inputs cover a meaningful share: `NW|`
   `class_ripupable` (bounded rip-up could reach),
   `class_window_exhausted` (a 4th window — `w4_owners`
   evidence), `class_pocket_geometric` + `geom_*` (floor),
   `class_unattributed`/`neg_wave_unattributed` (evidence
   gap). "Meaningful" = the class carries a double-digit
   share of the 22,302 failed pins; state the share.
3. **`pocket_clean`** (`wr.buckets[5]`) and the other 7
   `WX|` buckets reported as measured.
4. **Named follow-up** — if a bounded fix suggests itself
   (e.g. "w4 window would cover N pins"), record it as a
   named follow-up ticket candidate. **Do not implement.**

## Default-leg affordability (spec bullet 2)

Run `test_unrouted_probe_jpeg` (default-i2) iff, after the
s4-i2 leg completes:

- s4-i2 total wall (route + probe) ≤ ~6 h, **and**
- ≥ ~4 h of attended session budget remains (route ~37 min +
  probe est. ~1–3 h at `JPEG_PROBE_THREADS=4` over 12,647
  nets / 22,719 pins — similar pin count to s4 but ~3× the
  per-net graph builds).

Otherwise skip with the measured justification recorded
(the leg stays in-tree `#[ignore]`d; its DEF-sha256 assert
remains the byte-identity contract for whenever it runs).
The skip decision is made **after** the s4 measurement, not
pre-committed — it is resource-driven, and the s4 census is
the spec's primary target either way.

## Infeasibility branch (spec bullet 5)

If the full probe cannot complete (OOM kill, wall-time
exhaustion):

- The chunk summary lines already printed + `/usr/bin/time
  -l` peak RSS + per-chunk `probe_ms` are the measured
  limit — record all three in results.md.
- If the process died, the killed log is renamed
  `attempt<N>` and its chunk lines are the partial census;
  do **not** silently rerun-and-drop.
- The leg + pre-registered route asserts + DEF byte-identity
  evidence still land — that is the honest partial
  deliverable. A follow-up ticket can re-run the probe with
  a lower `JPEG_PROBE_THREADS` or a pinned subset if the
  census is still wanted.

## Verify gate

`cargo test --workspace --profile verify` + clippy
`-D warnings` green before merge; the jpeg legs are
`#[ignore]`d and must not run in the default suite (they
would add ~5 h). gcd/picorv32 probe legs untouched — the
change is additive; their pinned literals must not move.
