# measurement — legs, goldens, and committed extracts

Measurement plan for `drt-wave-steer-default`. Deterministic counts
are exact; `route_ms`/wall carry the contended-host caveat
(`docs/results.md` precedent). Artifacts commit **per completed
leg** so a timeout loses at most the in-flight leg.

## 1. Leg inventory

| leg | command shape | est. wall | gate |
|---|---|---|---|
| M1 gcd default-path | `cargo test --release -p grus-eda-core --test drt test_maze_census test_unrouted_probe_gcd -- --nocapture` (one process — the `OnceLock` shares the steered route) | seconds–minutes (steered gcd `ms=3205` in `gcd.drt.closure-cost.cg.log`) | digest `0x9e55ce1b47630d34`, census 199/70, probe literals match §5 pins |
| M2 opt-out byte-identity | release `grus-eda drt` on `tests/designs/gcd/` inputs + `--no-wave-steer`, `cmp` output DEF vs committed `gcd.drt.ours.routed.def` | one gcd route | **byte-identical** — runs BEFORE M3 |
| M3 gcd golden regen | `tests/designs/generate_drt_ours.sh gcd` then `tests/designs/check_drt_ours.sh gcd` (LibreLane container) | route + Magic check | self-DRC tolerance 0 clean; `ours.reference.json` census joins |
| M4 picorv32 default-path (optional) | `cargo test --release -p grus-eda-core --test drt test_maze_census_picorv32 test_unrouted_probe_picorv32 -- --ignored --nocapture` (one process) | ~19 min route + ~2 min probe (CS leg measured `ms=1140737`) | digest `0x8d2f2d7cd8944174`, census 4,930/1,814 |
| M5 picorv32 golden regen (optional, only if M4 ran) | `generate_drt_ours.sh picorv32` + `check_drt_ours.sh picorv32` | ~19 min + Magic | `PINNED_LEF_RESIDUALS` re-pinned by name if the steered emit shifts `li.3`/`met1.2` counts |

Sequential, never concurrent. M4/M5 run only "if runtime allows"
(spec) — otherwise `docs/results.md` names the picorv32 golden as
the pre-flip OFF pin.

## 2. Ordering — load-bearing

```
M1 (default-path evidence)
M2 (opt-out byte-identity vs PRE-FLIP golden)   ← must precede M3
M3 (gcd golden regen → steered artifacts)
M4 → M5 (optional picorv32)
```

M2 compares against the committed `gcd.drt.ours.routed.def`, which
**is** the pre-flip OFF route (generated with no steer flags under
the old default). After M3 overwrites it, no pre-flip DEF remains —
the byte-identity claim would be unverifiable. If M2 fails, stop:
the opt-out does not reproduce OFF and the flip is wrong.

## 3. M2 detail — the opt-out leg

Command shape (release build, `tests/designs/gcd/` inputs — the
same argv `generate_drt_ours.sh` uses minus the flags it doesn't
pass):

```
target/release/grus-eda drt \
  --tlef <pdk>/sky130_fd_sc_hd/tlef/sky130_fd_sc_hd.tlef \
  --lef  <pdk>/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef \
  --def  tests/designs/gcd/gcd.placed.def \
  --guide tests/designs/gcd/gcd.guide \
  --out-def runs/.../gcd.drt.no-wave-steer.def \
  --no-wave-steer \
  --reference tests/designs/gcd/gcd.drt.reference.json \
  --self-drc-tolerance 0
```

(Exact argv mirrors `generate_drt_ours.sh` L90–96 — implementer
copies it verbatim and appends `--no-wave-steer`.)

Assertions:

- `cmp` output DEF vs `git show HEAD:tests/designs/gcd/gcd.drt.ours.routed.def`
  → identical. (`git show` pins the pre-flip bytes even if the
  working-tree golden is later regenerated.)
- stderr census line shows the OFF census (the pre-flip values —
  not the steered 199 routed / 70 unrouted) — the log extract
  proves which route ran.
- Repeat with `--no-wave-steer --steer-surcharge absolute` →
  identical again (`steer_surcharge` is dead config without
  `wave_steer`; the inertness pins cover this in-suite, the leg
  documents it end-to-end). Optional — cheap.

Extract: filtered log → `tests/designs/gcd/gcd.drt.wave-steer-default.off.log`
(committed; `runs/` stays gitignored).

## 4. M1 detail — gcd default-path extract

`test_maze_census` + `test_unrouted_probe_gcd` in one release
invocation share `GCD_LEG` (steered). `--nocapture` captures the
census + probe prints. Filtered extract →
`tests/designs/gcd/gcd.drt.wave-steer-default.smoke.log`.

