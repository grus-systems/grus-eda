# drt-s4-posture-eval: measure s4+displacer vs shipped default across designs

The negotiation arc (`drt-neg-attach-stub` → `drt-neg-wave-blockers`
→ `drt-neg-wave-residual` → `drt-blocker-ext-w3`, v0.18.8–v0.18.12)
cut picorv32 s4+displacer unrouted from 1,452 → **790 nets**
(−45.6%) and gcd s4 to 12 — but only under the opt-in posture
(`--res-hist-step 4 --ripup-mode displacer`). The shipped steered
default still produces 1,814 unrouted nets on picorv32 at roughly
half the route time. Before any default-ization or preset decision,
the posture needs a **cross-design measurement**: unrouted nets,
route_ms, and DRC/antenna on every public test design under both
postures.

This is a **measurement ticket — routing code does not change**.
Output: a decision table in `docs/results.md` that either
justifies a follow-up default-ization/preset ticket or names why
the posture stays opt-in.

## Scope

1. **Legs**: for each routed test design — gcd, picorv32, aes,
   ibex, jpeg — run `grus-eda drt` (or the existing probe legs
   where they already cover the posture) under:
   - shipped default (steered, `MAX_ITERS` default cap)
   - s4+displacer (`--res-hist-step 4 --ripup-mode displacer`)
   Record unrouted nets/pins, `route_ms`, iterations fired,
   `WE|` window census where applicable, and `grus-eda drc`
   findings + antenna counts on the emitted DEFs.
2. **jpeg cost control**: jpeg legs are ~2.3 h each at default;
   s4 adds up to 3 extension windows. Measure with the same
   `--max-iters` cap the existing jpeg baseline uses, and state
   the cap explicitly — a capped-leg comparison is still valid
   evidence if labeled.
3. **Decision table**: per design — unrouted Δ, route_ms ratio,
   DRC/antenna Δ, and a keep-opt-in / preset / default-candidate
   recommendation with the reasoning recorded before any code
   change is proposed.
4. Long legs in the **main checkout** `runs/` dirs — never
   `.kurena/wt/` (kurena#39).

## Hard constraints

- **No routing-code changes** — this ticket measures only;
  test-harness additions (legs, extract commits) are allowed.
- Determinism spot-check: repeat at least one s4 leg and confirm
  byte-identical DEF.
- `cargo test --workspace --profile verify` + clippy `-D warnings`.
- All numbers come from real runs — no extrapolated estimates
  presented as measurements.

## Files

- `crates/grus-eda-core/tests/drt.rs` (only if new probe legs
  are needed for a design/posture pair)
- `docs/results.md` (the decision table — the deliverable)
- `docs/e6-drt.md`, `docs/status.md` (posture recommendation
  recorded if the data supports one)
- `tests/designs/*/runs/` outputs gitignored — commit extracts
  per the `.log` convention
