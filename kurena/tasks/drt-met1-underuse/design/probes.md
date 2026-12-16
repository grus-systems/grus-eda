# drt-met1-underuse — probes

Artifact bootstrap + counterfactual arm construction. All probe
outputs are measurement artifacts under `runs/` — never goldens,
never committed.

## 1. Artifact bootstrap

| need | source | check |
|---|---|---|
| ours picorv32 DEF | sibling `../e7-antenna-refresh/tests/designs/picorv32/picorv32.drt.ours.routed.def` (or main worktree if present) | `sha256` → `cc96fe38a035446d…`, size 5,380,125 == `picorv32.drt.ours.reference.json` `input_def_sha_prefix`/`size` |
| ours picorv32 log | sibling `…/runs/drt-ours/picorv32.drt.ours.log` | exists, 188,529 B |
| oroute picorv32 DEF | `tests/designs/picorv32/picorv32.routed.def` | `sha256_16` `9f5bf14bee45454a` == `picorv32.drc.reference.json` |
| guide/placed/TLEF/LEF | committed design files + `~/.ciel/ciel/sky130/versions/8afc…/sky130A/libs.ref/…` | same paths as `generate_drt_ours.sh` |
| gcd artifacts | `tests/designs/gcd/` committed DEF pair + guide + TLEF/LEF | on disk |
| aes artifacts | `tests/designs/aes/aes.guide` + `aes.placed.def` committed; **no routed DEFs** — ours-side baseline emit required for arm-vs-baseline deltas | emit baseline first |

If sibling ours DEF is absent/sha-mismatched: regenerate via
`generate_drt_ours.sh picorv32` (~12 min detached), then sha-verify
against the committed reference JSON. Mismatch → route-drift stop.

## 2. Guide-surgery variants (no src change)

`.guide` is OpenROAD-format text — one `NET …` / box lines per net
(verify exact grammar against `picorv32.guide` + `graph.rs` guide
parser before writing the rewriter).

- **G-strip**: remove every met1 box line; keep li1/met2+/others.
  Semantic caveat (pre-registered): nets whose guide set becomes
  `{li1}` only get met1 back as the *spare* layer
  (`spare_above=1` over top-guided li1) — the arm measures
  dedicated-met1-guide coverage, not total met1 removal. Record
  per-design count of affected nets.
- **G-boost**: per net, add one met1 box covering the union XY of
  that net's existing guide boxes (maximal availability within the
  existing XY footprint; does not change `max box layer` so spare
  logic is untouched). Upper-bound availability probe.
- Emit per variant: `grus-eda drt --tlef … --lef … --def <placed>
  --guide <variant> --out-def runs/drt-met1-underuse/<design>.<arm>.def
  --no-self-drc` (match `generate_drt_ours.sh` argv; `--max-iters`
  only if runtime demands — record any deviation).
- Census each arm DEF with `met1_underuse_census.py --single-def`
  for layer-share + unrouted table vs that design's baseline.

## 3. Cost-patch arm (C-cost) — working-tree only

- Patch site: `crates/grus-eda-core/src/drt/maze.rs::edge_cost`
  wire-edge `base` — met1-targeted subsidy, e.g. multiply the wire
  base by 0.5 when `layer == met1` (or subtract flat k; pick ONE
  variant, record it verbatim). Minimal diff, clearly marked.
- Procedure: apply patch → emit gcd + aes arms (CLI `drt` with
  committed guide/placed) → record `git diff` of the patch in
  run-record → `git checkout` the file → verify `git status` clean
  for `crates/` → continue. **Never `git add` the patch.**
- picorv32 C-cost arm optional (~12 min detached); run only if
  gcd+aes show a material response worth confirming at posture.
- If the strict constraint reading forbids even reverted patches
  (see overview flag): skip C-cost, mark `cost-term` metric `n/a`,
  verdict cannot name `cost-term`.

## 4. Determinism / cmp-clean

- Each Python census table: run twice, `cmp` the JSON+MD outputs.
- Each probe DEF: where runtime permits, emit the same arm twice
  and `cmp` DEFs (router is deterministic per prior tickets;
  where not run, record as not-verified).
- Guide-variant files themselves are deterministic rewrites —
  `cmp` against a second generation.

## 5. What is NOT a probe

- No changes to committed DEFs, guides, reference JSONs, or goldens.
- No `src/` change survives the session unless Phase B ships
  (phase-b.md gates that separately).
- Probe unrouted counts are diagnostics, not gate breaches — the
  `unrouted ≤ +10%` conjunct in `decision.md` §1 is the pre-registered
  probe-health check, distinct from the Phase-B ship gate.
