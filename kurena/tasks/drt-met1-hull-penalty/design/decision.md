# drt-met1-hull-penalty — decision (pre-registered ship gate)

This file is the authoritative ship gate and verdict rule. It is
written **before** any arm emit is run and must not be edited to fit
outcomes — amendments require a documented reason in `run-record.md`
recorded before the affected metric is computed.

## 1. Arm inventory (fixed)

All arms run the **default posture** — the bare `generate_drt_ours.sh`
argv minus `--reference`/`--self-drc-tolerance`, plus `--no-self-drc`
and the arm's `--hull-met1-penalty` value (probes.md §3). No
`--occ`/`--max-iters`/`--preset`/`--wave-steer`/`--ripup-mode`
overrides anywhere.

| arm | flag value | meaning | designs × runs |
|---|---|---|---|
| `masked` | flag absent | today's posture — inertness control | gcd ×1, aes ×2, picorv32 ×1 (cmp vs committed artifact is the determinism evidence; committed DEFs were themselves double-emit verified) |
| `open` | `0` | met1 unmasked, zero surcharge — reproduces the predecessor's unmask arm | gcd ×2, aes ×2, picorv32 ×2 |
| `p8` | `8` | priced, surcharge 8/edge | all three ×2 |
| `p32` | `32` | priced, surcharge 32/edge | all three ×2 |
| `p128` | `128` | priced, surcharge 128/edge | all three ×2 |
| `p512` | `512` | **extension arm — conditional, see §4** | all three ×2, only if the §4 upward rule fires |
| `p4` | `4` | **extension arm — conditional, see §4** | all three ×2, only if the §4 downward rule fires |

Surcharge semantics (fixed): a flat additive `u32` added to
`edge_cost`'s `extra` for every **plane** edge on a priced layer
(met1) whose segment intersects a **foreign** cell hull — a hull
whose cell has no member pin of the routed net (`cover.get(&cell)
.is_none()`). One track pitch = one edge = one surcharge, so the
price is uniform per µm of hull-interior met1. Via edges, relaxed
vias, and access geometry are **not** surcharged (named
approximation, legs.md L1.3). `hard` iterations and `res_hist`
pricing are unaffected — the surcharge is a static structural term,
independent of occupancy state, and is memoized per attempt like
every other `edge_cost` term.

Magnitude rationale (fixed): plane `base` is 1–2 per edge; a
foreign-occupancy hit prices `OCC_PENALTY(8)+hist·8`. `p8` ≈ one
foreign hit (mild deterrent, expected ≈ `open`); `p32` ≈ four hits
(moderate); `p128` ≈ sixteen hits (near-last-resort). The anchors
`masked` (∞ effective) and `open` (0) bracket the sweep; `p512` is
the pre-registered upward bracket if `p128` has not saturated.

## 2. Metrics (fixed definitions)

Per arm DEF, per design:

| metric | source | definition |
|---|---|---|
| `unrouted` | emit log `unrouted=` **and** `met1_underuse_census.py --single-def --guide` `unrouted_count` | guided nets without committed geometry; the two sources must agree (integrity gate) |
| `routed` | emit log | guided nets with geometry |
| `wl_total_um` | census `wirelength_um_total` | Σ per-layer wirelength, DBU→µm |
| `met1_share` | census `met1_share` | met1 wire-µm / total |
| `met2plus_share` | census `met2plus_share` | (met2+met3+met4+met5) wire-µm / total — `LOW_PLUS_UPPER`, excludes li1/vias |
| `antenna_nets` | `grus-eda drc --json` → `antenna.violating_nets` | 50-rule subset run's sibling antenna check on the arm DEF |
| `findings_total` + per-rule | `grus-eda drc --json` → `rules[]` | the same run's `lef_expressible` subset |
| `route_ms`, `hull_masked` | emit log | runtime + masked-node census (arm-posture verification: met1 must contribute ~0 under every unmasked arm) |
| `def_sha256_16` | `shasum -a 256` | artifact identity |

Baseline anchors (fixed, verified this session — re-verified in
WP0 before arms):

- **picorv32**: `unrouted=1,814`, `met2plus_share=0.8910`,
  `antenna_nets=119`, subset `findings_total=4` composed of
  `met1.2`×3 + `met3.6`×1 (per-rule counts pinned by running
  `grus-eda drc --json` on the committed ours DEF in WP0 — expected
  exactly that composition; any other composition is a
  baseline-drift stop). Magic-side `PINNED_LEF_RESIDUALS`
  {li.3:19, met1.2:198, met3.6:5} remain the Phase-B goldens gate —
  the probe gate is its cheap predictor.
- **gcd**: `unrouted=70`, `findings_total=0` (all rules),
  `met2plus_share` recorded but ungated.
