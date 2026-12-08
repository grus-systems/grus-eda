# sampling — instrumentation extension and the pin-selection rule

This file fixes two things: (1) the ephemeral instrumentation the
sample and the ours-side dump are built on, and (2) the deterministic
selection rule that produces `pico_act_pins.tsv`.

## 1. Ephemeral instrumentation (`GRUS_MODEL_DUMP` extension)

### 1.1 Base

Start from the `n7-model-semantics` patch spec
(`kurena/tasks/n7-model-semantics/design/phase-a.md` §1) — the same
`GRUS_*` knobs are **not** needed here; only the dump machinery is.
Concretely the patch must provide, all gated on
`GRUS_MODEL_DUMP=<prefix>` (unset ⇒ bit-identical behavior):

- `<prefix>.census.tsv` — one row per `in_set` candidate (existing
  schema: `net, kind, scc_id, scc_size, still_moving,
  reads_unknown_kahn, reads_unknown_cyclic, clip_bound_evals,
  final_prob_one, final_eff_toggles_rate`).
- `<prefix>.summary.txt` — the scalar block incl. `giant_scc_id`,
  `giant_scc_size`, `still_moving`, `cyclic_unconverged`,
  `sweeps_run`.

If `/tmp/n7-model-instr.patch` exists and `git apply --check` passes
against this worktree's `activity.rs`, re-apply it as the base (the
patch carries knobs this ticket does not use — harmless, all default
to shipped). Otherwise reconstruct the dump subset from the phase-a
spec. Save the final patch as `/tmp/n7ag-instr.patch`.

### 1.2 Required extensions (the delta over the base patch)

Three read-only additions; none may alter `nets[]` or any estimate:

1. **`topo_level` column in `census.tsv`.** Definition reused
   verbatim from `n7-cyclic-convergence/design/phase-a.md` §1.2:
   longest-path depth in the comb→comb subgraph restricted to
   `in_set` (level 0 = no in-set comb deps), computed in one pass
   over the sweep `order` (already topo-sorted). Seq copies and comb
   stragglers get the `u32::MAX` sentinel. Emit as an integer column
   (`4294967295` for the sentinel — TSV has no `u32::MAX` literal).
2. **`rho` column in `census.tsv`.** The C1 reconvergent-input-pair
   count `ρ(n) = #{(i,j) : anc(d_i) ∩ anc(d_j) ≠ ∅}` over in-set
   comb inputs, for **every** in_set comb candidate — not only under
   `GRUS_MODEL_COMB`. Reuse the C1 ancestor-bitset machinery from
   the base patch's comb probe (compute unconditionally when
   `GRUS_MODEL_DUMP` is set; it is a few MB and milliseconds on
   picorv32). Seq rows emit `-`.
