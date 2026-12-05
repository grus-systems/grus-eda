# drt-neg-wave-frontier-clean — Measurement plan

All run artifacts land in the **main checkout**
`tests/designs/<d>/runs/drt-neg-wave-frontier-clean/`
(gitignored scratch that survives the worktree's deletion —
kurena#39). Never leave needed outputs only under
`.kurena/wt/`. Committed `.log` extracts are copied back into
the worktree's `tests/designs/<d>/` before merge can fire.

Legs are **serial** — `route_ms` is single-process wall time;
concurrent picorv32-scale routes inflate it. Avoid running the
verify suite or other heavy legs alongside a picorv32 leg.

## Artifact conventions (per leg)

- stdout+stderr teed to
  `tests/designs/<d>/runs/drt-neg-wave-frontier-clean/<d>.drt.neg-wave-frontier-clean.<posture>.{pre,post}.log`
- the s4 legs emit their DEF to
  `$TMPDIR/grus-drt-emit-<pid>-<tag>.def` (path printed as
  `def=…` in the log) — copy it immediately after the leg to
  `runs/drt-neg-wave-frontier-clean/<d>.s4.{pre,post}.def`
  for the DRC comparison.
- Evidence surface: `route_ms=`, `route_digest=`,
  `WD|`/`WI|`/`WX|`/`WE|`/`WB|` census lines, unrouted
  nets/pins, class recounts, DEF `xxh3=` — all printed by the
  legs; Phase A adds the new census lines, no separate
  instrumentation output.

## Step 0 — baselines (main checkout `dev`, v0.18.12 code)

`dev` in the main checkout is the same routing tree as this
worktree's base. Run **before** worktree implementation;
serial order:

```sh
cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda
mkdir -p tests/designs/gcd/runs/drt-neg-wave-frontier-clean \
         tests/designs/picorv32/runs/drt-neg-wave-frontier-clean
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture \
  2>&1 | tee tests/designs/gcd/runs/drt-neg-wave-frontier-clean/gcd.s4.pre.log
# then picorv32 s4 (~45 min):
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture \
  2>&1 | tee tests/designs/picorv32/runs/drt-neg-wave-frontier-clean/picorv32.s4.pre.log
```

Copy each leg's printed `def=…` file to
`runs/drt-neg-wave-frontier-clean/<d>.s4.pre.def` immediately
after it finishes.

Expected literals (fail ⇒ baselines invalid, stop):
gcd s4 `route_digest=0xb3eefae28e7839d1`, unrouted 12/23,
`WE| windows=3`, `WX| frontier_clean=1`; picorv32 s4
`route_digest=0x563453930385593c`, unrouted 790/2431,
`WE| windows=3`, DEF `xxh3=0x8e0e722dd396bd71`,
`WX| frontier_clean=288` (**not 344** — the spec's figure is
the pre-w3 `drt.neg-wave-residual` log snapshot; the shipped
w3-keep-3/w4-reverted posture pins 288 on the identical
790/2431 route — see overview.md).

**Skipped baselines (deliberate)**: picorv32 default+steer —
`BothParties` makes the new records route-invisible; the
post-change leg's pinned literals are the evidence and its
`route_ms` is not a decision input (saves ~50 min). gcd
default — non-ignored, covered by verify on both trees.

## Step 4 — Phase A measurement legs (worktree, working tree)

After the records commit (Step 1) verifies green **and** the
census code sits uncommitted in the working tree (Step 3 —
`wr.buckets` asserts are placeholders, so the two s4 legs'
bucket asserts go red **by design**; every route literal must
stay green):

```sh
# gcd s4 first — cheap end-to-end census validation (~15 s):
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture \
  2>&1 | tee <main>/tests/designs/gcd/runs/drt-neg-wave-frontier-clean/gcd.s4.measure.log

# picorv32 s4 (~45 min) — primary evidence:
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture \
  2>&1 | tee <main>/tests/designs/picorv32/runs/drt-neg-wave-frontier-clean/picorv32.s4.measure.log

# picorv32 steered-default control — ONE invocation so the
# shared OnceLock routes once:
cargo test --release -p grus-eda-core --test drt -- \
  --ignored --exact --nocapture \
  test_unrouted_probe_picorv32 test_unrouted_probe_picorv32_steer \
  2>&1 | tee <main>/tests/designs/picorv32/runs/drt-neg-wave-frontier-clean/picorv32.default-steer.measure.log

# gcd default control extract (fast; also covered by verify):
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_gcd -- --nocapture \
  2>&1 | tee <main>/tests/designs/gcd/runs/drt-neg-wave-frontier-clean/gcd.default.measure.log
```

`--exact` pairing note: filter `test_unrouted_probe_picorv32`
alone substring-matches `_steer` **and** `_s4`; `--exact` with
the two full names runs exactly the default+steer pair.

Phase A is output-invariant, so every route literal reproduces
v0.18.12 **plus** the new `WD|`/`WI|`/re-bucketed `WX|` lines —
the printed numbers are the measurement AND the pin source for
Step 5. These runs are expected red on the placeholder
`wr.buckets` asserts only; harvest `wr.buckets`/`WX| bucket`
lines from the logs, pin them, commit the census (Step 5),
then re-run for final green.

## Step 7 — re-measure legs (only if C2 ships)

If the decision gate selects C1/C3, the Step-5 final-green
re-runs **are** the last measurement legs — skip this section.

If C2 ships, re-run the same leg set post-change (serial,
same `runs/` dir, `.post.log` suffixes):

- s4 legs — route_digest/DEF xxh3/unrouted/class/census
  literals move **only where C2 legitimately fires**
  (displacer s4); defaults must NOT move.
- Acceptance gate vs v0.18.12 baselines: picorv32 s4 unrouted
  nets **≤ 790** (must not increase); gcd s4 unrouted nets
  ≤ 12 unless justified; defaults non-regressed. Any
  unrouted-net increase ⇒ C2 kill condition — revert to C1
  before re-pinning.
- Re-pin moved literals only where routes legitimately moved;
  re-run affected legs for green.

## Step 8 — DRC/antenna (only if a DEF changed)

If any s4 DEF `xxh3` moved (C2 only — C1 is byte-identical):

```sh
PDK=~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd
./target/release/grus-eda drc \
  --tlef $PDK/techlef/sky130_fd_sc_hd__nom.tlef \
  --lef   $PDK/lef/sky130_fd_sc_hd.lef \
  --def   tests/designs/<d>/runs/drt-neg-wave-frontier-clean/<d>.s4.<pre|post>.def \
  --reference tests/designs/<d>/<d>.drc.reference.json \
  --json  tests/designs/<d>/runs/drt-neg-wave-frontier-clean/<d>.s4.<pre|post>.drc.json
```

Compare `findings_total` per rule + the JSON `antenna` block
vs the same-posture pre DEF. Byte-identical DEFs ⇒ digest
equality is the proof; a spot DRC run on one design is
optional per precedent.

## Determinism

- gcd s4 post-change ×2 must reproduce identical
  `route_digest` + DEF `xxh3` (and identical `WD|`/`WI|`/
  `WX|` census — the records are deterministic output).
- If picorv32 s4 changed (C2): measure + final-green runs
  reproduce the same digest (two independent processes).
- `test_maze_determinism{,_picorv32}`,
  `test_unrouted_probe_deterministic_gcd`,
  `test_emit_determinism` green inside the verify suite —
  `RouteDb`/`IterStat` `PartialEq` covers `wave_death`/
  `IterStat.wave`/new pin fields.
