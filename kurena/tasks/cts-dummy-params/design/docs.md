# cts-dummy-params — Documentation

## `docs/e5-cts.md`

Three touch points; keep the established table/prose style.

### §2.9 Post-build level repair — "Plan" bullet

The bullet currently reads (lines ~187-191):

```markdown
- **Plan** — each member below the group max gets greedy picks from
  `DUMMY_CANDIDATES` (`clkbuf_1/2/4/8/16`, `clkinv_2`, `inv_6` —
  1-in/1-out, validated like `buf_list`), minimizing
  `|cap − deficit|` within a 1 fF overshoot; ≤3 per net, ≤64 per
  pass, ranked deficit-desc/`CellId`.
```

Change the candidate source to the configured list:

```markdown
- **Plan** — each member below the group max gets greedy picks from
  `CtsConfig::dummy_cells` (default the seven sky130 masters
  `clkbuf_1/2/4/8/16`, `clkinv_2`, `inv_6` — 1-in/1-out non-power
  macros, validated like `buf_list` at repair time), minimizing
  `|cap − deficit|` within a 1 fF overshoot; ≤3 per net, ≤64 per
  pass, ranked deficit-desc/`CellId`.
```

### §2.10 CLI configuration — fifth flag

- Intro sentence: "exposes the four `CtsConfig` constructor knobs" →
  "exposes the five `CtsConfig` constructor knobs".
- Table gains a row:

  | Flag | `CtsConfig` field | Default |
  |---|---|---|
  | `--dummy-cells <NAMES>` | `dummy_cells` | `sky130_fd_sc_hd__clkbuf_1 sky130_fd_sc_hd__clkbuf_2 sky130_fd_sc_hd__clkbuf_4 sky130_fd_sc_hd__clkbuf_8 sky130_fd_sc_hd__clkbuf_16 sky130_fd_sc_hd__clkinv_2 sky130_fd_sc_hd__inv_6` |

- Extend the trailing paragraph (after the `--buf-list` ordering
  sentence) with the dummy-list contract:

  `--dummy-cells` takes one whitespace- or comma-separated value —
  the §2.9 dummy-load candidates. Order is a tie-break only: the
  greedy pick searches all candidates by |cap − deficit| and uses
  list order only on exact cap ties. Each name must resolve to a
  1-input/1-output non-power macro in the tech DB; unknown or
  wrong-shaped names are not validated at the CLI and remain the
  loud `cts repair: dummy macro ...` errors inside
  `dummy_candidates`, resolved at repair time after the tree build.
  An empty list after splitting is a clap usage error like
  `--buf-list`'s.

### §4 Tests table

- Update the `cli_cts_config_flags` row: "all four overrides" → "all
  five overrides"; add `--dummy-cells` comma/whitespace split, empty
  parse-error, and help-text coverage of the default + tie-break
  contract.
- Add a row for the new e2e:

  | `cli_cts_nondefault_dummy_cells_reaches_run_cts` | e2e: non-default `--dummy-cells` fails inside `dummy_candidates` naming the missing macro; no DEF/report written |

- Add a row for the core pin:

  | `test_cts_config_default_dummy_cells` | `CtsConfig::default().dummy_cells` equals the previous seven `DUMMY_CANDIDATES` entries in order |

### §5 Known gaps — no edit

Nothing in §5 describes the candidate list's source; the thin
`dummy_loads` bullet is about measured counts, not configurability.

## Deliberately not updated

- `docs/pdk-portability.md` — its `cts-dummy-candidates` blocker row
  and the `pdk-cts-config-seam` follow-up item describe the
  pre-ticket census state; reconciling the findings inventory is that
  ticket's job, and the file is outside this ticket's `## Files`.
- `docs/results.md` / `docs/results/2026-12.md` — no reference-tool
  comparison ran; this is config/CLI plumbing. The fail-proof
  break/restore is recorded in the commit message instead.
- `tests/designs/**` goldens and `*.cts.ours.*` artifacts — defaults
  are unchanged, so every committed CTS artifact stays byte-identical.
- `crates/grus-eda/README.md` / root `README.md` — neither lists
  subcommand flags today (same call as `cts-cli-params`).
- `kurena/tasks/e5-cts-level-repair/design/repair.md` and other
  historical design docs — they describe the state at their ticket's
  time; `docs/e5-cts.md` is the living stage doc (AGENTS §7 lesson 8
  applies to `docs/`, not to frozen task artifacts).
