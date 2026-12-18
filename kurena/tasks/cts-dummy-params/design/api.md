# cts-dummy-params — API and config surface

Core changes in `crates/grus-eda-core/src/cts/{mod,tree}.rs`; CLI
changes in `crates/grus-eda/src/main.rs`. `run_cts`' signature is
unchanged — it already takes `cfg: &CtsConfig`.

## `CtsConfig::dummy_cells` (`cts/mod.rs`)

Add the field after `wire_layer` (`mod.rs:43`), before the closing
brace:

```rust
    /// Dummy-load candidate macros for post-build clock level repair
    /// (§2.9 of docs/e5-cts.md). Each name must resolve to a macro
    /// with exactly one non-power input and one non-power output in
    /// the tech DB; the input pin's Liberty `cap_rise` is the load one
    /// dummy adds. Order is a tie-break only — the greedy pick in
    /// `plan_dummies` searches all candidates by |cap − remaining
    /// deficit|. The `clkbuf` family gives fine granularity;
    /// `clkinv_2`/`inv_6` cover large deficits; `clkdlybuf*` masters
    /// are excluded — not 1-in/1-out buffer shape.
    pub dummy_cells: Vec<String>,
```

`Default` (`mod.rs:46-59`) gains the seven literals in the current
`DUMMY_CANDIDATES` order — this is the *only* copy of the list:

```rust
            dummy_cells: vec![
                "sky130_fd_sc_hd__clkbuf_1".to_string(),
                "sky130_fd_sc_hd__clkbuf_2".to_string(),
                "sky130_fd_sc_hd__clkbuf_4".to_string(),
                "sky130_fd_sc_hd__clkbuf_8".to_string(),
                "sky130_fd_sc_hd__clkbuf_16".to_string(),
                "sky130_fd_sc_hd__clkinv_2".to_string(),
                "sky130_fd_sc_hd__inv_6".to_string(),
            ],
```

The struct doc comment ("constructor parameters mirroring the
TritonCTS command-line knobs") stays accurate — TritonCTS exposes the
equivalent through its CTS script/vars.

## `tree.rs` changes

### Delete `DUMMY_CANDIDATES`

Remove the const and its doc comment (`tree.rs:766-778`). Nothing else
in `tree.rs` needs a name list after `dummy_candidates` takes a
parameter.

### `dummy_candidates` takes the caller's list

```rust
/// Resolves the configured dummy-cell list (`CtsConfig::dummy_cells`)
/// against the tech/lib DBs — the same loud-error rule as `buf_list`:
/// each macro must exist with exactly one non-power input and output,
/// and its input pin's Liberty `cap_rise` (pF) is the load one dummy
/// adds. Unmapped lib → 0 → never picked. Extracted so tests build the
/// identical candidate list without running the pass.
pub(super) fn dummy_candidates(
    tech: &TechDb,
    lib: &LibDb,
    names: &[String],
) -> Result<Vec<DummyCand>> {
    let mut candidates = Vec::with_capacity(names.len());
    for name in names {
        // body unchanged: tech.strings.get(name) etc.
    }
    Ok(candidates)
}
```

`name` binds as `&String`; `StringInterner::get(&self, s: &str)`
accepts it via deref coercion, and `{name}` in the `format!`s is
`Display`. If the compiler disagrees, `name.as_str()` at the two
`get` call sites is the only adjustment — the error strings keep
`{name}` verbatim.

### `repair_clock_levels` passes `cfg.dummy_cells`

`tree.rs:1029` becomes:

```rust
    let candidates = dummy_candidates(tech, lib, &cfg.dummy_cells)?;
```

Resolution stays at the top of the function — before `clock_roots`,
before the per-root skip checks — so a bogus name fails every run
that reaches repair, exactly as today.

### `run_cts` prologue: empty-list guard

After the `max_loads` check (`tree.rs:1118-1120`), before macro
validation:

```rust
    if cfg.dummy_cells.is_empty() {
        bail!("cts: dummy cell list is empty");
    }
```

Same malformed-config class as `buf_list.is_empty()`; fails before
any mutation instead of letting §2.9 silently plan zero dummies.

## `main.rs` changes

### Shared splitter

Factor the split body out of `parse_cts_buf_list` (`main.rs:551-561`)
into a private helper placed directly above it:

```rust
fn split_cts_names(s: &str) -> Vec<String> {
    s.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|name| !name.is_empty())
        .map(String::from)
        .collect()
}
```

`parse_cts_buf_list` keeps its signature and error message
(`"must name at least one buffer macro"`), body reduced to
`let names = split_cts_names(s);` + the empty check + `Ok(CtsBufList(names))`.

### `CtsDummyCells` + `parse_cts_dummy_cells`

Directly after the `CtsBufList`/`parse_cts_buf_list` block, mirroring
it:

```rust
/// `--dummy-cells` value: dummy-load candidate macros for §2.9 clock
/// level repair, split on commas or whitespace. Order is a tie-break
/// only — `plan_dummies` searches all candidates by |cap − deficit|.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CtsDummyCells(Vec<String>);

fn parse_cts_dummy_cells(s: &str) -> Result<CtsDummyCells, String> {
    let names = split_cts_names(s);
    if names.is_empty() {
        return Err("must name at least one dummy-load macro".to_string());
    }
    Ok(CtsDummyCells(names))
}
```

### `CtsArgs` field

Insert after `max_loads`, before `report` (`main.rs:615-617`):

```rust
    #[arg(
        long,
        value_name = "NAMES",
        value_parser = parse_cts_dummy_cells,
        help = "Dummy-load candidate macros for post-build clock level \
                repair, as one whitespace- or comma-separated value; \
                order is a tie-break only (default: \
                \"sky130_fd_sc_hd__clkbuf_1 sky130_fd_sc_hd__clkbuf_2 \
                sky130_fd_sc_hd__clkbuf_4 sky130_fd_sc_hd__clkbuf_8 \
                sky130_fd_sc_hd__clkbuf_16 sky130_fd_sc_hd__clkinv_2 \
                sky130_fd_sc_hd__inv_6\")"
    )]
    dummy_cells: Option<CtsDummyCells>,
```

The help text carries the default (clap shows no automatic
`[default: ...]` for `Option` fields) and the ordering/tie-break
contract the acceptance requires.

### `cts_config()`

The destructure gains `dummy_cells`; the construction gains:

```rust
            dummy_cells: self
                .dummy_cells
                .as_ref()
                .map(|cells| cells.0.clone())
                .unwrap_or(dummy_cells),
```

A no-flag run is field-for-field `CtsConfig::default()` including the
new field, by the same destructure-and-override construction as the
other four.

The `Commands::Cts` arm needs no change — it already passes
`&cts_config` to `run_cts` (`main.rs:2762-2772`).

## Flag → field → validation map

| Flag | `CtsConfig` field | Default source | CLI validation | `run_cts`/repair validation (unchanged kind) |
|---|---|---|---|---|
| `--dummy-cells <NAMES>` | `dummy_cells` | `CtsConfig::default().dummy_cells` | `parse_cts_dummy_cells`: nonempty after split | prologue: nonempty bail; `dummy_candidates`: each macro in tech DB, 1-in/1-out non-power, `cap_rise` from Liberty |

`CtsReport` does not gain a `dummy_cells` echo — consistent with
`max_loads`/`wire_layer`, which are likewise not echoed.
