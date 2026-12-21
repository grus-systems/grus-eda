# cts-latency-preserve: recover insertion-latency advantage without giving up the jpeg slope win

The merged `cts-drive-strength` change (v0.18.27) improved jpeg arrival
stdev -20% and slope -42%, but at a measured cost: insertion latency
moved toward the reference — jpeg lat_min 0.989 -> 1.010 ns (gap
224 -> 204 ps) and picorv32 0.725 -> 0.750 ns (gap 33 -> 7 ps, nearly
closed). The cost mechanism is structural: stronger buffers have larger
input capacitance, loading their drivers. This ticket investigates and
implements a refinement that keeps the jpeg variance win while
recovering the latency advantage, or measures and documents why the
tradeoff is intrinsic. Production change only if the measurement
supports it.

Public baseline facts (all committed):

- `docs/results/2026-12.md` entry 2026-12-21 (cts-drive-strength):
  the severity-gate thresholds (leaf 0.01 ps, trunk 0.15 ps) sit below
  the minimum observed severity on all committed designs, so the gate
  NEVER discriminates — every leaf group everywhere upgrades to
  clkbuf_16-class drive, including picorv32's short wires where the
  slope mechanism is inert (`cts_variance_probe_census.json`:
  picorv32 slopes ~0 both engines). We pay latency where we buy
  nothing.
- jpeg leaf tau distribution (0.018-0.307 ps, p50 0.038) overlaps
  picorv32 L0 (0.021-0.084) substantially — a single severity
  threshold cannot cleanly separate the two designs' leaf segments.
  Any successful refinement must find separation in some other
  dimension (absolute wire length, fanout-independent RC, level-aware
  scaling) or accept design-dependent behavior honestly.
- The mixed-strength failure mode is measured: splitting a level
  into strong/weak mixes creates within-level imbalance, dummy
  over-insertion, and stdev regression WORSE than baseline. Uniformity
  within a level is a hard constraint.

## Pre-registered questions

1. Latency decomposition: how much of the +21/+25 ps latency increase
   is trunk-level input-cap loading versus leaf-level? (The latency
   path is root->trunk->leaf; strong leaf buffers load trunk outputs,
   strong trunk buffers load the level above.)
2. Does a higher leaf severity threshold exist that excludes most
   picorv32 leaf segments while keeping most jpeg ones — and if the
   distributions forbid it, does an absolute-wirelength gate
   (um rather than tau) separate them?
3. If leaf strength must stay uniform per level: what is the
   latency cost of leaf-only-strong versus trunk-only-strong versus
   both? Is the jpeg stdev win coming mostly from one of them?
4. Net assessment per configuration measured: stdev/slope/latency/
   inserted-count surfaces on both jpeg and picorv32 — is there a
   configuration dominating the merged baseline?

## Direction

Measurement-first: answer questions 1-3 with targeted experiments
(scratch-build threshold/configuration variants measured on the
committed probe harnesses, exactly the iteration pattern the previous
ticket used and documented). Implement a production change only if a
dominating configuration is found; otherwise document the intrinsic
tradeoff in docs/e5-cts.md and close as a negative result with the
evidence committed.

## Non-goals

- No tree-depth/topology construction changes.
- No probe harness or committed census edits.
- No regression-floor loosening beyond what v0.18.27 already
  committed, unless the new measured behavior strictly requires it
  and the justification is documented per the named-residual rule.

## Files

- `crates/grus-eda-core/src/cts/tree.rs` (if a production change
  emerges)
- `docs/e5-cts.md` (either the refined rule or the intrinsic-tradeoff
  record)
- `docs/results/` monthly shard (experiment table either way)