3. **`<prefix>.nets.tsv` — full per-net dump**, written once at the
   end of `resolve_activity` (after the post-pass `Unknown` fill, so
   origins and values are final — this is the state `estimate_power`
   consumes). One row per net:
   `net, net_name, driver_pin, driver_kind, origin, prob_one,
   eff_toggles_rate`.
   - `net_name`: `design.strings.resolve(design.net_names[n])` —
     the **unescaped** DEF name (our reader unescapes; see
     `readers/def.rs` `unescape_def_name`).
   - `driver_pin`: `{cell_name}/{pin_name}` via
     `design.net_driver(net)` → `pin_cells` → `cell_names` +
     `pin_names` — the same `inst/pin` key `power.rs` builds for
     its pin→net maps. Bare port name for an io-pin driver, `-`
     for undriven nets.
   - `driver_kind`: `seq` when `seq_funcs[n].is_some()`, `comb`
     when `comb_funcs[n].is_some()`, else `other` — the producer
     classification the control split needs, computed where the
     function tables are already in scope (`resolve_activity`).
   - `origin`: `origin.label()` (`propagated`, `unknown`, `input`,
     …) — the ours-side analogue of OpenSTA's `source`.
   - `prob_one`: `Some(p)` → `{p:.6e}`, `None` → `none`.
   - `eff_toggles_rate`: `eff_toggles / window_s` — transitions/s,
     directly comparable to OpenSTA's `density`.

   `census.tsv` keeps `NetId` keys; `nets.tsv` supplies the
   `NetId → {net_name, driver_pin, origin}` join the selection
   script needs for both candidate and control rows. (Plumbing —
   passing `design`/name tables down to the census writer vs.
   writing `nets.tsv` at `resolve_activity` level — is the
   implementer's choice; the emitted schemas above are fixed.)

### 1.3 Consistency gate (before any sample is trusted)

Run the instrumented binary on picorv32 and require the L0 numbers
from `n7-model-semantics` (`docs/results.md` 2026-12-08):

- `cyclic_unconverged = 5922`, `still_moving = 5922`;
- `giant_scc_size = 6061` (`giant_scc_comb = 4627`,
  `giant_scc_seq = 1434`);
- `in_set_candidates = 6538`.

A mismatch means tree drift or an instrumentation bug — **stop**,
root-cause, do not select on corrupt data.

### 1.4 Output-invariance proof (required)

The patch is read-only by construction; prove it: build the
unpatched binary (`git stash` the patch or a second worktree) and
run `grus-eda power --json` on **both** picorv32 and gcd; run the
patched binary with all `GRUS_*` unset on both; every pair must be
`cmp`-clean. Record the four comparisons in `docs/results.md`. This
is the ephemeral analogue of the acceptance clause's
output-invariance requirement — no committed knob exists to justify.

## 2. The selection rule

Executed by `tests/designs/picorv32/select_activity_pins.py`
(stdlib-only Python 3, deterministic — sorted iteration everywhere,
no PRNG, no wall-clock input). Inputs: `<prefix>.census.tsv`,
`<prefix>.summary.txt`, `<prefix>.nets.tsv`. Outputs:
`pico_act_pins.tsv` (the committed manifest) and
`picorv32.activity.ours.tsv` (the ours-side record — see
`comparison.md`).

### 2.1 Pools

- **Giant SCC**: `scc_id == giant_scc_id` from `summary.txt`
  (recomputed per run — never hardcode `64`).
- **in_set candidates**: rows of `census.tsv`.
- **Control pool**: nets in `nets.tsv` with `origin == propagated`
  **and** `driver_kind ∈ {comb, seq}` **and** a `/`-containing
  `driver_pin` (cell-driven — excludes io-driven and undriven nets)
  **and outside the giant SCC** — i.e. `scc_id != giant_scc_id` for
  census members, or absent from `census.tsv` entirely (the
  acyclic/Kahn-resolved nets). These are the "~parity elsewhere"
  control for the reconvergent hypothesis.

  *Amended 2026-12-08 (implementation):* the original definition
  required `origin == propagated` **and not** an `in_set` candidate.
  Measured on this worktree's dump: picorv32 has exactly **one**
  propagated non-candidate net (`_04923_/Y`, net 1550) — the entire
  cell-driven activity graph is cyclic (6,539 propagated = 6,538
  in_set candidates + 1). A 1-pin control cannot carry the
  in-SCC vs out-of-SCC aggregate the comparison needs, so the pool
  was widened to all propagated cell-driven nets outside the giant
  SCC: the 477 non-giant in_set candidates (small SCCs of size
  1–4, still cyclic-iterated — still-moving and converged both
  represented) plus the single acyclic net. The stratum keeps its
  name `ctrl_outside` (outside the *giant* SCC) and its manifest
  rows carry the census `still_moving`/`rho`/`topo_level`/`scc_size`
  fields where the net is a candidate, `-` for the acyclic row.

### 2.2 Strata (48 pins target)

| stratum | pool | kind split | target |
|---|---|---|---|
| `sm_comb_rho_pos` | giant-SCC, `kind=comb`, `still_moving=1`, `rho>0` | — | 12 |
| `sm_comb_rho_zero` | giant-SCC, `kind=comb`, `still_moving=1`, `rho=0` | — | 12 |
| `sm_seq` | giant-SCC, `kind=seq`, `still_moving=1` | — | 8 |
| `cv_scc` | giant-SCC, `still_moving=0` (converged candidates) | 4 comb + 4 seq | 8 |
| `ctrl_outside` | control pool (§2.1) | 4 comb-driven + 4 seq-driven | 8 |

"comb-driven"/"seq-driven" for the control = `driver_kind` from
`nets.tsv` (`comb` vs `seq`; `other` rows are excluded from the
control pool — they are io-driven or unresolvable-function nets,
not activity-propagation products).

### 2.3 Within-stratum pick (deterministic)

1. **Name-safety filter** (all strata): drop rows whose
   `driver_pin` contains any of `\`, space, `;`, `(`, `)`, `#`,
   `[`, `]` — the DEF-escape/Tcl-metachar set. Expected ~0 drops on
   picorv32 (instance names are `_NNNNN_`/`PHY_EDGE_*`); the count
   is printed and recorded.
2. **Sort key**:
   - comb strata: `(topo_level, net)` ascending — spreads picks
     across the comb-topo levels;
   - `sm_seq` / seq half of `cv_scc`: `(net)` ascending — seq
     candidates carry `u32::MAX` topo level by convention; NetId
     order is the sweep-order tail and is deterministic;
   - `ctrl_outside`: `(net)` ascending within each kind half.
3. **Quantile pick**: with `n` pool rows sorted and target `k`,
   select indices `floor(j·n/k)` for `j = 0..k-1` — evenly spaced
   quantiles, no RNG. If `n < k`, take all `n` and record the
   shortfall in the manifest footer comment.
4. **Fallbacks** (each recorded in the manifest as a `#` comment):
   - a giant-SCC stratum short of target fills from the same stratum
     **outside** the giant SCC (still `in_set` for candidate
     strata); `ctrl_outside` has no SCC notion — shortfall just
     shrinks the stratum;
   - `cv_scc`/`ctrl_outside` kind halves that cannot reach 4 take
     what exists; the other half may exceed 4 up to the stratum
     total (documented, not silent).

### 2.4 Manifest format — `pico_act_pins.tsv` (committed)

Header row then one row per pin, tab-separated, sorted by
`(stratum, pin)`:

```
pin	net	net_name	kind	stratum	still_moving	rho	topo_level	scc_size
```

- `pin` — `{inst}/{pin}` — column 1 is the probe's only input.
- `net` — `NetId` (regeneration-scoped; informational).
- `net_name` — unescaped DEF net name.
- `kind` — `comb|seq` for every row (census `kind` for candidates,
  `driver_kind` for control rows — same vocabulary).
- `stratum` — the §2.2 label.
- `still_moving`, `rho`, `topo_level`, `scc_size` — census values;
  `-` for control rows and for the `u32::MAX` topo-level sentinel
  (seq/stragglers).

Footer `#` comments record: dump prefix, run date, per-stratum pool
sizes vs targets, name-filter drop count, fallback fills. The probe
script skips `#`/blank/header lines.

## 3. Reproducibility statement

The manifest is committed, so the golden is regenerable **without**
re-running the instrumented build: `generate_activity_ref.sh` +
`pico_act_pins.tsv` → golden. Re-deriving the *sample itself*
requires the ephemeral patch (§1) — the full chain (patch spec →
`power` run → `select_activity_pins.py`) is documented here and in
`docs/results.md`; `/tmp` artifacts are never committed inputs.
Salvaged `/tmp/n7-*` census files may be inspected for sanity but
the run that produces the committed manifest is performed fresh on
this worktree (the consistency gate §1.3 is the check).

## Files

- `kurena/tasks/n7-activity-golden/design/` — this document set.
- `tests/designs/picorv32/select_activity_pins.py` — new.
- `tests/designs/picorv32/pico_act_pins.tsv` — new, committed.
- `crates/grus-eda-core/src/activity.rs` — ephemeral patch only
  (§1.2), reverted before commit.
