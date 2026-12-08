# n7-activity-golden — verification battery

## Gates (spec hard constraints)

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Expected trivially green — no shipped code moves — but run them to
prove the tree is clean after the ephemeral patch is reverted.

## Acceptance mapping

| acceptance item | where it is proven |
|---|---|
| selection rule + manifest recorded | `sampling.md` §2; `pico_act_pins.tsv` committed with footer provenance |
| strata coverage (~32–64 pins) | manifest strata counts vs `sampling.md` §2.2; recorded actuals in footer + results.md |
| probe reads pin list, container run on placed.def+sdc | `pico_act_probe_pins.tcl`; `generate_activity_ref.sh` run record |
| golden <1 MB + regeneration command | `picorv32.activity.reference.json`; `generate_activity_ref.sh` + README |
| two container runs `cmp`-clean | script's determinism gate; both runs recorded in results.md |
| ours dump at same pins, ephemeral, `crates/` clean | `GRUS_MODEL_DUMP` patch reverted; `git status` check in steps §6.15; `picorv32.activity.ours.tsv` committed |
| results.md table + in/out-SCC + hypothesis reading | `comparison.md` §4–§7 |
| status.md N7 row | steps §6.14 |
| committed-knob clause | not triggered — `comparison.md` §6 |
| no model fix | Phase B explicitly out; next ticket named in status.md |
| GPL boundary | only OpenSTA printed output committed; no source read |
| version bump iff output changes | none expected; `Cargo.toml`/`Cargo.lock` untouched |

## Hygiene checklist

1. **Ephemeral patch reverted** — `git status --short` shows no
   `crates/` entries before the final commit; `/tmp/n7ag-instr.patch`
   retained until the results.md entry lands.
2. **Output-invariance** — the four `cmp` pairs of
   `sampling.md` §1.4 recorded in results.md (patched-unset vs
   unpatched, picorv32 + gcd).
3. **Consistency gate** — census scalars match the
   `n7-model-semantics` L0 numbers before the sample is trusted.
4. **Determinism, both sides** — ours: two dump prefixes `cmp`-clean
   on all four artifacts; OpenSTA: two container runs `cmp`-clean
   on `^ACT ` lines (raw logs kept in `/tmp`, quoted as needed).
5. **Loud failures, no skips** — probe ERROR rows = script abort;
   missing `picorv32.placed.def` = `generate_activity_ref.sh`
   exits 1 with the `generate_ref.sh` pointer; golden pin-set
   mismatch = parse assertion failure.
6. **GPL** — nothing from OpenSTA source; the committed golden is
   tool output only (same boundary as `mba.activity.reference.json`).
7. **Repo text in English** — probe/script/manifest/docs all English;
   chat responses Japanese.

## Fail-proof items

- **Golden completeness**: the parse step asserts pin-set equality
  with the manifest — prove it can fail by feeding a truncated ACT
  stream through the parser during development (expect non-zero).
- **Probe ERROR path**: if any sampled pin is absent in OpenSTA's
  view, the run must surface `ACT <pin> ERROR` and the generator
  must abort — verify once with a deliberately bogus pin in a
  scratch manifest (not committed), then restore.
- **Selection determinism**: run `select_activity_pins.py` twice on
  the same dump → `cmp` the two manifests (and `--check` against
  the committed file).
- **Manifest↔golden join**: the comparison join asserts 1:1:1 —
  a dropped pin must fail loudly, not thin the table.

## Recording

`docs/results.md` entry per `comparison.md` §7 — including wall
times (probe ~1–2 min, instrumented `power` ~5–20 s debug, cyclic
phase ms) and every divergent/failed run with root cause.
