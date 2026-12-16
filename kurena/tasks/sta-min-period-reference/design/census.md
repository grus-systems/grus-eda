# sta-min-period-reference — census: hypothesis verdicts

Filled in **after** the committed `generate_ref.sh` run (2026-12-16).
Every verdict cites the committed `min_period.reference.json` —
scenario name (`<variant>/<sdc-stem>`), patch variant, pin, and the
measured `min_period_ns`/`period_ns`/`slack_ns` values. Exploratory
scratch results (`probe.md`) were expectations only; the committed
run agrees with them on every row, and where the goal text and the
probe disagreed the measured behavior is stated plainly.

## Verdict table

| # | hypothesis (from spec) | verdict | evidence |
|---|---|---|---|
| 1 | Scalar `rise_constraint` on a `minimum_period` arc produces a check row and takes precedence over a contradictory pin-level `min_period` | confirmed | `main/viol_unc` `u_ff/CLK` `min_period_ns` = 0.900000 (rise arc `0.900@D`) vs the larger attr 1.000 and sibling arc 0.950; arc precedence therefore excludes a max(attr, arc) composition rule; `arcs/viol_unc` `u_ff/CLK` = 0.900000 and `u_lt/GATE_N` = 2.900000 with **no** attributes anywhere — arcs alone produce rows |
| 2 | Duplicate conditional (`when`) rise arcs on the same clock pin collapse to the later arc in library order | **refuted as stated** | `main/viol_unc` `u_lt/GATE_N` = 2.900000 — arcs in library order are 2.950`@!D`, 2.900`@D`, 2.850`@!D`; the later arc (2.850) lost. `u_ff/CLK` = 0.900000 (0.950`@!D` then 0.900`@D`) is consistent with both "later arc" and the measured rule. Measured rule below. |
| 3 | Pin-level `min_period` produces a check row when no usable rise timing arc is present (negative-edge gf180 form) | confirmed | `main/viol_unc` and `both/viol_unc` `u_dfr/CLK_N` `min_period_ns` = 1.100000 = the attr value, despite two fall-only arcs (1.300/1.500); `noattr`/`arcs` `u_dfr` row absence shows the attr is what creates the row here |
| 4 | Scalar `fall_constraint`-only `minimum_period` arcs do not produce a row when the pin-level attribute is absent | confirmed | `noattr/viol_unc`, `noattr/viol_nounc`, `noattr/viol_prop`, `arcs/viol_*` — the full `-violators` row set contains only `u_ff/CLK` and `u_lt/GATE_N`; `u_dfr/CLK_N` is absent in all six runs |
| 5 | If one arc carries both rise and fall scalar tables, the rise table is reflected | confirmed | `both/viol_unc` `u_ff/CLK` `min_period_ns` = 0.900000 = rise table, vs the smaller fall table 0.800 and larger attr 1.000 — rise wins, and fall-first, attr-first, min-table, and max-composition rules all produce different values |
| 6a | Reported actual is the clock period; clock uncertainty does not change it | confirmed | `main/viol_unc` ≡ `main/viol_nounc` row-for-row (all fields identical, `period_ns` = 0.600000 both); same for `noattr`/`both`/`arcs` |
| 6b | Propagated clock-network delay does not change the reported actual | confirmed | `*/viol_prop` rows identical to `*/viol_unc` (`period_ns` = 0.600000) although `viol_prop.sdc` sets `set_propagated_clock` and the clock path goes through real `clkbuf_2` cell delay |
| 6c | Slack = `actual − required` | confirmed | every row in all 16 runs: `slack_ns` == `period_ns − min_period_ns` at `-digits 6` precision (e.g. `main/viol_unc` `u_ff/CLK`: −0.300000 = 0.600000 − 0.900000; `main/ideal` worst_row: +2.100000 = 5.000000 − 2.900000) |

## Measured duplicate-arc rule

The committed rows support the probe's refined rule, **not** the
goal text's "later arc in library order":

- Partition the `minimum_period` arcs on a pin by their `when`
  expression text, preserving library order; take the **first** arc
  of each group.
- The value comes from the **last `when`-group in library order**
  (group order = order of first appearance).

