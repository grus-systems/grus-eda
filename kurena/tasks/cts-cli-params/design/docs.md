# cts-cli-params — Documentation

## `docs/e5-cts.md`

Add one subsection at the end of §2, after `### 2.9 Post-build level
repair` and before the `---` / `## 3` boundary — `### 2.10 CLI
configuration`. Do not renumber §3–§6.

Content (established table style, matching §3's schema table):

```markdown
### 2.10 CLI configuration (`CtsArgs`)

`grus-eda cts` exposes the four `CtsConfig` constructor knobs as
optional flags. `CtsArgs::cts_config()` starts from
`CtsConfig::default()` and overrides only the flags present, so a
no-flag run is field-for-field the default configuration.

| Flag | `CtsConfig` field | Default |
|---|---|---|
| `--buf-list <NAMES>` | `buf_list` | `sky130_fd_sc_hd__clkbuf_8 sky130_fd_sc_hd__clkbuf_4 sky130_fd_sc_hd__clkbuf_2` |
| `--root-buf <NAME>` | `root_buf` | `sky130_fd_sc_hd__clkbuf_16` |
| `--wire-layer <LAYER>` | `wire_layer` | `met2` |
| `--max-loads <N>` | `max_loads` | `8` |

`--buf-list` takes one whitespace- or comma-separated value in
strongest → weakest order — the order `pick_buffer` (§2.5) and
`balance_clock_trees` (§2.8) assume. An empty list after splitting is a
clap usage error before any input is loaded. Unknown macro or layer
names are not validated at the CLI; they remain the loud `run_cts`
errors (`cts: buffer macro ... not in the tech DB`,
`cts: sizing wire layer ...`), and `--max-loads` below 2 keeps the
existing `run_cts` `>= 2` bail. A `--report` JSON echoes the
configured `cts_buf_list`/`cts_root_buf` (§3).
```

Also append two rows to the §4 Tests table so the doc stays in step
with the code (AGENTS §7 lesson 8):

| Test | Covers |
|---|---|
| `cli_cts_config_flags` | parse/config: no flags → `cts_config()` equals `CtsConfig::default()` field-for-field; `--buf-list` comma/whitespace split + order; all four overrides; empty `--buf-list` parse-errors; `cts --help` documents defaults + strongest → weakest |
| `cli_cts_nondefault_buf_list_reaches_run_cts` | e2e: non-default `--buf-list` fails inside `run_cts` naming the missing macro; no DEF/report written |

## Deliberately not updated

- `docs/results.md` / `docs/results/2026-12.md` — no reference-tool
  comparison ran; this is CLI wiring. The fail-proof break/restore is
  recorded in the commit message instead.
- `tests/designs/README.md` and every golden/ours artifact — defaults
  are unchanged, so `gcd.cts.ours.def`, `gcd.cts.ours.report.json`, and
  the `*.cts.reference.json` files stay byte-identical.
- `docs/pdk-portability.md` — its blocker rows describe the
  pre-ticket scoping state; reconciling the `pdk-cts-config-seam`
  follow-up (including `DUMMY_CANDIDATES`) is a separate ticket.
- `crates/grus-eda/README.md` / root `README.md` — neither lists
  subcommand flags today.
