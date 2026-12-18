# cts-dummy-params — Tests

New/updated tests live in `crates/grus-eda-core/src/cts/mod.rs`
(`cts::tests`) and `crates/grus-eda/src/tests.rs`. No existing test,
golden, or expectation is edited; the default-configuration CTS suite
(`cts::tests::*`, `cli_cts_parse_and_gcd_e2e`,
`test_gcd_cts_ours_def_deterministic`, the committed
`*.cts.reference.json` / `*.cts.ours.*` artifacts) must pass unchanged
because a no-flag run is field-for-field `CtsConfig::default()`.

## `test_cts_config_default_dummy_cells` (core, `cts/mod.rs` tests)

No PDK required — a pure value assertion pinning acceptance item 1:

```rust
#[test]
fn test_cts_config_default_dummy_cells() {
    assert_eq!(
        CtsConfig::default().dummy_cells,
        [
            "sky130_fd_sc_hd__clkbuf_1",
            "sky130_fd_sc_hd__clkbuf_2",
            "sky130_fd_sc_hd__clkbuf_4",
            "sky130_fd_sc_hd__clkbuf_8",
            "sky130_fd_sc_hd__clkbuf_16",
            "sky130_fd_sc_hd__clkinv_2",
            "sky130_fd_sc_hd__inv_6",
        ]
    );
}
```

(`Vec<String>` vs `[&str; 7]` compares via `PartialEq` — if the
compiler wants it, map to `Vec<&str>` or compare element-wise.)

Place near the other `CtsConfig`-adjacent tests; name it descriptively
since there is no existing config-default test to extend.

## `repair_fixture` call-site update (core, `cts/mod.rs` tests)

`dummy_candidates(&tech, &lib)` at `mod.rs:2401` gains the names
argument. Bind the config once so the fixture's candidates provably
come from the same default `run_cts` used:

```rust
        let cfg = CtsConfig::default();
        run_cts(&mut db, &tech, &lib, &sdc, &cfg).expect("run_cts");
        ...
        let candidates =
            dummy_candidates(&tech, &lib, &cfg.dummy_cells).expect("dummy_candidates");
```

This is the only other `dummy_candidates` caller; it keeps exercising
the default list, so planner/apply/census tests are untouched.

## `cli_cts_config_flags` (extend, `crates/grus-eda/src/tests.rs`)

Same test, same helpers (`cts_base_argv`, `cts_args`); add the fifth
flag alongside the existing four:

1. **No flags → default.** Add
   `assert_eq!(config.dummy_cells, default.dummy_cells);` to the
   field-for-field block — the acceptance's identity check now covers
   all five fields.
2. **Flags → override.** Extend the override argv with
   `"--dummy-cells", "d1, d2   d3"`; destructure
   `let Some(CtsDummyCells(dnames)) = &args.dummy_cells` (mirroring
   the `CtsBufList` assertion — this pins the parser, not just the
   fallback), assert the split/order, and
   `assert_eq!(config.dummy_cells, ["d1", "d2", "d3"]);`.
3. **Empty `--dummy-cells` is a parse error.** Add a parallel loop
   over `["", "   ", " , ", ",,"]` with `--dummy-cells`; same
   `Cli::try_parse_from(...).is_err()` assertion — usage error before
   `run`, before any file load.
4. **`cts --help` documents the flag.** Add needles to the existing
   `DisplayHelp` assertion: `"--dummy-cells"`, `"tie-break"`,
   `"sky130_fd_sc_hd__clkinv_2"`, `"sky130_fd_sc_hd__inv_6"`, and the
   contiguous default substring
   `"sky130_fd_sc_hd__clkbuf_1 sky130_fd_sc_hd__clkbuf_2"` — the last
   one pins both presence *and* order, and avoids the
   `clkbuf_1`-vs-`clkbuf_16` prefix-substring trap a bare
   `"sky130_fd_sc_hd__clkbuf_1"` needle would fall into.

## `cli_cts_nondefault_dummy_cells_reaches_run_cts` (new e2e)

Mirror `cli_cts_nondefault_buf_list_reaches_run_cts` exactly: real
sky130 inputs (`sky130_hd()` + `require()`), real `gcd` DEF/SDC,
unique temp `--def-out`/`--report` paths, and

```rust
        "--dummy-cells",
        "sky130_fd_sc_hd__clkbuf_1,cts_probe_missing_dummy",
```

`run(...)` must return `Err`; assert `format!("{err:#}")` contains
`cts_probe_missing_dummy`. That is `dummy_candidates`' own
`cts repair: dummy macro ... not in tech DB` (wrapped by `cts:
post-build clock level repair failed`) naming the non-default macro —
direct evidence the flag value reached `cfg.dummy_cells` inside
`run_cts`. Assert neither output file exists; the run dies inside
`cts.tree`, before `write_def_full`/`--report`.

Cost note: `dummy_candidates` resolves at the top of
`repair_clock_levels`, *before* the per-root skip checks, so the bogus
name fails even though gcd's ~2 ps spread would skip the repair body.
The test still pays one full gcd tree build + §2.8 balance attempt —
the same order as the existing e2e, which runs to completion.

## What is deliberately not tested

- No non-default **successful** CTS run: a changed `dummy_cells`
  changes which masters get inserted and would need its own golden
  discussion; the bogus-macro error proves the wiring at the earliest
  `dummy_candidates` boundary, same standard as `cts-cli-params`.
- No wrong-shaped-cell e2e (e.g. a multi-input macro): the 1-in/1-out
  bail inside `dummy_candidates` is unchanged code already covered by
  its loud-error contract; the unit surface proves list plumbing.
- No `run_cts` empty-`dummy_cells` bail test: the guard mirrors
  `buf_list`'s and is unreachable from the CLI; if kept, a one-line
  core assertion could be added later — not required by acceptance.
- No gf180 run: the flag is the seam; the parameterized gf180 probe
  is a separate ticket.

## Fail-proof

Before committing, break `cts_config()` to ignore `self.dummy_cells`
(always return the default list) and confirm
`cli_cts_config_flags` (override assertion) and
`cli_cts_nondefault_dummy_cells_reaches_run_cts` (run succeeds instead
of naming `cts_probe_missing_dummy`) go red; restore and re-run
green. Record the break/restore in the commit message.
