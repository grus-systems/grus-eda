# cts-cli-params — Tests

All new tests live in `crates/grus-eda/src/tests.rs` next to the
existing `cli_cts_parse_and_gcd_e2e`. No existing test, golden, or
expectation is edited; the default-configuration CTS suite
(`cts::tests::*`, `cli_cts_parse_and_gcd_e2e`,
`test_gcd_cts_ours_def_deterministic`, the committed
`*.cts.reference.json` / `*.cts.ours.*` artifacts) must pass unchanged
because a no-flag run is field-for-field `CtsConfig::default()`.

## `cli_cts_config_flags`

Parse/config unit test — no PDK required. Use a base argv helper with
the six required inputs (`--tlef a --lef b --lib c --def d --sdc e
--def-out f`) and `Cli::try_parse_from`, matching the existing
`cli_cts_parse_and_gcd_e2e` parse block.

1. **No flags → default.** Parse the base argv, take
   `Commands::Cts(args)`, call `args.cts_config()`, and assert each
   field equals the same field of `CtsConfig::default()`:
   `buf_list`, `root_buf`, `max_loads`, `wire_layer`. This is the
   acceptance's field-for-field identity check.
2. **Flags → override.** Parse base argv plus
   `--buf-list "foo, bar   baz" --root-buf root_x --wire-layer Metal2
   --max-loads 4`; assert `cts_config()` gives
   `buf_list == ["foo", "bar", "baz"]` (comma + whitespace split,
   order preserved), `root_buf == "root_x"`, `wire_layer == "Metal2"`,
   `max_loads == 4`. Also assert `args.buf_list` is `Some` and its
   inner `Vec` matches — this pins the parser, not just the fallback.
3. **Empty `--buf-list` is a parse error.** For each of `""`, `"   "`,
   `" , "`, `",,"`, assert `Cli::try_parse_from(base + --buf-list
   <value>)` is `Err`. Because the failure is in clap's `value_parser`,
   `run` is never entered and no file load happens — the acceptance's
   "CLI usage error before any file loading, never a panic" case.
4. **`cts --help` documents the flags.** `Cli::try_parse_from(["grus-eda",
   "cts", "--help"])` returns `Err` with
   `err.kind() == clap::error::ErrorKind::DisplayHelp`; assert
   `err.to_string()` contains `--buf-list`, `--root-buf`,
   `--wire-layer`, `--max-loads`, the word `strongest`, the three
   default `clkbuf_{8,4,2}` names, `sky130_fd_sc_hd__clkbuf_16`,
   `met2`, and `(default: 8)`. This locks the acceptance's help-text
   requirement without spawning the binary.

## `cli_cts_nondefault_buf_list_reaches_run_cts`

End-to-end wiring proof — requires the sky130 PDK via the existing
`sky130_hd()`/`require()` helpers, same as `cli_cts_parse_and_gcd_e2e`.
Use the real `gcd` inputs (`tlef`/`lef`/`lib`/`gcd.placed.def`/
`gcd.cts.sdc`) and pass a non-default `--buf-list` whose second entry
is a macro that cannot exist, e.g.
`"sky130_fd_sc_hd__clkbuf_8,cts_probe_missing_buf"`, plus `--def-out`
and `--report` paths under `std::env::temp_dir()`.

`run(Cli::try_parse_from(...).unwrap())` must return `Err`; assert
`format!("{err:#}")` contains `cts_probe_missing_buf`. That is
`run_cts`'s own `cts: buffer macro ... not in the tech DB` naming the
non-default macro — direct evidence the flag value reached the config
handed to `run_cts`. Also assert neither output file exists (the run
dies in `cts.tree`, before `write_def_full`/`--report`); use unique
temp names so a stale file cannot fake the assertion.

This fails fast: `run_cts` validates `buf_list` + `root_buf` before
`clock_roots`, tree construction, balancing, or level repair
(`tree.rs:1115-1155`), so the test does not pay for a CTS build and does
not touch `DUMMY_CANDIDATES`.

## What is deliberately not tested

- No non-default **successful** CTS run: a changed `buf_list` alters the
  tree and would need its own golden discussion; the spec asks only to
  prove the wiring, and the bogus-macro error does that at the earliest
  `run_cts` boundary.
- No `--wire-layer`/`--root-buf`/`--max-loads` e2e failures: the unit
  test proves they reach `CtsConfig`, and `run_cts`'s existing
  `WireRc::from_layer` / macro / `>= 2` errors are already covered by
  core tests. One e2e leg is enough evidence for the wiring.
- No gf180 run: the flags are the seam; a parameterized gf180 probe is
  a separate ticket (and `DUMMY_CANDIDATES` still needs its own seam).

## Fail-proof

Before committing, break `cts_config()` to ignore `self.buf_list`
(always return the default list) and confirm both new tests go red —
the unit test on the override assertion, the e2e test because the run
then succeeds instead of naming `cts_probe_missing_buf`. Restore and
re-run green. Record the break/restore in the commit message.
