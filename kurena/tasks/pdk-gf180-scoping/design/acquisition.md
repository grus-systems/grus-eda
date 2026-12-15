# Acquisition path — gf180mcuD via Ciel / LibreLane 3.0.16

Everything below marked **verified** was checked on 2026-12-16 by
read-only `docker run --rm ghcr.io/librelane/librelane:3.0.16 …`
inspection and GitHub fetches; the implementer re-verifies inside the
census run rather than treating this document as evidence.

## Verified toolchain facts

| item | value | how verified |
|---|---|---|
| image | `ghcr.io/librelane/librelane:3.0.16` (already pulled, ~7.5 GB) | `docker images` |
| `librelane --version` | `LibreLane v3.0.16` | in-container `--version` |
| `ciel --version` | `Ciel v2.4.0` | in-container `--version` |
| `openroad -version` | git `dcf36133a369abc8f3c5e5738cd4d82e4903c0e0` | in-container |
| `sta -version` | `2.7.0` (OpenSTA; GPL — output only, no source) | in-container |
| `yosys -V` | `0.62 (git sha1 7326bb7d6641500ecb285c291a54a662cb1e76cf, clang++ 21.1.2)` | in-container |
| `magic` | `magic-vlsi-8.3.623` on PATH (`magic -version` needs `$DISPLAY`; record the nix store path instead) | in-container |
| PDK hash pin | `librelane/pdk_hashes.yaml` inside the image: `gf180mcu: 54435919abffb937387ec956209f9cf5fd2dfbee` (also `sky130: 8afc8346…`, `ihp-sg13g2: c4b8b4e5…`) | `cat` of the installed file + `raw.githubusercontent.com/librelane/librelane/3.0.16/librelane/pdk_hashes.yaml` |
| prebuilt availability | `ciel ls-remote --pdk-family gf180mcu` returned 102 version hashes **including `54435919abffb937387ec956209f9cf5fd2dfbee`** | in-container `ls-remote` (contacted `https://fossi-foundation.github.io/ciel-releases`) |
| gf180mcu-pdk license | Apache License 2.0 (`github.com/google/gf180mcu-pdk` `LICENSE`) | GitHub API |
| gf180mcu stdcell candidates | open_pdks `gf180mcu/gf180mcu.json` at the pinned rev lists `gf180mcu_fd_sc_mcu7t5v0` (upstream commit `5641d172662a7d9086e5b99c5d54506c05e65cee`), `gf180mcu_fd_sc_mcu9t5v0`, `gf180mcu_osu_sc_gf{9,12}t3v3`, `gf180mcu_as_sc_mcu7t3v3` | GitHub raw at `54435919…` |

## How LibreLane 3.0.16 obtains a PDK (source-verified)

`librelane/flows/cli.py` (`pdk_resolve_wrapper`, ~lines 500–560 of the
installed package):

1. Default mode is `--ciel-pdk` (`--manual-pdk` opts out). With Ciel
   mode, `--pdk-root` (or `PDK_ROOT`, or `~/.ciel`) gives the **PDK
   root**, passed to `ciel.get_ciel_home()` which returns it verbatim.
2. `get_pdk_hash(pdk)` looks the variant up in the image's
   `pdk_hashes.yaml` → open_pdks revision `54435919…` for any
   `gf180mcu*` variant.
3. `ciel.Family.by_name` keys are family names only
   (`sky130`, `gf180mcu`, `ihp-sg13g2`); a variant like `gf180mcuD`
   resolves through `family.variants` → `pdk_family = "gf180mcu"`,
   `pdk` stays `gf180mcuD`.
4. `ciel.fetch(ciel_home, "gf180mcu", "54435919…",
   data_source=StaticWebDataSource("https://fossi-foundation.github.io/ciel-releases"),
   include_libraries=["default"] + [scl if -s given] + [pad if given])`
   downloads the prebuilt tarball — **no `GITHUB_TOKEN` required for
   the static data source** (the CLI exposes `-t/--github-token` only
   as an override).
5. `pdk_root` is then set to `version.get_dir(ciel_home)` and config
   resolution (`librelane/config/config.py` ~L848+) reads
   `<version_dir>/gf180mcuD/libs.tech/librelane/config.tcl` (falling
   back to `libs.tech/openlane/config.tcl`), takes `STD_CELL_LIBRARY`
   from it, then reads
   `libs.tech/librelane/<scl>/config.tcl`.

`ciel` 2.4.0 layout (`ciel/common.py`):

- `<pdk_root>/ciel/<family>/versions/<open_pdks_hash>/<variant>/` —
  the fetched PDK tree. For this probe on the host:
  `~/.ciel/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD/`
- `<pdk_root>/<variant>` symlink + `<pdk_root>/ciel/<family>/current`
  file — created by `ciel enable`, **not** by `ciel fetch` (and not
  needed by LibreLane's own path, which uses `version.get_dir`
  directly).
