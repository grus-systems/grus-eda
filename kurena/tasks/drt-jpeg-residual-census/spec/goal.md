# drt-jpeg-residual-census: decompose the jpeg unrouted residual on HEAD

Every negotiation ticket so far (`drt-neg-attach-stub` →
`drt-neg-wave-postb1`, `drt-neg-attach-residual`,
`drt-blocker-ext-w4-postb1`) was attributed on picorv32/gcd —
the designs with committed `probe_unrouted` legs. **jpeg has
never been censused**: under the best measured posture
(s4+displacer, `capped@2`) it still carries **4,123 unrouted
nets / 22,302 pins** (`NoPath`=21,347 + `Unattachable`=955) —
the largest absolute residual in the suite by an order of
magnitude, concentrated in giant nets (clk 4,376 pins, ena
3,357).

This ticket extends the probe census to jpeg and answers the
same question the picorv32 arc answered: is the residual
**geometric floor** (pocket/immovable walls — done) or
**negotiation-addressable** (named movable owners, window
exhaustion, attach-stage deaths)? jpeg's scale may expose
classes picorv32 never reached.

## Scope

1. **Probe leg**: add `test_unrouted_probe_jpeg` (and an s4
   variant if the harness needs one) mirroring the picorv32
   legs — same `probe_unrouted` entry, same census lines
   (`WX|`/`WB|`/`WE|`/`AR|`/`NW|`/`WP_BUCKETS` classification,
   `unrouted_kinds`, blocker-owner records). Reuse
   `tests/designs/jpeg/` inputs (`jpeg.placed.def`,
   `jpeg.guide`, techlef/lef); follow the existing leg
   structure exactly — no new census machinery unless a
   jpeg-scale gap forces it (justify in design doc).
2. **Legs on HEAD** (v0.18.17 tree): jpeg s4+displacer
   `--max-iters 2` probe (~4 h — the `drt-s4-posture-eval-head`
   precedent; run attended in main checkout, restart-from-
   scratch on session kill, keep partial logs), plus the
   shipped-default jpeg probe if affordable (~2.3 h) or the
   cheapest posture that still exercises the census.
   gcd/picorv32 probe legs must stay green — the new test is
   additive.
3. **Census analysis**: per-class pin/net counts
   (`neg_wave*` split, `neg_attach_stub`, `geom_*`,
   `pocket_clean`, unattributed), `WB|` owner-kind
   histogram, `WE|`/`NW|` window outcomes, and the
   ripupable/window_exhausted/pocket_geometric classification
   the post-B1 census defined. Memory/time feasibility at
   jpeg scale must be recorded (the census structures are
   per-pin — check blowup honestly).
4. **Verdict**: name the dominant residual class and whether
   any mechanism input covers a meaningful share. If a
   bounded fix suggests itself, **do not implement it** —
   record it as the named follow-up; this ticket is
   measurement + test-infrastructure only.

## Hard constraints

- Census/attribution only — **no routing-behavior change**;
  probe legs must reproduce the CLI route byte-identically
  (digest/xxh3 evidence like sibling legs).
- `--max-iters 2` cap on jpeg legs, stated explicitly.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green; the new jpeg leg is `#[ignore]`d like
  siblings (not in the default suite).
- Long legs in main checkout `tests/designs/*/runs/` only.
- If jpeg-scale census proves infeasible (memory/time),
  record the measured limit and land the leg + partial
  census as the deliverable — do not silently shrink scope.

## Files

- `crates/grus-eda-core/tests/drt.rs` (new jpeg probe legs)
- `crates/grus-eda-core/src/drt/probe.rs`, `maze.rs` (only
  if a jpeg-scale census gap forces a change — prefer none)
- `docs/results.md` (the census tables — deliverable)
- `docs/e6-negotiation.md`, `docs/status.md`
- `tests/designs/jpeg/` `.log` extracts per convention
- `Cargo.toml` only if version bump applies
