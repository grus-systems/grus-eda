# sta-min-period-reference: measurement-only `minimum_period` fixture

Build a small committed reference fixture for Liberty `minimum_period`
semantics. This is the measurement prerequisite for a later production STA
ticket; it must not change production Rust.

The public gf180mcuD reader probe measured clean ordinary readers and
zero-wire endpoint agreement, but `grus-eda sta --strict` exits 1 because
`unsupported_arcs["Other"] = 70` out of 2,060 arcs. Public-input inspection
attributes those arcs to `timing_type : minimum_period`: two conditional
scalar arcs on each of the 35 flip-flop instances in the generated gcd DEF.
The sky130hd library used by the existing STA suite has no `minimum_period`
arcs, so the semantics are currently outside regression coverage.

Exploratory patched-library probes on public inputs suggest the following
hypotheses, but they are not committed evidence and this ticket must confirm
or refute them with committed scripts:

1. A scalar `rise_constraint` on a `minimum_period` timing arc produces a
   check row and takes precedence over a contradictory pin-level
   `min_period` attribute.
2. Duplicate conditional (`when`) rise arcs on the same clock pin collapse to
   the later arc in library order.
3. A pin-level `min_period` attribute produces a check row when no usable
   rise timing arc is present; this is the observed negative-edge gf180mcu
   form.
4. Scalar `fall_constraint`-only `minimum_period` timing arcs do not produce
   a row when the pin-level attribute is absent.
5. If one arc carries both rise and fall scalar tables, the rise table is the
   one reflected in the report.
6. The reported actual value is the clock period; clock uncertainty and
   propagated clock-network delay do not change it. Slack is
   `actual - required`.

Do not treat those hypotheses as correct merely because they are written
here. The fixture must be discriminatory: contradictory values must make a
wrong precedence/order rule visible in the reference output.

## Required fixture shape

- Add a small fixture under `tests/designs/sta_edge/min_period/`.
- Use public sky130hd cells and the existing pinned LibreLane/OpenSTA
  environment. Do not commit the sky130hd Liberty or any patched copy of it.
- Use a small committed DEF with at least:
  - one positive-edge flip-flop instance of `sky130_fd_sc_hd__dfxtp_1`;
  - one negative-edge flip-flop instance of `sky130_fd_sc_hd__dfrtn_1`;
  - enough ordinary input/output connectivity that the design is a valid STA
    input rather than a bare cell list;
  - one clock-buffer cell in the clock path so the propagated-clock scenario
    has real cell delay. Keep the DEF small; do not reuse the larger
    pulse-width fixture if its extra branches make row attribution ambiguous.
- Add a committed, deterministic patch script that reads the host's unmodified
  sky130hd Liberty from the existing Ciel/PDK root and writes a patched copy
  only to a scratch/gitignored location. The patcher must be brace-aware or
  otherwise structural enough that it does not depend on fixed line numbers,
  and it must fail loudly if the expected cell/pin/insertion counts are not
  found. The patched copy is input to OpenSTA only; no patched library content
  is committed.
- In the patched copy, use clearly separated synthetic values so precedence is
  discriminating. At minimum cover:
  - positive-edge `dfxtp_1`: a contradictory pin-level `min_period` bait plus
    two duplicate conditional scalar `rise_constraint` arcs whose first/last
    values differ;
  - negative-edge `dfrtn_1`: a pin-level `min_period` value plus
    contradictory scalar `fall_constraint`-only timing arcs;
  - a variant/run in which the negative pin-level attribute is absent while
    the fall-only arcs remain, measuring whether the row disappears;
  - a variant/run in which a scalar arc carries both rise and fall tables
    with different values, measuring which table is reflected.
- The exact synthetic values may be chosen by the implementer, but they must
  be recorded in the fixture documentation and design notes. Values must be
  far enough apart that rounding cannot hide the precedence rule. In the
  full-row violating-clock scenario, required values meant to be visible must
  exceed the clock period; otherwise a missing row is ambiguous.

## Reference generation and scenarios

- Add `generate_ref.sh` following the existing `sta_edge` convention. It must
  run inside the pinned `ghcr.io/librelane/librelane:3.0.16` image when invoked
  from the host and must emit the committed reference JSON directly from
  OpenSTA/OpenROAD command output. Parse report text; do not hand-write or
  round reference values.
- Use `-digits 6` for min-period rows. Use the violating-clock scenario with
  `-violators` for the full row set because nonviolating rows are not all
  printed. For the nonviolating scenario, record the visible worst row and
  state the visibility limitation in the fixture documentation.
- Cover at least:
  - a violating clock period with nonzero clock uncertainty;
  - the same violating clock period without clock uncertainty;
  - a violating propagated-clock scenario with real clock-cell delay;
  - a nonviolating clock period;
  - the negative-pin-absent fall-only control;
  - the both-rise/fall-table control.
- The JSON schema should be small and explicit: scenario name, patch variant,
  clock period/uncertainty/propagated flag, row set, and per-row pin,
  actual, required, slack. Keep ordinary endpoint data out unless it is needed
  to interpret a row; endpoint equivalence is already covered elsewhere.
- Rerun `generate_ref.sh` after writing the goldens and verify byte-for-byte
  reproduction with `git diff --exit-code` / clean porcelain status for the
  fixture directory. Record that reproduction check in the design notes.
- Keep every committed reference JSON well under the repository 1 MB golden
  rule. Scratch logs and patched libraries remain uncommitted.

## Required documentation

- `kurena/tasks/sta-min-period-reference/design/census.md` must answer each
  hypothesis separately as confirmed, refuted, or not measured, citing the
  exact scenario/variant and row values. If OpenSTA behavior differs from the
  exploratory hypotheses, the measured behavior wins and the notes must say so
  plainly.
- Add or update the fixture's provenance note in `tests/designs/README.md`:
  the base input is public sky130hd, the Liberty transformation is synthetic
  and generated outside the repository, and no PDK data is committed.
- Add a dated monthly results-shard entry with exact commands, runtime,
  fixture shape, patch variants, row counts, and what was not run.
- Do not update README/status docs and do not claim gf180mcu, multi-PDK, or
  `minimum_period` implementation support. This ticket produces reference
  evidence only.

## Follow-up boundary

Out of scope for this ticket and requiring separate specs:

- Production Rust changes, including Liberty parser changes or cache-version
  changes.
- Evaluation of `minimum_period` in grus-eda.
- gf180mcuD rechecks against the implementation.
- Scan-flip-flop or latch-specific coverage beyond what the small fixture
  naturally provides.
- Non-scalar constraint-table evaluation, generated clocks, logic-state
  evaluation of `when`, or multi-clock min-period behavior.

## Hard constraints

- Public evidence only. No private design data and no private-review text.
- Do not commit PDK data or patched library copies.
- Do not modify production Rust files, `Cargo.toml`, or `Cargo.lock`.
- Do not silently upgrade LibreLane/Ciel/OpenROAD/OpenSTA versions.
- OpenSTA is GPL: use command output only; do not read or copy its source.

## Files

- `tests/designs/sta_edge/min_period/`
- `tests/designs/README.md`
- `kurena/tasks/sta-min-period-reference/design/`
- `docs/results/2026-12.md` or the current monthly shard

## Verify

- `test-workspace`
- `clippy`