- `ciel` CLI surface (2.4.0, differs from the README's older
  `--pdk-family`-only examples — both spellings are accepted):
  `ls-pdks` (JSON family→variants map — confirmed
  `"gf180mcu": ["gf180mcuA","gf180mcuB","gf180mcuC","gf180mcuD"]`),
  `ls-remote --pdk-family gf180mcu`, `ls`, `fetch <hash>`,
  `enable <hash>`, `path`, `output`, `rm`, `build`, `prune`,
  `optimize[-all]`; `--pdk-root` overrides the root (default
  `/root/.ciel` in the container, i.e. `PDK_ROOT`/`~/.ciel` semantics);
  `-l/--include-libraries` on `fetch`/`enable`/`build` (`None` → the
  PDK's default set, `'all'` → everything).

## Acquisition decision tree

Run inside the container with `-e PDK_ROOT=/pdk` and the host
`~/.ciel` mounted at `/pdk` (same mount pattern as
`tests/designs/gcd/generate_ref.sh`).

**A1 — primary (the documented default path).** Let LibreLane fetch:

```
librelane config.yaml --run-tag probe --pdk-root /pdk \
    --pdk gf180mcuD --from Yosys.JsonHeader --to OpenROAD.DetailedPlacement
```

No `--manual-pdk`, no `-s` — this exercises exactly what a user gets
typing `librelane --pdk gf180mcuD`. LibreLane's own log shows the
`ciel.fetch` call; the census then inspects what landed under
`/pdk/ciel/gf180mcu/versions/54435919…/gf180mcuD/`.

- Success criterion for Q1: the version dir exists with
  `libs.tech/librelane/config.tcl` and `libs.ref/` populated.
- If the flow then fails because the *default* SCL's files were not in
  Ciel's `"default"` include set → that is a **classified finding**,
  not a script bug; go to A2.
- Size/runtime expectation: Ciel versions are family-scoped — the
  sky130 store holds `versions/<hash>/{sky130A,sky130B}` side by side,
  so the gf180mcu fetch may materialize all four variants
  (`gf180mcuA`–`gf180mcuD`) under `versions/54435919…/`. `-l` trims
  the *libraries* inside each variant, not the variant count. Record
  the actual downloaded size and wall time; a multi-GB fetch is a
  finding for follow-up tickets (disk/cache policy), not a failure.

**A2 — explicit Ciel fetch with controlled library set.** Only if A1
failed at fetch/config-resolution:

```
ciel fetch 54435919abffb937387ec956209f9cf5fd2dfbee \
    --pdk-family gf180mcu --pdk-root /pdk \
    -l gf180mcu_fd_sc_mcu7t5v0 [-l gf180mcu_fd_io …]
ciel enable 54435919abffb937387ec956209f9cf5fd2dfbee \
    --pdk-family gf180mcu --pdk-root /pdk   # creates /pdk/gf180mcuD symlink
librelane config.yaml --run-tag probe --manual-pdk --pdk-root /pdk \
    --pdk gf180mcuD --from Yosys.JsonHeader --to OpenROAD.DetailedPlacement
```

`--manual-pdk` requires `--pdk-root` and resolves
`<pdk_root>/gf180mcuD` — which exists only after `ciel enable` (the
symlink), or by pointing `--pdk-root` directly at
`/pdk/ciel/gf180mcu/versions/54435919…`. Record which spelling was
used. If `ciel fetch` refuses to top-up an already-installed version
with a different `-l` set, remove only
`/pdk/ciel/gf180mcu/versions/54435919…` (a regenerable download the
probe itself created) and refetch — never touch anything else under
`/pdk`.

**A3 — image upgrade.** If neither A1 nor A2 can obtain the pinned
build (e.g. tarball gone, LibreLane/Ciel combination broken), the spec
forbids silently upgrading the reference image: record the failure,
name "evaluate a newer `ghcr.io/librelane/librelane` image" as the
follow-up decision, and still complete the census/docs with
`flow.status = fetch_failed` (or the appropriate class).

## What the census records for Q1/Q2

- `tools`: `librelane`, `ciel`, `openroad`, `sta`, `yosys`, `magic`
  version strings + binary paths (nix store paths are fine).
- `acquisition`: which branch (A1/A2/A3) ran, the exact command, wall
  time, `ciel ls-remote` hash-membership result, PDK root used,
  resolved version dir, variant dir, whether the `/pdk/gf180mcuD`
  symlink/`current` file exists, and `ciel ls`/`ciel output` state.
- `pdk`: open_pdks rev (assert it equals the image pin — a mismatch is
  itself a finding), `default_scl` read verbatim from
  `libs.tech/librelane/config.tcl`, `scls_present` from `libs.ref/`,
  `scl_used` evidenced by the synthesized cell prefix
  (`gf180mcu_fd_sc_mcu7t5v0__*` in `*.nl.v`) and/or the run's resolved
  config — three independent signals, all recorded.
