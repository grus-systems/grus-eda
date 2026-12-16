# drt-met1-hull-penalty — overview

`drt-met1-underuse` (merged, verdict `mechanism-named:structural`)
named why ours underuses met1: 64% of OpenROAD's met1 wirelength
falls outside our graph's met1 offer, and 82% of *that* sits inside
placed-cell hulls the `hull_masked_layer` mask suppresses
(5.24M/9.17M met1 region nodes masked on picorv32). sky130_fd_sc_hd
masters carry no met1 OBS, so met1 transit inside foreign hulls is
legally routable — foreign pins stay `ObsPin` hard-blocks — but the
mask treats the whole interior as unavailable.

The predecessor's Phase-B arm proved the mechanism by deleting the
mask outright (`hull_masked_layer` → `{li1}`): picorv32 met1 share
moved 0.097→0.175 **but** unrouted rose 1,814→2,111 (+16.4%) —
through-hull met1 commits collide with pin access during rip-up.
This ticket tests the named follow-up: **hull-interior met1 as a
penalty, not a mask** — the interior stays in the graph but every
met1 plane edge inside a foreign hull pays a surcharge, so the
router uses it only when nothing cheaper exists.

**Hypothesis (pre-registered, decision.md):** a per-edge surcharge
on foreign-hull-interior met1 retains most of the share gain
(unmasked nodes remain reachable as last-resort escape) while
restoring routability (through-hull paths lose to detours unless
they are the only option, so rip-up churn does not concentrate on
hull crossings). Falsification is cheap: if share gain dies at the
first nonzero magnitude → `penalty-futile`; if it survives but
unrouted still breaches at every magnitude → `penalty-insufficient`.

## Constraint interpretation (flagged for review)

The spec's Phase-A arm sweep *is* the candidate implementation —
the arms cannot run without the code. Following the
`drt-met1-underuse`/`drt-router-quality-scoping` precedent, the
Phase-A site lands as a **working-tree patch** (no commit unless
Phase B ships): `MazeConfig.hull_met1_penalty: Option<u32>` where
absent = today's masked posture (flag-off inertness is itself a
measured gate), `0` = unmasked-free (reproduces the predecessor's
unmask arm — the sweep's lower anchor), `K>0` = priced-K. The
patch is reverted before any commit if no arm ships, satisfying
"no `crates/` src diff" on the measurement-only landing.

Site choice vs the spec's `GraphOpts`-gated alternative: the mask
is applied inside `HullMask` (one choke point feeding both graph
build and route-time legality), so lifting it there — not gating
`GraphOpts` — is the bounded site. The penalty keys on the same
`HullMask` band index + `PinCover` the mask already uses; no
parallel structure is built.

**File-scope note (flagged for review):** the spec's `## Files`
list names `crates/grus-eda-core/src/drt/{graph,maze}.rs` but not
`crates/grus-eda/src/main.rs` or
`crates/grus-eda-core/src/drt/probe.rs`. The per-arm magnitude
must enter each emit invocation somehow; the CLI flag
`--hull-met1-penalty` (Phase B: shipped-default override) is the
natural parameterization and touches `main.rs`'s `DrtArgs` +
`MazeConfig` literal. `probe.rs` needed a matching `hull_penalty`
parameter threaded `probe_unrouted` → `probe_net` → `route_one_net`
because `route_one_net`'s signature gained one (call sites in
`tests/drt.rs` pass `cfg.hull_met1_penalty.unwrap_or(0)`); the
probe keeps its masked `HullMask::new` per legs.md L1.3, so
`seg_priced` early-outs there and the surcharge stays inert —
consistent with "probes are not arm legs". The
alternative — an env var read inside `maze.rs` — was rejected:
hidden state, no `--help` discoverability, and Phase B would want
the flag anyway. Recorded here so the gate decides knowingly;
`Cargo.toml` (Phase-B version bump) is likewise implied by the
spec's own version-bump clause.

## Design doc map

- `decision.md` — **the pre-registered ship gate** (written before
  any arm result is examined): arm inventory, metric definitions,
  pass thresholds, verdict rule, tie-break, extension-arm rule.
  Authoritative.
- `legs.md` — the implementation site (exact functions/fields) and
  the arm pipeline: emit → census → `drc --json` → table row,
  with per-leg run counts.
- `measurement.md` — captures, joins, cmp-clean protocol,
  runtimes, docs surfaces.
- `probes.md` — artifact bootstrap: ours/committed DEF provenance,
  baseline anchors per design, emit argv template.
