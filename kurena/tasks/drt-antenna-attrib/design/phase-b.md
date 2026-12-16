# phase-b — conditional bounded fix (only on `mechanism-named`)

Phase B starts only when decision.md §1 yields
`mechanism-named:<class>`. This document fixes the candidate
evaluation, the fix shape per named mechanism, and the
acceptance gates — written now so the verdict maps to a plan
without post-hoc reasoning.

## Candidate evaluation (boundedness pre-assessed)

### B1 — diode insertion at emit: NOT bounded (disqualified)

`drt/emit.rs` serializes `COMPONENTS`/`NETS` from `design_db`
placements and routes; there is no machinery to add a cell, place
it, and connect it. Inserting `sky130_fd_sc_hd__diode_2` on
violating nets requires netlist mutation + placement + a routed
connection — a multi-stage feature, not a ticket-sized diff.
Additionally the preview census indicates OpenROAD's own route
carries **zero** diodes, so this mechanism is unlikely to be
named. Disqualified outright; if the census somehow shows
OpenROAD>0, diode insertion becomes a *named follow-up*, still
not this ticket.

### B2 — antenna-aware maze cost: conditionally bounded

`edge_cost` (`crates/grus-eda-core/src/drt/maze.rs:2669`) prices
every A* edge expansion (wire segments + via edges + relaxed
vias); adding an antenna term means carrying per-net accumulated
exposed side-area (perimeter proxy) state through the search —
the checker accumulates *union* perimeter per connected
component, which the maze does not track. Two scoping options,
evaluated in order:

- **B2a global cost term** — surcharge edges on layers/net
  states that accumulate side area. Reject unless it can be
  proven inert on non-violating nets: it changes the cost
  landscape for *every* route, so byte-identical output on
  non-violating nets is implausible. Almost certainly
  disqualified on the "bounded" bar.
- **B2b violating-net-only second pass** — after the default
  route completes, re-route only the violating nets under a
  modified policy. This collapses into B3 mechanically; prefer
  B3's framing.

### B3 — post-route antenna fixup: the bounded candidate

Shape: a pass after the main route (inside `grus-eda drt`,
before emit) that, for each net the antenna check flags:

1. rip up the net's routed geometry (existing ripup machinery —
   `RipupMode`, negotiation census paths);
2. re-route it under a bounded policy chosen by the named
   mechanism (`decision.md` §1 classes), e.g.:
   - `pin_access_paint`: reroute with met1/li1 stub
     minimization or forced earlier layer escape;
   - `layer_choice`: bias layer costs / `pref_axis` for the
     violating nets toward the guide-consistent layers T6
     identifies;
   - `antenna_unaware_long_wire`: a scoped per-net
     wirelength/perimeter surcharge in the violating-net
     re-route only;
3. leave every non-violating net's committed geometry
   untouched (prove by per-net DEF diff — the
   `drc_posture_diff.py`/recount grammar — non-violating nets
   byte-identical);
4. re-run the antenna check; iterate only if bounded (cap the
   pass count, e.g. one fixup wave — record the cap).

Boundedness hinges on the router exposing a per-net reroute
entry point. If none exists and building one exceeds the
ticket, B3 is disqualified → measurement-only. The design
stage does not pre-write the code; the implement stage picks
the smallest mechanism-consistent variant and records why.

## Whichever fix ships — invariants (acceptance Phase B)

- `drc::antenna` join stays **exact** vs `check_antennas` on
  the regenerated DEF — per-net (name, pin labels, violated
  layer set), the `picorv32_per_net_matches_reference` method;
  not just totals.
- picorv32 default-posture routed nets do not regress:
  unrouted ≤ **1,814**, `lef_expressible` findings ≤ pinned
  residuals (li.3=19, met1.2=198, met3.6=5 —
  `PINNED_LEF_RESIDUALS`, `tests/drt.rs:8282`).
- gcd control green: `gcd.drt.ours` emit + `grus-eda drc`
  antenna 0/0; `gcd_drt_ours_counts` unbroken.
- Determinism `cmp`-clean (`generate_drt_ours.sh picorv32
  --verify`-equivalent evidence or the recorded arm actually
  run — picorv32 `--verify` was previously not run; if the fix
  makes the emit longer, record which verify arms ran).
- Version bump in the **same commit** as the functional change
  (`[workspace.package] version` in root `Cargo.toml`; 0.x →
  patch for fix/internal change).
- Golden changes carry **prove-red**: disable/break the fix,
  show the gate goes red, restore (AGENTS lesson 7).
- Emit leg: `generate_drt_ours.sh picorv32` detached (~12 min
  baseline; a fixup pass adds its own runtime — record it),
  then `check_drt_ours.sh picorv32` regenerates
  `picorv32.drt.ours.reference.json` (committed — the golden
  MUST move with the fix; `input_def_sha_prefix` re-verified).

## If no bounded fix qualifies — measurement-only landing

- No `crates/` change, no version bump.
- Deliverables: `design/run-record.md` (verdict + numbers +
  hypothesis evaluation lines per decision.md §2), the T1–T8
  tables in `docs/results.md` (transcribed from the tool's
  `--md`/`--out` output), `docs/e7-drc.md` §20 +
  `docs/status.md` E7 row updated, sharpened residual
  sentence. No `crates/` change, no `Cargo.toml` bump.

## Phase B probe legs (only if reached)

Same legs as Phase A on the **regenerated** DEF:

1. `generate_drt_ours.sh picorv32` (detached) → new DEF +
   emit log; sha256 recorded.
2. `check_drt_ours.sh picorv32` → regenerated committed JSON;
   `git diff` must show only the expected moved fields
   (antenna counts, def_metrics, census lines) — anything else
   is a finding.
3. `antenna_probe.sh` ×2 on the new DEF + `grus-eda
   drc` ×2 → `cmp`-clean; per-net join exact.
4. `antenna_decompose.py` on new-vs-old verbose logs → the
   "what the fix changed" table (violation instances before/
   after by class × rule).
5. `generate_drt_ours.sh gcd --verify` + gcd `grus-eda drc`
   control.
6. `cargo test --workspace --profile verify` + clippy
   `-D warnings`.