Must contain: `digest=0x9e55ce1b47630d34`, `routed=199`,
`unrouted=70`, the steered probe crosstab cells — the same numbers
the re-pinned literals assert, so the committed log and the suite
pin agree by construction.

## 5. M3 detail — gcd golden regen

1. `tests/designs/generate_drt_ours.sh gcd` — release CLI, no steer
   flags ⇒ steered route; `--self-drc-tolerance 0` must pass (gcd's
   tolerance is 0). **Derisk first**: if the steered emit produces
   self-DRC findings, STOP — that is a steer-induced geometry
   regression to investigate, not a tolerance to raise. Writes
   `gcd.drt.ours.routed.def` + `runs/drt-ours/gcd.drt.ours.log`.
2. `tests/designs/check_drt_ours.sh gcd` (LibreLane container —
   Colima per AGENTS §2) — regenerates `gcd.drt.ours.reference.json`
   with the steered census (`ours_router.routed/unrouted` = the
   steered sets) and re-runs the Magic taxonomy join.
3. Commit both goldens + filtered extract
   `tests/designs/gcd/gcd.drt.wave-steer-default.golden.log`.

Suite follow-through: `test_e2e_ours_def_deterministic_gcd`,
`test_emit_roundtrip_gcd`, `test_e2e_ours_reference_gcd`,
`test_emit_selfdrc_gcd` all re-verify against the new goldens.

## 6. M4/M5 detail — picorv32 (optional)

- M4: the two ignored tests in ONE `cargo test --release` invocation
  (the `OnceLock` shares the ~19 min steered route; separate
  invocations route twice). Extract →
  `tests/designs/picorv32/picorv32.drt.wave-steer-default.smoke.log`.
  Expected: `digest=0x8d2f2d7cd8944174`, `routed=4930`,
  `unrouted=1814` (CS leg values).
- M5: only if M4 ran — `generate_drt_ours.sh picorv32` +
  `check_drt_ours.sh picorv32`. The committed
  `picorv32.drt.ours.reference.json` currently pins the OFF census;
  a steered regen changes `ours_router` numbers and can shift the
  `PINNED_LEF_RESIDUALS` (`li.3`=19, `met1.2`=150) counts — re-pin
  **by name** from the new Magic run, never silently. The script's
  picorv32 `--self-drc-tolerance 3` (the pinned emit-visible
  residual budget, `generate_drt_ours.sh` ~L86) is likewise
  re-checked against the steered emit's actual finding count — a
  moved residual is a finding to record, not a budget to absorb.
- If runtime does not allow: `docs/results.md` states the picorv32
  golden remains the pre-flip OFF route and names the leg command
  for a later run.

## 7. Evidence the flip rests on (already recorded — cited, not re-measured)

| evidence | value | source |
|---|---|---|
| picorv32 CS/CO same-session `route_ms` ratio | **1.092×** ≤ 1.5× | `docs/results.md` 2026-12-03 `drt-closure-cost` entry; `picorv32.drt.closure-cost.{cs,co}.log` |
| picorv32 steered census benefit | unrouted 1,814 vs OFF 2,137 (−15.1 %) | `picorv32.drt.closure-cost.cs.log` L407 vs `.co.log` |
| steered digests bit-identical through the fix | gcd `0x9e55…`, picorv32 `0x8d2f…`, OFF `0x1fd7…` | `docs/status.md` Last-updated 2026-12-03 |
| jpeg JS/JO `--max-iters 2` | `route_ms` 1.103×, unrouted −7.7 % (12,647 vs 13,707), `steer_paid`=533,528,576 | `docs/results.md` ~L16291; **limitation: early-iteration picture at `--max-iters 2`, not the full route** |
| gcd steered parity | digest `0x9e55ce1b47630d34`, 199/70 | `gcd.drt.closure-cost.cg.log` L92 |

## Files

- `tests/designs/gcd/gcd.drt.wave-steer-default.smoke.log` — M1 extract
- `tests/designs/gcd/gcd.drt.wave-steer-default.off.log` — M2 extract
- `tests/designs/gcd/gcd.drt.ours.routed.def` — regenerated (M3)
- `tests/designs/gcd/gcd.drt.ours.reference.json` — regenerated (M3)
- `tests/designs/gcd/gcd.drt.wave-steer-default.golden.log` — M3 extract
- `tests/designs/picorv32/picorv32.drt.wave-steer-default.smoke.log` — M4 (optional)
- `tests/designs/picorv32/picorv32.drt.ours.reference.json` — regenerated (M5, optional)
