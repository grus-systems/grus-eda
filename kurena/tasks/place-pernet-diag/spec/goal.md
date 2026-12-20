# place-pernet-diag: per-net HPWL phase diagnostics for the placement engine

Small production instrumentation ticket. The picorv32 placement probe
(committed `tests/designs/picorv32/placement_probe_census.json`) proved
that grus-eda's routed-wirelength gap versus OpenROAD is a placement main
effect concentrated in high-fanout nets: the median net is at parity
(-247 DBU) while 33-terminal nets degrade by ~+150k DBU each (+25%), and
total placement HPWL is +4.6%. What is unknown is WHERE in the engine
the degradation arises: the star-model `cg_initial_place` (known in the
published literature to distort high-fanout geometry), the WA gamma
annealing schedule in the Nesterov loop, or the density-force balance.
Answering that requires per-net HPWL recorded at phase boundaries, which
the engine does not currently expose. This ticket adds exactly that
diagnostic surface — no algorithm changes, no tuning.

## Scope

- Extend the placement engine so that per-net HPWL (DBU and/or um,
  matching the existing `compute_hpwl_um` surface) is captured at two
  phase boundaries: (1) after `cg_initial_place` completes, before the
  Nesterov loop starts; (2) at the end of global placement (the returned
  solution). Per-net means: net name (or stable net id mapping to the
  design DB), pin count, HPWL at the phase boundary.
- Expose the diagnostics through the `grus-eda place` CLI as an opt-in
  machine-readable output (e.g. `--diag-json <path>` or folded into an
  existing report json if one exists — follow the CLI's existing report
  conventions; look before choosing). Default behavior must be
  byte-identical output DEF and unchanged report files when the flag is
  absent.
- Keep the diagnostic capture allocation-free in hot loops: collect
  positions at the two boundaries and compute HPWL with the existing
  HPWL computation path; do not perturb the solver (same iterations,
  same arithmetic, same results — prove by byte-identical output DEF
  with and without the flag).
- Bump the workspace version per the repo versioning rule in the same
  commit.

## Acceptance-relevant constraints

- No algorithm, parameter, or numerics changes: the placed DEF for
  picorv32 (and every existing golden) must be byte-identical before
  and after this change when the diagnostic flag is not used, and also
  byte-identical when it is used.
- The diagnostic JSON schema is documented in the commit message or
  `docs/` briefly (field names, units, net identification).
- Existing tests pass; add unit coverage for the diagnostic emission
  itself (e.g. a small synthetic design where per-net HPWL at both
  phases is verifiable).

## Non-goals

- No fix for the high-fanout degradation itself (a follow-up ticket
  informed by the measurements).
- No analysis run on picorv32 in this ticket — the measurement using
  the new surface is done separately after merge.
- No changes to the probe harnesses or censuses.

## Files

- `crates/grus-eda-core/src/placement/nesterov.rs` (phase-boundary capture)
- `crates/grus-eda-core/src/placement/wirelength.rs` or a new small module if cleaner
- `crates/grus-eda-cli/src/main.rs` or wherever the `place` command lives (CLI flag)
- `Cargo.toml` workspace version bump
- tests as needed
