# cts-cli-params — CLI and config surface

All changes are in `crates/grus-eda/src/main.rs`. `CtsConfig` and
`run_cts` in `grus-eda-core` are untouched.

## `CtsBufList` + `parse_cts_buf_list`

Place directly above `CtsArgs` (`main.rs:546`). The newtype keeps the
parsed domain explicit and lets clap store the split result without a
second parse in `cts_config()`.

```rust
/// `--buf-list` value: buffer macros in TritonCTS `-buf_list` order
/// (strongest → weakest), split on commas or whitespace.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CtsBufList(Vec<String>);

fn parse_cts_buf_list(s: &str) -> Result<CtsBufList, String> {
    let names: Vec<String> = s
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|name| !name.is_empty())
        .map(String::from)
        .collect();
    if names.is_empty() {
        return Err("must name at least one buffer macro".to_string());
    }
    Ok(CtsBufList(names))
}
```

Splitting on `,` **or** `char::is_whitespace` accepts the TritonCTS
quoted spelling (`"a b c"`), comma lists (`a,b,c`), and mixed
(`a, b c`) as one flag value. Empty tokens are dropped; a value with no
names at all (`""`, `"   "`, `" , "`, `",,"`) is a clap usage error.

## `CtsArgs` fields

Insert after `def_out`, before `report` (`main.rs:563-567`). The flags
are `Option` so `cts_config()` can fall back to `CtsConfig::default()`;
the defaults are stated in `help` text because clap shows no automatic
`[default: ...]` for `Option` fields.

```rust
#[arg(
    long,
    value_name = "NAMES",
    value_parser = parse_cts_buf_list,
    help = "Tree buffer macros, strongest to weakest, as one \
            whitespace- or comma-separated value (default: \
            \"sky130_fd_sc_hd__clkbuf_8 sky130_fd_sc_hd__clkbuf_4 \
            sky130_fd_sc_hd__clkbuf_2\")"
)]
buf_list: Option<CtsBufList>,

#[arg(
    long,
    value_name = "NAME",
    help = "Root tree buffer macro (default: sky130_fd_sc_hd__clkbuf_16)"
)]
root_buf: Option<String>,

#[arg(
    long,
    value_name = "LAYER",
    help = "Routing layer whose RC supplies the buffer-sizing \
            wire-cap estimate (default: met2)"
)]
wire_layer: Option<String>,

#[arg(
    long,
    value_name = "N",
    help = "Soft cap on loads per buffer output pin; groups split \
            above it (default: 8)"
)]
max_loads: Option<usize>,
```

`CtsArgs` already derives `Debug`; `CtsBufList` derives `Debug` (and
`Clone`/`PartialEq`/`Eq` for clap value storage and tests).

## `CtsArgs::cts_config()`

Add an `impl CtsArgs` block right after the struct. Destructure the
default once so every field has an explicit fallback — a no-flag run
reproduces `CtsConfig::default()` field-for-field, including if the
defaults change later.

```rust
impl CtsArgs {
    fn cts_config(&self) -> grus_eda_core::cts::CtsConfig {
        let grus_eda_core::cts::CtsConfig {
            buf_list,
            root_buf,
            max_loads,
            wire_layer,
        } = grus_eda_core::cts::CtsConfig::default();
        grus_eda_core::cts::CtsConfig {
            buf_list: self
                .buf_list
                .as_ref()
                .map(|list| list.0.clone())
                .unwrap_or(buf_list),
            root_buf: self.root_buf.clone().unwrap_or(root_buf),
            max_loads: self.max_loads.unwrap_or(max_loads),
            wire_layer: self.wire_layer.clone().unwrap_or(wire_layer),
        }
    }
}
```

The method is private; `mod tests` (a child of the crate root) can call
it, and the `Commands::Cts` arm uses it directly.

## Handler wiring

In `Commands::Cts` (`main.rs:2672-2725`), bind the config once and pass
it to `run_cts` instead of `CtsConfig::default()`:

```rust
let cts_config = args.cts_config();
let t0 = std::time::Instant::now();
let report = {
    let _p = grus_eda_core::timing::phase("cts.tree");
    grus_eda_core::cts::run_cts(
        &mut design,
        &tech_db,
        &lib_db,
        &sdc,
        &cts_config,
    )?
};
```

`cts_config()` only borrows `args`; `args.def_out` and `args.report`
remain usable afterwards. Nothing else in the arm changes — load order,
timing phases, stdout summary, `--report` write, and the timing report
are untouched.

## Flag → field → validation map

| Flag | `CtsConfig` field | Default source | CLI validation | `run_cts` validation (unchanged) |
|---|---|---|---|---|
| `--buf-list <NAMES>` | `buf_list` | `CtsConfig::default().buf_list` | `parse_cts_buf_list`: nonempty after split | nonempty, each macro in tech DB with 1-in/1-out |
| `--root-buf <NAME>` | `root_buf` | `CtsConfig::default().root_buf` | none | same macro rules, validated after `buf_list` |
| `--wire-layer <LAYER>` | `wire_layer` | `CtsConfig::default().wire_layer` | none | `WireRc::from_layer` names the layer on failure |
| `--max-loads <N>` | `max_loads` | `CtsConfig::default().max_loads` | clap `usize` parse | `>= 2` bail before mutation |

`CtsReport` already echoes `cts_root_buf` and `cts_buf_list`
(`tree.rs:1315-1316`), so a `--report` JSON from a non-default run
records the configuration `run_cts` actually saw.