- `phase-b.md` — conditional ship path: posture collapse,
  golden regeneration, prove-red, version bump.
- `steps.md` — ordered work packages + commit plan.
- `docs.md` — `docs/` update spec.
- `run-record.md` — created during implementation with the arm
  table, verdict, and runtimes.

## Measured state (verified on this worktree, 2026-12-10)

| surface | value | source |
|---|---|---|
| workspace version | `0.18.20` | `Cargo.toml` |
| ours picorv32 DEF | **absent here** (gitignored); siblings `../drt-antenna-attrib` and `../e7-antenna-refresh` hold it, sha256_16 `cc96fe38a035446d` — == `picorv32.drt.ours.reference.json` `input_def_sha_prefix` | verified this session |
| ours picorv32 emit anchors | routed=4,930, unrouted=1,814, route_ms=713,898, hull_masked=8,912,407, self_drc findings=4 (tolerance 4) | `picorv32.drt.ours.reference.json` |
| layer shares (baseline, census `met2plus_share`) | met1=0.0970, met2+=0.8910 (LOW_PLUS_UPPER={met2..met5} wire-µm / total) | `drt-met1-underuse` run-record |
| antenna (ours committed DEF) | `drc::antenna` violating_nets=119 / pins=236 — exact 119/119 per-net join vs OpenROAD `check_antennas` | `docs/results.md` 2026-12-09 |
| `lef_expressible` pins | `PINNED_LEF_RESIDUALS` Magic-side: picorv32 {li.3:19, met1.2:198, met3.6:5}; subset `findings_total`=4 = 3×met1.2 + 1×met3.6 (`area_residual _02807_`) | `tests/drt.rs` ~8735 |
| gcd anchors | unrouted=70, findings=0; committed `gcd.drt.ours.routed.def` on disk (sha256_16 `ec48baaf68881b1f`) | `drt-met1-underuse` run-record + disk |
| aes anchors | unrouted=3,122, total WL=228,134 µm, met1 share=0.1056 (same code version — expect exact reproduction); **no committed DEF** | `drt-met1-underuse` run-record |
| predecessor unmask arm | gcd unrouted 70→73, share 0.1462→0.2457; picorv32 unrouted 1,814→2,111 (+16.4%), share 0.097→0.175, WL +24% | `drt-met1-underuse` run-record |
| `hull_masked_layer` (`graph.rs` ~421) | masks `li1`+`met1`; `hull_host_open_layer` (~437) = met1 host-open variant | code read this session |
| `HullMask` (`graph.rs` ~464) | `masked[]`/`open[]`/`bands[]`/`premiy`; `point_allowed`/`seg_allowed`/`rect_allowed` early-out `true` on unmasked layers; `hulls_overlapping` exists | code read this session |
| mask application | `route_nets_with_progress` builds `HullMask::new` (maze.rs:8217) then streams `build_net_graph` per net (8262) — **single choke point**: unmask there reaches graph build + all route-time queries | code read this session |
| `edge_cost` (`maze.rs` ~2669) | `base` = PREF(1)/OFF_AXIS(2) per plane step or VIA(4); `extra` = `hit_verdict` (OCC_PENALTY 8 + hist·8 per foreign) + `res_hist` term; **no per-layer or hull term exists**; memoized per attempt in `self.ecost` | code read this session |
| `edge_cost` plumbing | callers: `extend_once` wave (4869), attach-offer probe (5088), blocker-attribution scans (5705, 5822), tests (14868, 14920); `route_one_net` already carries `mask: &HullMask` + `topo.cover` | code read this session |
| `MazeConfig` (~127) | `Clone, Copy`; literal built at `main.rs` ~2951; `route_nets_with_progress(cfg)` at ~2944 | code read this session |
| emit argv | `generate_drt_ours.sh`: `grus-eda drt --tlef --lef --def <placed> --guide --out-def [--reference --self-drc-tolerance]`; probes add `--no-self-drc` + penalty flag | script read this session |
| cheap re-check | `grus-eda drc --tlef --lef --def <arm>.def --json <out>` → 50-rule `findings_total`/per-rule + `antenna.violating_nets`/`pins` in one run | `main.rs` `DrcArgs` ~895 |
| census | `met1_underuse_census.py --single-def <def> --guide <g> --tlef --lef --out <json>` → `wirelength_um_by_layer`, `met1_share`, `met2plus_share`, `unrouted_count`, `routed_nets` | script read this session |
| runtimes | picorv32 emit ~12 min masked / ~15 min unmasked (prior arm), detached; gcd ~4 s; aes ~5 min | predecessor run-records |
