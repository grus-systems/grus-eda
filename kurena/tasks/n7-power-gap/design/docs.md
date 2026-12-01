# n7-power-gap — Documentation plan (revision 2)

The estimator change is already documented in `docs/results.md`
2026-12-01. This revision adds one dated **review-follow-up** entry and
syncs the status/roadmap rows. No reference golden is regenerated; the
only test-code change is a bound tightening.

## `docs/results.md` — append at end of file

New section: `## 2026-12-01 — n7-power-gap: review follow-up`

### 1. `PICORV32_VGND_PIN_FLOOR_V` disposition

Record, in this order:

- **Lineage.** The named floor was earned on 2026-11-23 (`e8-e2e`):
  picorv32 VGND had 146/10,205 rows over the strict rule, worst 3.164 mV,
  so `PICORV32_VGND_PIN_FLOOR_V = 0.0032` was introduced as a named
  residual — not a silent widening.
- **Trigger for retirement.** After `n7-power-gap` the same diagnostic
  prints `over_strict=0` (the strict `max(5% |V_ref|, 1 mV)` bound passes
  on every row), so the floor absorbs nothing.
- **Change.** `PICORV32_VGND_PIN_FLOOR_V` and `pin_floor_v` are removed;
  picorv32 VGND uses the strict bound like every other map. This is a
  tightening.
- **Gate re-run.** Paste the four `test_irdrop_matches_reference` stats
  lines after the change (`over_strict=0`, `over_tol=0` on all four maps)
  and state that the ours CSVs are byte-identical because the solve did
  not change.
- **Version.** Workspace patch bump `0.17.2 → 0.17.3` in the same commit.

### 2. VCD-annotated gcd `report_power` re-measurement

Record the commands verbatim, then the outputs.

Precondition: `tests/designs/gcd/power/gcd.vcd` must exist (it is a
seeded worktree artifact). If it is absent, regenerate it with the
recipe already recorded in `docs/results.md` / `tests/designs/README.md`
before measuring — do not skip the run.

Ours (release build; debug is too slow for an 18 MB VCD):

```sh
cargo build --release -p grus-eda
PDK="${PDK_ROOT:-$HOME/.ciel}/sky130A"
target/release/grus-eda power \
  --lib "$PDK/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib" \
  --tlef "$PDK/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef" \
  --lef "$PDK/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef" \
  --def tests/designs/gcd/gcd.placed.def \
  --sdc tests/designs/gcd/gcd.sdc \
  --vcd tests/designs/gcd/power/gcd.vcd \
  --json /tmp/gcd.power.n7-review.json
```

Reference (LibreLane container; start Colima first if Docker is not
running):

```sh
mise exec docker-cli@latest colima@latest lima@latest -- colima start --memory 12 --cpu 8
docker run --rm -u "$(id -u):$(id -g)" \
  -v "$PWD:/work" -v "$HOME/.ciel:/pdk" -e PDK_ROOT=/pdk \
  ghcr.io/librelane/librelane:3.0.16 \
  openroad -exit /work/tests/designs/gcd/power/power_vcd_check.tcl
```

Record verbatim:

- OpenROAD: `Annotated 931 pin activities`, the STA-1453 warning, and the
  `report_power` group table.
- Ours: the `Power (...)` line, the `Sequential`/`Combinational`/`Clock`
  group lines, the `activity:` line (expect `annotated=268 clock=1`),
  the `power:` diagnostics line (expect `0 cyclic activity candidates
  unconverged at the sweep cap`), and the JSON
  `diagnostics.activity_origin_counts` / `cyclic_unconverged`.

Then state the three comparisons explicitly:

1. **ours vs OpenSTA `report_power`** — re-verify or correct the ~2 %
   group claim with the actual deltas.
2. **ours vs the recorded ours VCD table** (`docs/results.md` AP4/VCD
   entries) — expected bit-identical printed `%.6e` values. If any value
   moves, record the delta and investigate before claiming parity.
3. **phase-2 early-out** — `activity_origin_counts` must contain only
   `annotated`/`clock`; no `propagated`/`unknown`/`default` origins may
   appear, and `cyclic_unconverged` must be 0. Every gcd net resolves
   before `propagate`, so `is_candidate` is empty and
   `cyclic_fixed_point` exits at `!leftover.any`. If the run shows any
   other origin, the expectation failed: record what actually happened.

### 3. picorv32 cyclic-iteration runtime + follow-up

- Restate the measured cost already in the 2026-12-01 entry: 512 sweeps ×
  ~6.6k candidates, ~23 s standalone debug `grus-eda power`; the
  decomposition diagnostic measured 41.5 s for gcd+picorv32.
- State that this is acceptable for the ticket because correctness gates
  are green and microbenchmarks are unaffected, and that it is documented
  here as required by review.
- Name the follow-up: worklist/early-exit iteration (evaluate only
  candidates whose inputs changed, with a per-candidate budget) under
  N8/performance. Do not schedule or implement it in this ticket.

## `docs/status.md`

- **N7 row** — keep the named residuals; add/keep the sentence that the
  remaining `−17.4 %` picorv32 `inst_feed_total_w` term is the cyclic
  fixed-point overshoot (`cyclic_unconverged=5922` at the 512-sweep cap;
  iterates rise with sweeps) and that sweep-cap iteration is a named
  performance follow-up (512 sweeps × ~6.6k candidates ≈ 23 s debug on
  picorv32).
- **E8 row** — remove the named-floor wording; state that the strict
  `max(5%, 1 mV)` per-pin bound now passes on both rails after the N7
  fix, and that the 3.2 mV picorv32 VGND floor was retired as earned.
- **`Last updated`** — update to 2026-12-01 `v0.17.3` with a one-line
  summary of this follow-up (floor retirement + VCD re-measurement +
  runtime follow-up named).
- **Remaining Follow-ups** — add the N7 cyclic-iteration performance item
  (worklist/early-exit) if it is not already covered by the Performance
  item; keep it clearly a candidate, not committed work.

## `docs/roadmap.md`

- **Item 3 progress note (2026-12-01)** — append the follow-up results:
  VGND floor retired (strict bound passes), VCD-annotated gcd
  re-measured (bit-identical / ~2 % re-verified — use the actual result),
  cyclic-iteration runtime documented with a named follow-up.
- **N8 candidate list** — add `perf-activity-cyclic` with the measured
  cost (512 sweeps × ~6.6k candidates ≈ 23 s debug picorv32) and the
  intended direction (worklist/early-exit iteration).

## `tests/designs/README.md`

No change. `mbs` is already documented; the follow-up adds no fixture.

## Commit hygiene

- One logical commit for the follow-up is acceptable (test bound +
  measurements + docs + version bump), or split as `test:`/`docs:` if the
  implementer prefers; either way the version bump rides with the gate
  change.
- Do not regenerate `*.reference.json`, `inst_power.components.tsv`, or
  the ours CSVs — nothing in the solve path moved.
- `tests/designs/gcd/power/gcd.vcd` is an input artifact; it stays
  untracked/ignored and is not committed.
