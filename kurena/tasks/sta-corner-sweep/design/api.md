# sta-corner-sweep — CLI and data schemas

## `grus-eda sta-sweep`

```
grus-eda sta-sweep --corners <table.json> \
    --tlef <tlef> --lef <lef> --def <def> --sdc <sdc> \
    [--lib <lib>] [--lib-hold <lib>] [--parasitics <mode>] \
    [--wire-layer <layer>] [--spef <spef>] [--guide <guide>] \
    [--json <out.json>] [--strict]
```

`StaSweepArgs` declares its flags explicitly (no `#[command(flatten)]` of
`StaArgs`): the sweep's `--json` means the *aggregate* table, while
`sta --json` means the per-run endpoint dump — flattening would collide.
Deliberately **not** exposed: `--paths` (critical-path traces have nowhere
to go in an aggregate; run `sta` per corner for those), `--spef-out`
(one output path cannot serve N corners).

| flag | role |
|---|---|
| `--corners` | path to the corner table (JSON); required |
| `--lib` | base setup liberty; required (corners may override) |
| `--lib-hold` | base hold liberty; optional, same semantics as `sta` |
| `--tlef --lef --def --sdc` | shared inputs, same meaning as `sta` |
| `--parasitics --wire-layer --spef --guide` | shared parasitic model, same meaning/constraints as `sta` |
| `--json` | write the aggregate sweep report (schema below) |
| `--strict` | exit non-zero if any corner's run has timing-relevant skips (same `SkipReport::is_clean` rule as `sta --strict`) |

## Corner table (input JSON)

```json
{
  "corners": [
    { "name": "tt",  "lib": ".../sky130_fd_sc_hd__tt_025C_1v80.lib" },
    { "name": "ss",  "lib": ".../sky130_fd_sc_hd__ss_100C_1v60.lib",
      "lib_hold": ".../sky130_fd_sc_hd__ss_n40C_1v76.lib" },
    { "name": "ff_spef", "lib": ".../sky130_fd_sc_hd__ff_100C_1v95.lib",
      "spef": "gcd.routed.spef" }
  ]
}
```

Rust shape (in `main.rs`):

```rust
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CornerTable { corners: Vec<CornerSpec> }

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CornerSpec {
    name: String,
    lib: Option<PathBuf>,
    lib_hold: Option<PathBuf>,
    spef: Option<PathBuf>,
    sdc: Option<PathBuf>,
}
```

**Inheritance rule** (the whole point of the format): every field except
`name` is an *override* of the corresponding base flag; absent = inherit
the base value. Concretely, the effective `StaArgs` for a corner is:

- `lib`            = `corner.lib`            else base `--lib`
- `lib_hold`       = `corner.lib_hold`       else base `--lib-hold`
                  (and when the effective value is `None`, `sta` semantics
                  apply: hold runs on the setup lib)
- `spef`           = `corner.spef`           else base `--spef`
- `sdc`            = `corner.sdc`            else base `--sdc`
- `tlef/lef/def/parasitics/wire_layer/guide`
                  = base values, never overridable
- `spef_out = None`, `json = None`, `paths = 0`

Validation at load time (all `anyhow::bail!` with the table path in the
message): file unreadable / invalid JSON, `corners` empty, `name` empty or
whitespace, duplicate `name`. `deny_unknown_fields` catches typos like
`libhold`. Paths are used verbatim — relative to the process CWD, exactly
like CLI arguments (no rebasing to the table file's directory; documented
in `e3-sta.md`).

A corner `spef` combined with a base `--guide` (or an incompatible
`--parasitics`) is rejected by the same mode check `sta` runs — no special
sweep rules.

## Aggregate report (output JSON, `--json`)

```json
{
  "inputs": {
    "tlef": "...", "lef": "...", "def": "...", "sdc": "...",
    "wire_layer": "met2", "guide": null
  },
  "corners": [
    {
      "name": "tt",
      "parasitics": "zero wire",
      "lib": "...", "lib_hold": null, "spef": null, "sdc": "...",
      "wns_max_ns": 1.234567, "tns_max_ns": 0.0,
      "wns_min_ns": 0.456789, "tns_min_ns": 0.0,
      "setup_violations": 0, "hold_violations": 0,
      "endpoints": 53, "wall_ms": 412.3,
      "skipped_clean": true
    }
  ],
  "worst": {
    "wns_max_ns": "ss", "tns_max_ns": "ss",
    "wns_min_ns": "ff", "tns_min_ns": "ff"
  }
}
```

- `corners` preserves table order (determinism: same input ⇒ same table).
- `parasitics` is the per-corner mode string `sta_compute` returns —
  heterogeneous sweeps (one corner with `spef`, others zero-wire) are
  representable.
- `lib`/`lib_hold`/`spef`/`sdc` are the *effective* paths actually used.
- Slack metrics are `Option<f32>` in the row: non-finite values
  (`f32::INFINITY` when a corner has no checks on a side) serialize as
  `null` rather than failing `serde_json`. (`sta --json` has the same
  exposure pre-existing; the sweep schema guards it.)
- `wall_ms` = `Instant` around the whole `sta_compute` call for that
  corner — loads + parasitics + analysis, i.e. what N manual `sta`
  invocations would cost wall-clock. Sequential, honestly contended.
- `skipped_clean` = `report.skipped.is_clean()`; with `--strict` the sweep
  exits non-zero after printing when any row has `skipped_clean: false`.
- `worst` = per-metric argmin over successful rows (`wns_*`/`tns_*`, lower
  is worse); ties resolve to the earliest row in file order. Rows with
  `error` set or `null` metrics are excluded from `worst`.
- Error rows: `{ "name": ..., "error": "<message>", ...null metrics }` —
  see steps.md for the continue-vs-fail decision.

## stdout

One markdown pipe table (paste-ready into `docs/results.md`) followed by a
worst-corner summary:

```
| corner | parasitics | wns_max | tns_max | wns_min | tns_min | v_setup | v_hold | endpoints | wall_ms |
|---|---|---|---|---|---|---|---|---|---|
| tt | zero wire | +1.234567 | +0.000000 | +0.456789 | +0.000000 | 0 | 0 | 53 | 412.3 |
| ss | zero wire | -0.460000 | -1.230000 | +0.900000 | +0.000000 | 3 | 0 | 53 | 398.1 |
worst: setup wns=ss (-0.460000 ns), hold wns=tt (+0.456789 ns), setup tns=ss, hold tns=tt (all MET)
```

Error rows print `error` in place of the metric columns. If every corner
errors the table still prints and the command exits 1.
