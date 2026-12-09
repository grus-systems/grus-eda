# drt-met1-hull-penalty — phase-b (conditional)

Engaged **only** on verdict `shipped` — ≥1 priced arm passes every
decision.md §3 clause. On `penalty-insufficient` or
`penalty-futile`, the ticket lands measurement-only: arm table +
verdict in `docs/results.md`, `e6-drt.md` follow-up note, no `crates/`
src diff, no version bump, committed DEFs untouched, working-tree
patch reverted (probes.md §4).

## 1. Posture collapse (the shipped shape)

The Phase-A `Option<u32>` probe knob collapses to the shipped
constant — the penalty becomes the default posture, not an opt-in:

- `graph.rs`: `hull_masked_layer` drops `"met1"` → masks `{li1}`
  only (the predecessor arm's change, now permanent — the mask was
  the named structural defect). `hull_penalty_layer` stays
  `{"met1"}`; `HullMask::unmask_layer` is removed (dead — met1 is
  unmasked at construction for every `HullMask::new` caller,
  including `probe_unrouted`, dump tests, and memory censuses —
  consistent posture everywhere). `seg_priced` is unchanged.
- `maze.rs`: `MazeConfig.hull_met1_penalty: Option<u32>` →
  `hull_penalty: u32` with `Default` = the winning K (named const,
  e.g. `HULL_MET1_PENALTY_DEFAULT`); `route_nets_with_progress`
  drops the `unmask_layer` call; `route_prepared` passes
  `cfg.hull_penalty` directly.
- `main.rs`: `--hull-met1-penalty` stays as an override flag
  (default = shipped K) — **recorded choice**: the flag is the
  sweep knob the site already has; removing it in Phase B and
  re-adding for future sweeps is churn. `0` remains reachable as
  the documented degenerate (open) posture; masked-met1 is no
  longer expressible — penalty → ∞ is its limit and the mask
  itself was measured harmful. Alternative considered: const-only,
  no flag — rejected for the churn reason.
- Non-shipping magnitudes remain reachable via the flag for future
  sweeps; the shipped default is the gate winner.

## 2. Regeneration + gates (ship path)

1. Version bump `[workspace.package]` patch bump in the same
   commit as the functional change (0.18.20 → 0.18.21).
2. `tests/designs/generate_drt_ours.sh picorv32` (detached ~12–20
   min) → regenerates `picorv32.drt.ours.routed.def` +
   `picorv32.drt.ours.reference.json` via `check_drt_ours.sh`
   step E. `--verify` second emit must `cmp`-match.
3. **All decision.md §3 invariants re-verified on the regenerated
   artifacts** (not just probe emits): unrouted ≤ 1,814,
   met2+ share ≤ 0.8710 (re-census the committed DEF),
   antenna ≤ 119, `lef_expressible` ≤ `PINNED_LEF_RESIDUALS`
   (Magic-side join — the probe gate's cheap predictor must hold
   under the real golden; if the Magic join fails where the probe
   passed, the arm does not ship — revert to measurement-only and
   record), gcd unrouted ≤ 70 + findings 0, determinism.
4. **Prove-red**: any moved golden/literal pin (route digests,
   `PINNED_LEF_RESIDUALS` counts if they shift, emit-census
   literals in tests) is updated with a demonstrate-the-failure
   record — break the pin, show red, restore, show green.
5. `docs/results.md` shipped entry (arm table + shipped numbers +
   runtimes), `docs/e6-drt.md` mechanism resolution note,
   `docs/status.md` line.

## 3. Commit shape

One functional commit: `crates/` src + `main.rs` flag + version
bump + regenerated picorv32 artifacts + prove-red pin updates;
docs may follow in the same or an immediately adjacent commit per
repo convention (functional change + version together is the hard
rule). The Phase-A patch diff is superseded by this committed
shape — run-record.md keeps both verbatim.

## 4. Named residuals to record either way

- Via/relax/access geometry inside foreign hulls is legal-but-
  unpenalized (legs.md L1.3) — if the shipped arm's gains
  concentrate in stub/via geometry rather than plane wire, the
  surcharge keying is incomplete → follow-up ticket.
- `p512`-class saturation: if the winner is `p128`/`p512` (near-
  mask regime), the penalty is acting as a soft mask — record
  whether share gain survives meaningfully below the mask limit.
- li1 remains masked (unchanged, documented reason); per-master
  met1-paint refinement remains an unexplored alternative.
