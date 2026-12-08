# steps — implementation order

One commit per logical unit (repo rule: commit as soon as a unit is
complete and green). Fixture/docs-only expectation — no version
bump.

## 1. Instrumented build (ephemeral)

1. Tree state: `git status` clean; `git log --oneline -3` sanity.
   `picorv32.placed.def` present (it is, gitignored — regenerate via
   `tests/designs/picorv32/generate_ref.sh` only if missing; ~8 min,
   needs Colima).
2. Base patch: if `/tmp/n7-model-instr.patch` exists,
   `git apply --check` it against `crates/grus-eda-core/src/activity.rs`;
   else reconstruct the `GRUS_MODEL_DUMP` subset per
   `n7-model-semantics/design/phase-a.md` §1. Then add the §1.2
   extensions (`topo_level`, `rho` census columns; `nets.tsv`
   writer). Save the result as `/tmp/n7ag-instr.patch`.
   `cargo build -p grus-eda` (debug).
3. **Output-invariance proof** (`sampling.md` §1.4): unpatched vs
   patched `power --json` `cmp` on picorv32 **and** gcd. Any diff →
   the patch is not read-only; fix before proceeding.

## 2. Dump + consistency gate

4. Instrumented picorv32 run ×2 (`/tmp/n7ag-pico`, `/tmp/n7ag-pico2`)
   per `comparison.md` §1; `cmp` all four artifact pairs. Check the
   §1.3 gate numbers (`cyclic_unconverged=5922`, `still_moving=5922`,
   `giant_scc_size=6061`, `in_set=6538`). Mismatch → stop.

## 3. Sample + manifest (commit 1)

5. Write `tests/designs/picorv32/select_activity_pins.py`
   (stdlib-only; `--dump/--out/--ours` + `--check`).
6. Run it → review strata counts vs §2.2 targets (record actuals +
   any fallbacks in the manifest footer). Sanity-read ~5 rows
   against the census by hand.
7. Commit `select_activity_pins.py` + `pico_act_pins.tsv` together
   (`test:` or `chore:` — fixtures, no crates/).

## 4. Probe + golden (commit 2)

8. Write `pico_act_probe_pins.tcl` + `generate_activity_ref.sh`
   (`probe.md`).
9. Colima up; run `bash tests/designs/picorv32/generate_activity_ref.sh`
   → golden JSON + determinism `cmp` inside the script. Inspect the
   golden: 48 pins, zero anomalies, spot-check 3 `ACT` rows against
   the raw probe log.
10. Update `tests/designs/README.md` picorv32 bullet with the
    regeneration command. Commit probe + script + golden + README.

## 5. Ours record + comparison (commit 3)

11. `select_activity_pins.py` already emitted
    `picorv32.activity.ours.tsv` in step 6 — regenerate it against
    `/tmp/n7ag-pico` if the manifest changed; `--check` clean.
12. Join golden ↔ ours TSV; compute §4 aggregates; write the
    `docs/results.md` entry (`comparison.md` §7 contents).
13. Commit `picorv32.activity.ours.tsv` + `docs/results.md`.

## 6. Status + revert + gates (commit 4)

14. `docs/status.md` N7 row: golden + headline + named next ticket.
15. Revert the patch: `git apply -R /tmp/n7ag-instr.patch` (or
    `git checkout -- crates/…/activity.rs`); `git status --short`
    must show **no `crates/` changes**.
16. `cargo test --workspace --profile verify` green;
    `cargo clippy --workspace --all-targets -- -D warnings` clean.
17. Commit docs/status (+ any leftover design-doc touch-ups).

## Files

- `kurena/tasks/n7-activity-golden/design/` — this document set.
- `tests/designs/picorv32/select_activity_pins.py` — new.
- `tests/designs/picorv32/pico_act_pins.tsv` — new.
- `tests/designs/picorv32/pico_act_probe_pins.tcl` — new.
- `tests/designs/picorv32/generate_activity_ref.sh` — new.
- `tests/designs/picorv32/picorv32.activity.reference.json` — new.
- `tests/designs/picorv32/picorv32.activity.ours.tsv` — new.
- `tests/designs/README.md` — edited.
- `docs/results.md`, `docs/status.md` — edited.
- `crates/grus-eda-core/src/activity.rs` — ephemeral only, reverted.
- `Cargo.toml`, `Cargo.lock` — untouched.
