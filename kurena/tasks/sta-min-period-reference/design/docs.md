# sta-min-period-reference — documentation obligations

## 1. `tests/designs/README.md` — sta_edge bullet

Append one bullet to the `sta_edge` fixture list (after `latch_parasitic`
or at the end of that sub-list), matching existing bullet style:

> - `min_period` — hand-written, `sky130_fd_sc_hd` cells only:
>   `dfxtp_1`/`dfrtn_1`/`dlxtn_1` plus a `clkbuf_2` clock path and a
>   `buf_2` data path (`sta-min-period-reference`, measurement-only —
>   no grus-eda `minimum_period` evaluation yet). The Liberty input is
>   the public sky130hd `tt_025C_1v80` library **structurally patched
>   at generation time** by the committed `patch_min_period.py`
>   (synthetic `min_period` attributes and `minimum_period` arcs;
>   brace-matched, scratch output only — no PDK or patched-library
>   content is committed). `generate_ref.sh` emits
>   `min_period.reference.json` from OpenSTA `report_check_types
>   -min_period` inside the pinned LibreLane image; see the fixture
>   `README.md` for the synthetic values, patch variants, and the
>   `-violators` row-visibility limitation.

## 2. Fixture `README.md` — required content

- Topology: the 5-component DEF and why each cell is there (two
  required polarities + latch ordering lane + real clock-buffer delay).
- Synthetic-value table: per cell/pin/variant — attr value and each
  arc's kind/value/`when` in library order (mirror of `fixture.md` §3;
  keep them identical).
- Scenario table: the four SDCs and what each isolates
  (uncertainty on/off, propagated clock, nonviolating).
- Patch-variant descriptions: what `main`/`noattr`/`both`/`arcs` each
  change relative to `main`.
- Visibility limitation: `-violators` prints only VIOLATED rows; the
  default report prints only the worst-slack row; MET rows cannot be
  enumerated — hence violating scenarios carry the full row set and
  `ideal` runs record `worst_row` only.
- Provenance: base cells/netlist hand-written in this repository on
  public sky130hd; the Liberty transformation is synthetic and applied
  outside the repository at generation time; no PDK data committed.
- Reproduction: the byte-for-byte rerun result (commands + clean
  `git diff`/`porcelain` record).

## 3. `docs/results/2026-12.md` — monthly shard entry

Append a dated entry (`### 2026-12-XX — sta-min-period-reference: …`)
in the shard's existing style. Must state:

- Machine, image pin (`ghcr.io/librelane/librelane:3.0.16`), and that
  reference values come from `report_check_types -min_period` inside
  OpenSTA via the committed `generate_ref.sh`.
- Exact commands run (the `generate_ref.sh` invocation(s), the
  reproduction rerun, the verify pair) and measured runtime.
- Fixture shape: DEF census (5 components, 3 ports, 7 nets), 4 SDCs,
  4 patch variants, 16 runs.
- Row counts per variant/scenario (from the committed JSON).
- The hypothesis verdict summary (pointer to `census.md`; headline
  confirmed/refuted per item).
- Patch-variant list and where patched libs live (scratch only).
- What was **not** run: no grus-eda STA evaluation, no gf180mcuD
  recheck, no multi-PDK, no `when`/`sdf_cond`/non-scalar/generated-
  clock/multi-clock coverage, no production Rust, no PDK data
  committed.
- Exploratory-vs-committed divergences, if any.

## 4. Explicitly NOT done

- No `README.md`/`docs/status.md`/`docs/e3-sta.md` support claims —
  this ticket produces reference evidence only; the follow-up
  production ticket owns any support statement.
- No changes under `crates/`, `Cargo.toml`, `Cargo.lock`.
- `docs/results.md` index: check whether the monthly shard needs an
  index-line update per its convention (it indexes shards, not
  entries — likely no edit needed; verify at implementation time).
