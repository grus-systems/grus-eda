# sta-latch-parasitic: latch-heavy + SPEF + ICG fixture vs OpenSTA

The latch borrowing model (`dlxtp`/`dlxtn`/`dlxb*`/`dlrt*`/`dlrb*`
D→Q arcs, open-edge launches, RESET_B recovery/removal — R5,
`v0.1.68`) is implemented and pinned on `sta_edge/latch_borrow`,
but that fixture is small, zero-wire, and hand-shaped. No public
test design is latch-heavy: across gcd/picorv32/aes/ibex/jpeg
placed DEFs the total latch count is **1** (`ibex` `dlxtn`), and
`dlclkp` ICG cells appear in synth netlists but in zero placed
instances — so borrowing under parasitics and ICG clock-gating
are validated only on toy inputs. An external review asks for a
fixture that exercises exactly this regime.

## Scope

1. **Fixture**: a hand-written sky130-cell circuit under
   `tests/designs/sta_edge/` (or a sibling dir if SPEF doesn't
   fit the edge pattern — repo rules allow sky130-only handmade
   circuits) with:
   - a **latch-dominant** array — enough `dlxtp`/`dlxtn` (and
     ideally `dlxb*`/`dlrt*`/`dlrb*` coverage where cheap) that
     borrowing is the common case, not an edge case;
   - **`dlclkp` ICG clock gating** on a real clock branch —
     the check that it does NOT land in `unmapped_cells` and is
     treated as a propagated clock source correctly;
   - paths deliberately needing **timing borrowing** (long
     logic into latch-D pins, tight clock period);
   - an SDC (clock, generated clock through the ICG if
     applicable) and a **SPEF** — hand-written small SPEF is
     acceptable if it exercises coupling caps; if extraction is
     feasible in the LibreLane container, prefer real parasitics.
2. **Reference + gate**: `generate_ref.sh` drives OpenSTA in the
   pinned container on the same DEF/SDC/SPEF; committed
   `.reference.json`; a test compares our `sta` output within
   the fixture's stated tolerance (follow the strict
   `sta_edge/*` precedent — tight floors, named residuals).
3. **Explicit checks**:
   - `dlclkp` absent from `unmapped_cells`/`unsupported_arcs`
     counts (or the count is explained if OpenSTA also skips);
   - latch-D endpoints show borrowing-consistent slack vs
     OpenSTA (not just total WNS — per-endpoint where cheap);
   - SPEF coupling caps contribute (a coupling-dominated net
     should move delay vs the zero-wire run — prove it fires).
4. **Borrowing iteration cost**: record sta wall time on the
   fixture; if latch-D re-convergence iterates, note the
     iteration count — feeds `sta-scale-bench`.

## Hard constraints

- sky130 cells only; no invented Liberty content — the fixture
  uses the committed PDK libs.
- Tolerance honesty: strict fixture floors like other
  `sta_edge/*` tests; any residual named with numbers, never
  widened silently.
- If OpenSTA and ours genuinely diverge on a borrowing corner,
  that is a bug report — fix it or name it precisely; do not
  tune the fixture to hide it.

## Files

- `tests/designs/sta_edge/<new-fixture>/` (def, sdc, spef,
  generate_ref.sh, reference.json)
- `crates/grus-eda-core/tests/` sta test wiring
- `docs/results.md` dated entry
