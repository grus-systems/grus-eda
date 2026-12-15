# census.md — required content (template for the implementer)

`kurena/tasks/pdk-gf180-scoping/design/census.md` is a **required
ticket output**: the human-readable record answering the spec's four
pre-registered questions. It is written *after* the probe runs and must
carry the measured values — never pre-filled guesses. `census.json`
(next to `probe.sh`) holds the same data machine-readably; the .md
narrates it and quotes decisive log lines.

Suggested structure (keep it tight — this is evidence, not prose):

```markdown
# gf180mcuD scoping census — <date>

Machine: <host>, docker route <native|colima>, image
`ghcr.io/librelane/librelane:3.0.16` (librelane 3.0.16, ciel 2.4.0,
openroad <sha>, sta 2.7.0, yosys 0.62, magic 8.3.623).
Full data: `tests/designs/gf180mcu/census.json`.

## 1. Acquisition (Q1)

- Path taken: <A1 librelane-auto-ciel | A2 explicit ciel+manual-pdk |
  A3 failed → follow-up decision>
- Exact commands: <the probe.sh phases / librelane & ciel invocations>
- open_pdks rev: `54435919abffb937387ec956209f9cf5fd2dfbee`
  (image `pdk_hashes.yaml` pin; `ciel ls-remote` membership: yes/no)
- Resolved paths: PDK root `<host>/.ciel` → version dir
  `ciel/gf180mcu/versions/<hash>/gf180mcuD`; enabled symlink?
- Wall time: fetch <s>, flow <s>.
- Failure (if any): <classified status + quoted log line>.

## 2. Standard-cell library (Q2)

- `default_scl` from `libs.tech/librelane/config.tcl`:
  `<value>`
- `libs.ref/` contents: <list>
- `gf180mcu_fd_sc_mcu7t5v0` present? <yes/no>
- SCL actually used by the flow: `<scl_used>` (evidence: cell prefix
  in synth netlist / resolved config).

## 3. gcd.v synthesis/floorplan (Q3)

- RTL: `tests/designs/gcd/gcd.v` unchanged (sha256 <prefix> for the
  record); SDC: `gcd.sdc` unchanged.
- Flow: `librelane config.yaml --pdk gf180mcuD --from
  Yosys.JsonHeader --to OpenROAD.DetailedPlacement`
- Result: <success | classified failure>
- Blocking step / error: <step dir + quoted error line>.
- Runtime: <s>.

## 4. Artifact census (Q4)

- Run outputs: table of path/bytes/sha256_16 for `*.nl.v`,
  `*.nl.v.json`, `*.def`, `*.sdc` under `runs/probe*/` (paths are
  gitignored; regeneration = `probe.sh`).
- PDK files for the follow-up probe: key `.lib`/`.lef`/`.tlef`/
  `config.tcl` paths under `~/.ciel/ciel/gf180mcu/versions/<hash>/`
  with sizes + sha256 (full listing in `census.json`).
- Usability note: which artifacts are directly consumable by
  `grus-eda` readers (`*.nl.v.json` preferred per E0) vs which need
  the follow-up ticket's own extraction — stated, not assumed.

## Not run (required verbatim-ish statement)

Reader/parser outcomes on gf180 artifacts; zero-wire STA comparison;
production-source sky130-assumption inventory; multi-PDK
implementation; any production Rust change; PDK data or large
artifacts committed; gf180mcu/sg13g2/multi-PDK support claims.
```

Rules:

- Every number comes from `census.json` or a quoted log line; no
  hand-typed reference values (AGENTS.md §7.1–7.2 spirit).
- If a question is unanswered because an earlier branch failed, say
  "not reached — blocked at <step>" rather than omitting it.
- The doc lives under `kurena/tasks/` (pipeline artifact, committed);
  it may quote PDK *paths, versions, hashes, sizes* — never PDK file
  contents beyond the single `STD_CELL_LIBRARY` config line needed
  for Q2.