- **aes**: no committed posture — `masked` arm ×2 establishes the
  baseline; expected reproduction of the predecessor's
  unrouted=3,122 / WL=228,134 µm / met1 share=0.1056 (same code
  version). Any deviation is a finding, not noise — the router is
  deterministic.

## 3. Ship gate (fixed)

An arm **ships** iff **all** of the following hold:

**On picorv32** (the posture of record):

1. `unrouted ≤ 1,814` — the penalty must not cost routability.
2. `met2plus_share ≤ 0.8710` — a decrease of **≥ 2.0 pp** vs the
   0.8910 baseline (the spec's suggested minimum, fixed here).
3. `antenna_nets ≤ 119`.
4. `findings_total ≤ 4` **and** per-rule findings are a
   sub-multiset of the baseline composition — `met1.2 ≤ 3`,
   `met3.6 ≤ 1`, every other rule `0`. (New-rule or over-count
   findings fail even under total ≤ 4.)

**On gcd** (control):

5. `unrouted ≤ 70` **and** `findings_total = 0` — findings
   unchanged from baseline.

**On every emitted probe DEF**:

6. The leg's two runs produce `cmp`-identical DEFs.

`masked` and `open` arms are **controls, never ship candidates** —
`masked` is today's posture (no change to ship) and `open` is the
known-breaching unmask arm. Only the priced arms compete
(`p8`/`p32`/`p128` plus whichever §4 extension arms fire).

## 4. Verdict rule (fixed)

Let `G` = the largest picorv32 `met2plus_share` decrease (pp) across
the priced arms actually run.

- **`shipped`**: ≥1 priced arm passes all §3 clauses → Phase B.
  Tie-break among passing arms, in order: (a) lowest picorv32
  `unrouted`; (b) largest `met2plus_share` decrease; (c) smaller K;
  (d) lower gcd `unrouted`.
- **`penalty-insufficient`**: `G ≥ 2.0 pp` but no priced arm passes
  all §3 clauses — meaningful share movement exists and the gate
  still fails (record which clause(s) failed per arm; the spec's
  "unroutability still breached" phrasing is the expected case but
  any failed clause lands here).
- **`penalty-futile`**: `G < 2.0 pp` — no priced magnitude moves
  the share metric meaningfully, penalty or not.

**Extension arms** (each decided before its results are examined,
after the triggering arm's rows are complete):

- `p512` runs iff `p128` shows picorv32 `met2plus_share` decrease
  ≥ 2.0 pp **and** `unrouted > 1,814` — the response has not
  saturated and the breach persists, so one upward bracket is
  warranted.
- `p4` runs iff `p8` shows picorv32 `met2plus_share` decrease
  **< 2.0 pp** **and** `unrouted ≤ 1,814` — routability headroom
  exists but even the mildest magnitude already costs the share
  gain, so one downward bracket tests whether a weaker surcharge
  retains gain inside the gate. (If `p8` already breaches
  unrouted, weakening the penalty only approaches the known-bad
  `open` arm — no downward probe.)

Each extension arm that runs joins the §3 candidate set and the
§4 verdict rule. At most one extension arm per direction fires;
no further magnitudes are added post-hoc.

**Inertness gate (precondition for trusting any arm):** the
`masked` control must reproduce the committed/baseline artifacts —
gcd DEF `cmp`-equal to `gcd.drt.ours.routed.def`; picorv32 DEF
`cmp`-equal to the sha-verified sibling artifact
(`cc96fe38a035446d`); aes `unrouted`/`wl_total_um`/`met1_share`
equal to the §2 anchors. Any mismatch → stop, diagnose the patch's
off-state before reading arm numbers.

**Open-arm sanity (corroboration, not a gate):** picorv32 `open`
should reproduce the predecessor's unmask arm approximately
(unrouted ≈ 2,111, met1 share ≈ 0.175). A large deviation means the
new penalty site changed graph topology beyond the mask lift —
investigate before trusting priced arms; record the finding.

## 5. Invariants (fixed)

- li1 stays masked on every arm and in any shipped posture;
  `hull_host_open_layer` semantics for li1 unchanged.
- Flag-off (`masked`) routing must be **bit-identical** to today —
  the inertness gate above.
- The surcharge applies only to plane edges on priced layers;
  via/relax/access geometry inside foreign hulls stays
  legal-unpenalized (named approximation — if arm results suggest
  leakage matters, it is a follow-up, not a silent expansion).
- `cargo test --workspace --profile verify` + `cargo clippy
  --workspace --all-targets -- -D warnings` green on the patched
  tree at every commit boundary.
- No closed-run scale citations; OpenROAD BSD-3 readable-not-
  copied; OpenSTA untouched.
- If no priced arm ships: measurement-only landing — arm table +
  verdict in `docs/results.md`, `e6-drt.md` follow-up note, **no
  `crates/` src diff, no version bump, committed DEFs untouched**,
  working-tree patch reverted.
