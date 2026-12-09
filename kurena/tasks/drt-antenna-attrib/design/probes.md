# probes — artifact bootstrap and cross-validation

measurement.md fixes the legs and the cmp-clean protocol;
this file fixes **which artifacts are the measured DEFs** and
how they get into this worktree. Run from the worktree root;
`PDK_ROOT` defaults to `~/.ciel` as the sibling scripts resolve.

## Verified inputs (this session, 2026-12-09)

| artifact | state | sha256 check |
|---|---|---|
| `tests/designs/picorv32/picorv32.routed.def` | on disk, 7,021,765 B | sha256_16 `9f5bf14bee45454a` == `picorv32.drc.reference.json` `input_def_sha_prefix`/`size` — **the golden's exact input; use as-is** |
| `tests/designs/picorv32/picorv32.drt.ours.routed.def` | **absent** (gitignored) | — |
| ours DEF + probe artifacts | sibling worktree `.kurena/wt/e7-antenna-refresh/tests/designs/picorv32/` | DEF sha256 `cc96fe38a035446d542d8337a4f5f5306a65714f0a9a4b55e0c8a9c974f89dc8`, 5,380,125 B == committed `picorv32.drt.ours.reference.json` input — **the golden's exact input** |

`E7WT=/Users/q0tzly/dev/github.com/grus-systems/grus-eda/.kurena/wt/e7-antenna-refresh`

## WP0 bootstrap

```
# 1. ours DEF — sha must match the committed golden's recorded input
shasum -a 256 "$E7WT/tests/designs/picorv32/picorv32.drt.ours.routed.def"
# expect cc96fe38a035446d542d8337a4f5f5306a65714f0a9a4b55e0c8a9c974f89dc8
#    and size 5,380,125 (input_def_sha_prefix cc96fe38a035446d)
```

- **Match** → copy:
  - the DEF → `tests/designs/picorv32/picorv32.drt.ours.routed.def`
  - `$E7WT/tests/designs/picorv32/runs/drt-ours/{antenna.log,
    grus_drc.picorv32.json, grus_drc.picorv32.routed_ref.json,
    runtime.json, picorv32.drt.ours.log}` →
    `tests/designs/picorv32/runs/drt-antenna-attrib/sibling/`
    (cross-validation copies only — the legs of record are the
    fresh runs below, per measurement.md §2).
- **Mismatch or absent** → emit fallback (decision.md §5):
  `bash tests/designs/generate_drt_ours.sh picorv32` detached
  (~12 min at v0.18.20; self-DRC exits VIOLATIONS findings=4 >
  tolerance — expected, DEF still written; record exit), then
  `bash tests/designs/check_drt_ours.sh picorv32` (~2.5 min;
  regenerates the committed JSON — `git diff` must be empty or
  the diff is a finding). A resulting DEF sha ≠
  `cc96fe38…` is a **route-drift stop condition**.
- Decomposition inputs verified present: `picorv32.guide`,
  `picorv32.placed.def` (T7 diode baseline),
  `picorv32.drt.ours.reference.json`, `picorv32.drc.reference.json`,
  TLEF/LEF under `$PDK_ROOT/sky130A`.
- `cargo build --release -p grus-eda` (warm for the drc legs
  and any Phase B); docker reachable with the pinned
  `librelane:3.0.16` image (Colima start per AGENTS.md §2 if
  needed — not billable).

## Leg-of-record naming (measurement.md §2)

`RUN=tests/designs/picorv32/runs/drt-antenna-attrib`

- `antenna_probe.sh <def> <log>` ×2 per DEF →
  `antenna.ours.run{1,2}.log`, `antenna.or.run{1,2}.log`
  (oroute leg-of-record names use `or` for brevity — the
  committed docs call it "OpenROAD route" / `oroute` in
  prose; pick one spelling in the script invocation and keep
  it consistent).
- `grus-eda drc --json` ×2 per DEF →
  `grus_drc.ours.run{1,2}.{json,log}`,
  `grus_drc.or.run{1,2}.{json,log}`.
- `antenna_decompose.py` ×2 → `decomp.run{1,2}.{json,md}`.

## Cross-validation against prior artifacts

After the fresh legs land:

- `cmp` fresh `antenna.ours.run1.log` vs the sibling
  `runs/drt-ours/antenna.log` copy — expected identical
  `Net:`/`Pin:`/`Layer:` structure (preamble may differ; the
  NET-block section must match). Divergence = the emit or
  checker moved since the golden → finding, stop.
- `cmp` fresh `antenna.or.run1.log` vs the on-disk
  `tests/designs/picorv32/runs/drc/antenna.log` — same rule
  (that log was produced by `generate_drc_ref.sh` against the
  same DEF sha `9f5bf14bee45454a`).
- `grus_drc.ours.run1.json` vs sibling `grus_drc.picorv32.json`
  modulo `runtime_ms` — the `antenna` object must be
  identical.

These cross-checks are bonus determinism evidence; the
acceptance's cmp-clean requirement is on the fresh run1/run2
pairs per measurement.md §2.

## gcd smoke (before picorv32 legs)

`antenna_probe.sh tests/designs/gcd/gcd.routed.def <log>` once
— expect `Found 0 net violations`; cheap grammar check that
the probe script + container path work before spending the
picorv32 legs. `gcd.drt.ours.routed.def` is committed — the
L6 `grus-eda drc` control covers it (measurement.md).
