# drt-blocker-ext-w3 — Measurement plan

All run artifacts land in the **main checkout**
`tests/designs/<d>/runs/drt-blocker-ext-w3/` (gitignored
scratch that survives the worktree's deletion — kurena#39).
Never leave needed outputs only under `.kurena/wt/`.
Committed `.log` extracts are copied back into the worktree's
`tests/designs/<d>/` before merge can fire.

Legs are **serial** — `route_ms` is single-process wall time
and concurrent picorv32-scale routes inflate it (the
`drt-wave-steer-bounded` recorded baseline was once
contention-inflated ~4×). Avoid running the verify suite or
other heavy legs alongside a picorv32 leg.

## Artifact conventions (per leg)

- stdout+stderr teed to
  `tests/designs/<d>/runs/drt-blocker-ext-w3/<d>.drt.blocker-ext-w3.<posture>.{pre,post}.log`
- the s4 legs emit their DEF to
  `$TMPDIR/grus-drt-emit-<pid>-<tag>.def` (path printed as
  `def=…` in the log) — copy it immediately after the leg to
  `runs/drt-blocker-ext-w3/<d>.s4.{pre,post}.def` for the DRC
  comparison.
- `route_ms=`, `route_digest=`, `WE|`/`WB|`/`WX|` census
  lines, unrouted nets/pins, class recounts, and the DEF
  `xxh3=` line are the evidence surface — all already printed
  by the existing legs; no instrumentation is added.

## Step 0 — baselines (main checkout `dev`, v0.18.11 code)

`dev` in the main checkout is the same routing tree as this
worktree's base — the legs reproduce the pinned v0.18.11
literals. Run **before or during** worktree implementation
(they only read `tests/designs`, which is seeded
identically); serial order:

```sh
cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture \
  2>&1 | tee tests/designs/gcd/runs/drt-blocker-ext-w3/gcd.s4.pre.log
# then picorv32 s4 (~35–55 min):
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture \
  2>&1 | tee tests/designs/picorv32/runs/drt-blocker-ext-w3/picorv32.s4.pre.log
```

Expected literals (fail ⇒ baselines invalid, stop):
gcd s4 `route_digest=0xbf6fb55ad20e38f6`, unrouted 17/34,
`WE| windows=2` (fired_iter 8, 12), DEF `xxh3=0xc969eb9e5131cf57`,
`route_ms≈12s`; picorv32 s4 `route_digest=0x6c6e0093b0d4849f`,
unrouted 892/2563, `WE| windows=2`, DEF
`xxh3=0x0e8709d559019274`, `route_ms≈2.0–3.1M ms` (session-
dependent — the number that matters is the same-session
post-change delta).

**Skipped baselines (deliberate)**: gcd default —
`test_unrouted_probe_gcd` is non-ignored and runs inside
`cargo test --workspace --profile verify` on both trees; its
pinned literals are the baseline. picorv32 default+steer —
`BothParties` gate makes the constant unreachable there; the
post-change leg's pinned literals are the evidence and its
`route_ms` is not a decision input (saves ~50 min).

## Step 2 — post-change legs (worktree, serial)

After the `= 3` bump lands:

```sh
# gcd s4 twice — measurement + determinism (~15 s each + probe):
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture \
  2>&1 | tee <main>/tests/designs/gcd/runs/drt-blocker-ext-w3/gcd.s4.post.log
# (repeat for the determinism pair — second run to .post2.log)

# picorv32 s4 (~35–55 min):
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture \
  2>&1 | tee <main>/tests/designs/picorv32/runs/drt-blocker-ext-w3/picorv32.s4.post.log

# picorv32 steered-default control — ONE invocation so the
# shared OnceLock routes once (~46 min route + 2 probes):
cargo test --release -p grus-eda-core --test drt -- \
  --ignored --exact --nocapture \
  test_unrouted_probe_picorv32 test_unrouted_probe_picorv32_steer \
  2>&1 | tee <main>/tests/designs/picorv32/runs/drt-blocker-ext-w3/picorv32.default-steer.post.log

# gcd default control extract (fast; also covered by verify):
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_gcd -- --nocapture \
  2>&1 | tee <main>/tests/designs/gcd/runs/drt-blocker-ext-w3/gcd.default.post.log
```

Note the `--exact` pairing: filter `test_unrouted_probe_picorv32`
alone substring-matches `_steer` **and** `_s4`; `--exact` with
the two full names runs exactly the default+steer pair (the
committed `*.default-steer.log` precedent, "running 2 tests").

If window 3 fires on picorv32 s4, the measure leg's literal
asserts fail **by design** — the printed numbers are the
measurement; re-pin from the green re-run (Step 4). If it does
not fire, every literal reproduces v0.18.11 and the leg is
green on the first try — that *is* the D0 evidence.

## Step 4 — conditional re-pin (keep-3 branch only)

Re-pin moved literals in `test_unrouted_probe_{gcd,picorv32}_s4`
from green runs only — `route_digest`, `*_DEF_XXH3`, unrouted
nets/pins, class counts, crosstab cells, `WB|`/`WE|`/`WX|`
aggregates, `ext_windows`, commit-iter ranges — recording
old → new in the commit message + `docs/results.md` (AGENTS
§7.8). Then one final picorv32 s4 run to green (the
measure → re-pin → final-green cycle; each run also
reproduces the same digest — free determinism evidence).
Vacuous/revert branches skip this entirely.

## Step 6 — DRC/antenna (only if a DEF changed)

If any s4 DEF `xxh3` moved, run on **pre and post** DEFs for
both designs:

```sh
PDK=~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd
./target/release/grus-eda drc \
  --tlef $PDK/techlef/sky130_fd_sc_hd__nom.tlef \
  --lef   $PDK/lef/sky130_fd_sc_hd.lef \
  --def   tests/designs/<d>/runs/drt-blocker-ext-w3/<d>.s4.<pre|post>.def \
  --reference tests/designs/<d>/<d>.drc.reference.json \
  --json  tests/designs/<d>/runs/drt-blocker-ext-w3/<d>.s4.<pre|post>.drc.json
```

Compare `findings_total` per rule + the JSON `antenna` block
(violating nets/pins) vs the same-posture pre DEF — the
acceptance's "no new DRC/antenna findings" surface (50-rule
lef_expressible subset + `check_antennas`-equivalent; the
committed comparison bar per prior tickets — OpenROAD-side
DRC is not run). If DEFs are byte-identical (D0 or revert),
digest/xxh3 equality is the proof; a spot DRC run on one
design is optional per precedent.

## Step 7 — prove-red (AGENTS §7.7)

- **Keep-3 shipped**: set `ATTACH_EXT_MAX_WINDOWS = 2`, run
  gcd s4 — `route_digest` must revert to
  `0xbf6fb55ad20e38f6` / unrouted 17 / `WE| windows=2`
  (the v0.18.11 route exactly), proving window 3 is what
  moved the route. Restore `= 3`, re-run green.
- **Revert outcome**: the tree already ships `= 2`; the D0
  legs' literal reproduction is the proof. Optionally flip
  to `= 3` once on gcd s4 to show it reproduces identical
  output when no third fire occurs — cheap (~15 s).
- Either way record both runs in `docs/results.md`.

## Determinism

- gcd s4 post-change ×2 (Step 2) must reproduce identical
  `route_digest` + DEF `xxh3`.
- If picorv32 s4 fired: measure + final-green runs reproduce
  the same digest (two independent processes).
- `test_maze_determinism{,_picorv32}`,
  `test_unrouted_probe_deterministic_gcd`,
  `test_emit_determinism` green inside the verify suite —
  `RouteDb` `PartialEq` covers `blocker_ext`, so the third
  `ExtWindowReport` must construct deterministically.
