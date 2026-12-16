# Implementation Steps

Measurement/probe ticket. No production Rust changes → **no
`[workspace.package]` version bump** (precedent:
`code-test-module-extract`, `next-stage-scoping`). Commits split
logically: (1) probe scripts + config + `.gitignore`, (2) probe
results (`census.json`, `design/census.md`, README entry, results
shard, conditional roadmap).

1. **Write `tests/designs/gf180mcu/probe.sh` + `config.yaml`** per
   `probe.md`/`acquisition.md`. Reuse the `generate_ref.sh`
   self-containerizing header verbatim (docker → colima/mise
   fallback, `-u`, `/work` + `/pdk` mounts, `PDK_ROOT=/pdk`).
   `config.yaml` mirrors `tests/designs/gcd/config.yaml` with
   `dir::../gcd/` inputs. `chmod +x`.
2. **`.gitignore`**: add `tests/designs/gf180mcu/runs/` (and nothing
   else — `census.json` must stay committable; verify with
   `git check-ignore -v`).
3. **Run `bash tests/designs/gf180mcu/probe.sh`** on a host with
   docker/colima up (this machine qualifies; the image is already
   pulled). First run downloads the gf180mcuD build into the host
   `~/.ciel` — expect minutes, not seconds; record actuals.
4. **Iterate only through the documented branches**: A1 → (A2 if
   fetch/config-resolution failed) → stop. Each branch is a separate
   recorded run (`--run-tag probe` / `probe-a2`), never a silent
   retry. If docker/network is unavailable in the pipeline
   environment, that itself is the environment finding — record it
   and still land the scripts + docs with `flow.status` =
   `env_unavailable` (taxonomy in `probe.md`).
5. **Verify `census.json`** was emitted: tools block complete,
   acquisition branch + paths recorded, `pdk.default_scl` /
   `scls_present` / `scl_used` populated (or null-with-reason),
   `flow.status` + `blocking_step` + `error_excerpt` set,
   `artifacts` + `pdk.key_files` hashed, `not_run` list present.
   Sanity: `git status` shows no file under `tests/designs/gf180mcu/
   runs/` and nothing under `~/.ciel` is inside the repo.
6. **Write `kurena/tasks/pdk-gf180-scoping/design/census.md`** per the
   `census.md` template — measured values only, decisive log lines
   quoted.
7. **`tests/designs/README.md`**: add a `### gf180mcuD probe`
   subsection under Section 1 (after `repro_extreme_ceff`) covering:
   origin/provenance (google/gf180mcu-pdk, Apache-2.0; built via
   fossi-foundation/open_pdks @ `54435919…` + Ciel 2.4.0 inside
   LibreLane 3.0.16), the acquisition path (PDK root `~/.ciel`,
   Ciel/LibreLane fetch — no PDK data committed), what is committed
   (`probe.sh`, `config.yaml`, `census.json`) vs gitignored
   (`runs/`), that `gcd.v`/`gcd.sdc` are reused unchanged from
   `tests/designs/gcd/` (BSD 3-Clause, ORFS), and an explicit
   measurement-only statement — **no gf180mcu support claim**.
8. **`docs/results/2026-12.md`**: append a dated entry
   (`### 2026-12-XX — pdk-gf180-scoping: …`) in the established
   format — machine specs, exact commands, versions/hashes, runtimes,
   the four answers in one line each, failed branches kept with root
   cause, and an explicit "what was not run" paragraph matching the
   spec's follow-up boundary. Also add the one-line pointer under
   "Latest dated entries" in `docs/results.md` (the index file — the
   shard itself is where the body goes).
9. **`docs/roadmap.md`**: edit **only** if the probe result changes
   the recommended P0/P1 ordering (e.g. gf180mcuD unobtainable →
   reconsider sg13g2-first, or a newer image becomes a named
   prerequisite). A "P0 scoping done" note alone does not qualify —
   the spec restricts this file to ordering changes.
10. **Verify**: `cargo test --workspace --profile verify` and
    `cargo clippy --workspace --all-targets -- -D warnings` — both
    must pass unchanged (no Rust diff expected; `git diff` on
    `crates/` must be empty). Confirm `git status` touches only the
    declared file set.

## Files

- `tests/designs/gf180mcu/probe.sh`
- `tests/designs/gf180mcu/config.yaml`
- `tests/designs/gf180mcu/census.json`
- `tests/designs/gf180mcu/` run outputs — `runs/` only, gitignored
- `tests/designs/README.md`
- `.gitignore`
- `kurena/tasks/pdk-gf180-scoping/design/census.md`
- `docs/results/2026-12.md`
- `docs/results.md`
- `docs/roadmap.md` (conditional — ordering changes only)
