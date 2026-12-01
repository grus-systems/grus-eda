# drt-wave-steer: attach-cost-aware wave steering (§3.4)

`docs/e6-negotiation.md` §3.4 records the deepest known limit of
the negotiation work: `extend_once` connects a pin as soon as
*any* attach node enters the tree, and `try_pin_paint` only sees
candidates on in-tree nodes — so when the first-reached attach
corridor is contested, alternative attach nodes behind it are
never explored. Attach-side scoring (Mechanism B) can only
re-order candidates the wave already reached; it cannot steer
the wave toward a cheaper corridor. The `neg_wave` (1,312 pins)
and `neg_attach_stub` (1,539 pins) classes on picorv32 are the
measured residue this addresses.

This is the largest remaining DRT mechanism. It deserves a real
design pass inside the kurena pipeline — the spec fixes the
goal and the honest-measurement contract, not the implementation.

## Scope

1. **Design first.** Before implementing, write the mechanism
   into the task design docs: how attach geometry is priced
   inside the wave search — candidate shapes are terminal-edge
   penalties in `NetAdj`/`extend_once` or per-attach-node
   entrance costs; how `res_hist` (opt-in) and per-net `hist`
   feed it; how it interacts with the provisional-attach
   candidate pool (a steered wave should arrive at nodes whose
   attach candidates are actually paintable); determinism
   (snapshot reads only, fixed-order tie-breaks); and the
   iteration-budget cost (wave search is the hot loop — a
   per-node attach-price lookup must not multiply it).
2. **Implement** per that design. `NetAdj`/`extend_once` are
   named in §3.4 as the change sites; graph rebuild identity
   (`test_net_graph_rebuild_identity`) and the rayon
   determinism contracts must hold.
3. **Measure honestly** on gcd + picorv32: unrouted census,
   `route_ms`, `iter_prov`/`iter_progress` tails, peak RSS,
   probe re-run (`drt::probe` — negotiation share should fall;
   new residual classes named, not smoothed). The probe
   literals may need re-pinning from live runs (precedent:
   `drt-provisional-attach`).
4. **Negative result is valid.** If the steering cost exceeds
   its benefit at picorv32 scale (route_ms blowup like the
   res-hist read side), report the numbers and leave it
   opt-in or unmerged — do not ship a default regression.

## Hard constraints

- Determinism: fixed thread count ⇒ identical output; wave
  pricing reads frozen snapshots only.
- `OccMode::Disabled` and step-0 (`--res-hist-step 0`)
  byte-identity where the design surface allows; goldens
  regenerate via committed scripts if output legitimately moves.
- No silent default changes — posture is a decision-card item.

## Files

- `crates/grus-eda-core/src/drt/graph.rs` (`NetAdj`, node/edge
  costs), `crates/grus-eda-core/src/drt/maze.rs` (`extend_once`,
  attach interplay)
- `crates/grus-eda-core/tests/drt.rs`
- `docs/e6-negotiation.md` (§3.4 → landed design), `docs/results.md`
