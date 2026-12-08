# comparison — ours-side dump, join, metrics, and the pre-registered reading

## 1. Ours-side dump

Run on this worktree, debug build, sequential, `GRUS_PHASE_TIMING=1`
for the record:

```sh
PDK=$HOME/.ciel/sky130A
ARGS="--lib $PDK/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib \
      --tlef $PDK/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef \
      --lef $PDK/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef \
      --def tests/designs/picorv32/picorv32.placed.def \
      --sdc tests/designs/picorv32/picorv32.sdc"
GRUS_MODEL_DUMP=/tmp/n7ag-pico GRUS_PHASE_TIMING=1 \
  ./target/debug/grus-eda power $ARGS \
  --json /tmp/n7ag-pico.json > /tmp/n7ag-pico.log 2>&1
# determinism: second process, different dump prefix
GRUS_MODEL_DUMP=/tmp/n7ag-pico2 \
  ./target/debug/grus-eda power $ARGS \
  --json /tmp/n7ag-pico2.json > /dev/null 2>&1
cmp /tmp/n7ag-pico.json /tmp/n7ag-pico2.json   # must be clean
cmp /tmp/n7ag-pico.census.tsv /tmp/n7ag-pico2.census.tsv
cmp /tmp/n7ag-pico.nets.tsv   /tmp/n7ag-pico2.nets.tsv
cmp /tmp/n7ag-pico.summary.txt /tmp/n7ag-pico2.summary.txt
```

`window_s = 1.0` (no VCD/SAIF), so `eff_toggles_rate` is the
density in transitions/s — the same unit OpenSTA's `density`
reports, and `prob_one` ↔ `P(1)` directly.

Then:

```sh
python3 tests/designs/picorv32/select_activity_pins.py \
  --dump /tmp/n7ag-pico \
  --out tests/designs/picorv32/pico_act_pins.tsv \
  --ours tests/designs/picorv32/picorv32.activity.ours.tsv
```

(the script also has a `--check` mode that re-derives the manifest
from the dump and `cmp`s it against the committed file — the
reproducibility proof; run it and record the result).

## 2. Ours-side record — `picorv32.activity.ours.tsv` (committed)

One row per manifest pin, produced by the selection script's join
(manifest `net` → `nets.tsv` row):

```
pin	net_name	kind	stratum	still_moving	rho	topo_level	prob_one	density	origin
```

`prob_one` prints `none` when `None` (cannot occur for propagated
candidates — a `none` here is itself a finding). `density` =
`eff_toggles_rate`. Committing this file follows the
`picorv32.cts.ours.report.json` / `picorv32.irdrop.summary.ours.json`
precedent: ours-side artifacts are committed records; its
regeneration path (ephemeral patch) is documented, and the values
are shipped-code outputs — the patch only reads state (§1.4 of
`sampling.md` proves `cmp`-identity).

## 3. Join and per-pin metrics

Join key: manifest `pin` == golden `activity` key == ours TSV `pin`
— all `{inst}/{pin}` strings, 1:1:1 asserted by the join step (a
short Python join whose command is recorded verbatim in
`docs/results.md`; a missing/extra key on any side is a loud
failure, never silently dropped).

Per pin `p`:

- `r_d = ours_density / sta_density` — guard `sta_density == 0`
  (record `inf`/`nan` literally and flag the row; OpenSTA prints
  `0.0` for constant/undriven activity — none expected in-sample);
- `ΔP = ours_prob − sta_prob`, `r_P = ours_prob / sta_prob` (same
  zero-guard);
- `src` = OpenSTA `source` label vs ours `origin` — recorded
  verbatim, **informational only** (per-pin source labels are a
  known per-pin-vs-per-net residual — `power.rs` mbs test comment;
  density/P(1) are the compared quantities, established net-uniform
  by the 56-pin mbs golden).

## 4. Aggregate metrics (fixed before looking at data)

Per stratum and per in/out-SCC group:

- `n`, median and mean of `log10(r_d)` (robust to the small-density
  pins where ratios explode — report both, judge on median);
- share of pins with `r_d > 1.5` or `r_d < 0.67` (the "diverged"
  band — 50 % either direction);
- median `|ΔP|` and share with `|ΔP| > 0.05`.