Evidence: `u_lt/GATE_N` arcs 2.950`@!D`, 2.900`@D`, 2.850`@!D` →
groups `!D` = {2.950, 2.850}, `D` = {2.900}; last group `D` →
2.900000 reported — the middle arc in file order wins, breaking
first/last/min/max rules. `u_ff/CLK` 0.950`@!D`, 0.900`@D` → last
group `D` → 0.900000. Unconditional duplicates were measured in the
scratch probe only (variant M: first arc wins); the committed
fixture has no unconditional-duplicate lane — recorded as a probe
observation, not committed evidence.

## Visibility limitation record

The JSON `visibility` field states it verbatim:
`report_check_types -min_period -violators` prints only VIOLATED
rows; the no-flag form prints only the worst-slack row. MET rows
are not enumerable; nonviolating runs record `worst_row` only.

Consequence in the golden: all four `ideal` runs have `"rows": []`
and a `worst_row` of `u_lt/GATE_N` (slack +2.100000, status MET) —
the only MET row visible. The `viol_*` runs carry the full row set
because every synthetic required (min 0.900) exceeds the 0.6
period, so every produced row is VIOLATED.

## Reproduction check

Rerun of the exact committed `generate_ref.sh` inside the pinned
image on 2026-12-16:

- `bash tests/designs/sta_edge/min_period/generate_ref.sh` —
  exit 0, ~5 s wall for 4 library patches + 16 `openroad`
  runs; `min_period.reference.json` (10,562 B) byte-for-byte
  identical across runs (MD5 `eb9f079731fea235bc1e77698974c88e`
  both times).
- `git diff --exit-code -- tests/designs/sta_edge/min_period/`
  clean and `git status --porcelain --
  tests/designs/sta_edge/min_period/` empty after regeneration —
  the same check CI's `sta_edge/*/generate_ref.sh` loop performs.
- Patcher negative check: a stub lib without the target cells exits
  1 with `patch_min_period: cell ("sky130_fd_sc_hd__dfrtn_1") not
  found`.

## Row counts

Per run (`rows` entries; `worst_row` present in all 16):

| run group | viol_unc | viol_nounc | viol_prop | ideal |
|---|---|---|---|---|
| `main` | 3 | 3 | 3 | 0 |
| `noattr` | 2 | 2 | 2 | 0 |
| `both` | 3 | 3 | 3 | 0 |
| `arcs` | 2 | 2 | 2 | 0 |

Total: 30 `rows` entries + 16 `worst_row` objects across the 16
runs. Row pins are always a subset of `u_ff/CLK`, `u_dfr/CLK_N`,
`u_lt/GATE_N`; `u_dfr/CLK_N` appears only in `main`/`both` (attr
present).

## Fixture values

Synthetic values are documented in the fixture README
(`tests/designs/sta_edge/min_period/README.md`), the single source
of truth: `main` attrs 1.000/1.100/2.000 with rise arcs
0.950(!D)/0.900(D), fall arcs 1.300(D)/1.500(!D), and the 3-arc
2.950/2.900/2.850(!D,!D) discriminator on `dlxtn_1`; `noattr`
removes only the `dfrtn_1` attr; `both` replaces `dfxtp_1`'s arcs
with one rise-0.900/fall-0.800 arc; `arcs` removes all attrs.

## What was not run

- No grus-eda STA evaluation of `minimum_period` (production ticket
  owns that).
- No gf180mcuD recheck against any implementation; no multi-PDK.
- No `when` logic-state evaluation, `sdf_cond`, non-scalar
  constraint tables, generated clocks, or multi-clock min-period —
  all spec-deferred.
- No production Rust changes; `crates/`, `Cargo.toml`,
  `Cargo.lock` untouched.
- Patched-lib content is never committed; scratch libs/reports live
  in `mktemp` dirs removed by the script's `trap`.
- No README/`docs/status.md`/`docs/e3-sta.md` support claim —
  reference evidence only.
- Verify lanes run: `test-workspace` (768 passed, 22 ignored, 0
  failed — baseline before fixture files; no Rust changed since)
  and `clippy` (`-D warnings`, clean).