Groups: **in-SCC** = strata `sm_comb_rho_pos`, `sm_comb_rho_zero`,
`sm_seq`, `cv_scc` (all giant-SCC); **out-of-SCC** =
`ctrl_outside`. (Amended with `sampling.md` §2.1: `ctrl_outside` is
all propagated cell-driven nets outside the giant SCC — the 477
non-giant in_set candidates in small SCCs of size 1–4 plus the one
acyclic propagated net — because picorv32 has no acyclic propagated
population to sample. The stratum mixes still-moving and converged
rows; both are recorded per-pin so the still-moving contrast (H3)
remains readable inside the group.)

## 5. Pre-registered reading rubric

The ticket's question: does the ours-vs-OpenSTA per-pin divergence
pattern match the **reconvergent double-counting hypothesis** —
*ours ≫ OpenSTA concentrated on reconvergent cones, ~parity
elsewhere* (the local-marginal independence assumption erring where
fanin reconverges)? Three distinguishable outcomes:

- **H1 — reconvergent-localized**: `sm_comb_rho_pos` shows
  systematically larger `|log10 r_d|` (and/or `r_d > 1`) than
  `sm_comb_rho_zero`, while `cv_scc` and `ctrl_outside` sit near
  parity → the comb map's independence error is the carrier;
  next ticket = a bounded comb-map fix (candidate working name
  `n7-activity-reconvergent`).
- **H2 — uniform map bias**: all strata shift the same direction by
  similar magnitude → the carrier is a global semantic (clip,
  seeds, window), not reconvergence; next ticket re-scopes to the
  named global element.
- **H3 — unconverged-iterate artifact**: divergence tracks
  `still_moving` regardless of `rho` (still-moving strata diverge,
  converged + control at parity) → the overshoot is the 512-cap
  iterate, not the map; next ticket = iteration/fixed-point work
  (feeds `perf-activity-cyclic` lineage).

Mixed patterns are recorded as measured (e.g. "rho_pos and rho_zero
both diverge but rho_pos worse" — partial H1). The
`docs/results.md` entry must state which rubric branch the data
landed in, with the numbers; `docs/status.md` names the follow-up
ticket accordingly (working name `n7-activity-map-fix` if the
carrier stays unnamed, or the H-specific name above).

Bidirectional-error caveat (from the A-comb C2 probe): per-pin P
errors were bidirectional on 8 samples, so a *median*-level reading
is expected to be weak — the rubric therefore weighs the
still-moving vs converged/control contrast (H3 vs H1/H2) at least
as heavily as the rho_pos vs rho_zero contrast.

## 6. Committed-vs-ephemeral boundary

If implementation discovers the ours dump genuinely needs a
**committed** diagnostic knob in `crates/` (e.g. the census cannot
be produced ephemerally), the design-doc justification must state:
what the knob emits, why no existing surface suffices, and the
output-invariance proof (`power --json` + DEF `cmp`-clean with the
knob unset vs. a build without it). Expected: **not needed** — the
`GRUS_MODEL_DUMP` machinery already exists as a proven ephemeral
patch.

## 7. `docs/results.md` entry contents

Dated entry recording: patch provenance (`/tmp/n7ag-instr.patch`
hash, base = n7-model-semantics patch), the output-invariance `cmp`
results, the L0 consistency-gate numbers, dump determinism `cmp`s,
the probe's two container runs + `cmp`, the per-pin table (pin,
stratum, kind, ours_P, sta_P, ours_d, sta_d, r_d, ΔP — ~48 rows),
the stratum + in/out-SCC aggregate tables, the rubric branch landed
and why, any ERROR/divergent rows with root cause, runtimes (probe
wall, power wall, cyclic phase ms), and the named next ticket.
Failed/divergent legs are recorded, not dropped.

`docs/status.md` N7 row: append the golden's existence
(`picorv32.activity.reference.json`, N pins, date), the headline
finding (one clause), and the named next ticket.

## Files

- `kurena/tasks/n7-activity-golden/design/` — this document set.
- `tests/designs/picorv32/select_activity_pins.py` — `--check`
  mode lives here.
- `tests/designs/picorv32/picorv32.activity.ours.tsv` — committed.
- `docs/results.md` — comparison entry.
- `docs/status.md` — N7 row.
- `crates/` — ephemeral only, reverted.
