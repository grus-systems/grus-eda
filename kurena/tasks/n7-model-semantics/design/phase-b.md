# Phase B — conditional bounded fix

Phase B runs **only** on an `element-named` verdict (`decision.md`).
It ships exactly **one** bounded change — the single best qualifying
variant — with no env gate, no combination of legs, no new CLI
surface.

## Candidate changes (mapped to Phase-A legs)

| variant | shipped form | site |
|---|---|---|
| A-clip-off | `ff` seq outputs copy `d_D` verbatim — remove the `min(·, seq_clip_eff)` for `ff` copies (the `clip` flag's ff arm goes verbatim like latch) | `eval_producer` seq arm (`activity.rs` ~L539-556); `SeqCopy.clip` doc comment updated with the new measurement |
| A-clip-kK | clip bound becomes `K·f_clk·window_s` with `K` a named const | `propagate`'s `seq_clip_eff` computation (~L886-894) |
| A-unknown-fair | `Unknown`-origin inputs supply `{P=0.5, d=0}` at `eval_producer` reads | `eval_producer` input-supply sites (~L486-555) |
| A-unknown-seed | `Unknown`-origin inputs supply `{P=0.5, d=f_clk/10}` | same sites; seed value threaded from `propagate` |
| A-jacobi | sweep loop evaluates against a per-sweep `nets` snapshot | `cyclic_fixed_point` sweep loop (~L727-796) |
| A-comb | **no ship form** — the probe is measurement-only by spec; a comb-map fix is a different ticket | — |

**Explicitly out of scope for Phase B**: any change to sweep cap,
update order (other than a winning jacobi), damping, init, the
`when`-literal weighting path, per-gate `internal_power`/
`switching` attribution. If the winner is a variant whose fixed-point
check shows it crosses OpenSTA (`s(512) > 1.0`), the selection rule
below picks the weakest qualifier instead.

## Selection rule (when more than one leg qualifies)

1. Qualifiers = legs with `s(512) ≥ 0.20` **and** persistence
   `s(2048) ≥ 0.20` (or the S8192 tie-break) **and** gcd control green.
2. Prefer qualifiers with `s(512) ≤ 1.0` (not crossing OpenSTA); among
   them the **largest** `s(512)` wins. If every qualifier has
   `s(512) > 1.0`, ship the **smallest** `s(512)` (closest correction
   to OpenSTA without a wide undershoot).
3. Tie-break (|Δs| < 0.05): prefer a model-element leg over jacobi —
   the ticket's scope is model semantics.
4. Runtime veto: a qualifying leg whose `power.activity.cyclic` phase
   grows > 2× the ~1.8 s debug baseline on picorv32 (L0 measured
   1,796 ms in the previous ticket's legs table) needs explicit
   written justification in `docs/results.md`; > 4× is disqualified
   outright.

## Controls every Phase-B candidate must pass

- **picorv32**: `inst_feed_total_w` before/after in the same session,
  same build profile; `s` recomputed against the L0 baseline;
  pre-registered ship threshold = after-run `s ≥ 0.20` at cap 512.
  Delta reported both conventions (ours−OpenSTA and docs
  OpenSTA−ours).
- **gcd**: `power --json` `cmp`-clean across 2 processes preferred;
  `inst_feed_total_w` delta stays +0.5 % class; `cyclic_unconverged=0`
  and 34-sweep convergence unchanged.
- **microbenches** (`mb`/`mbw`/`mba`/`mbs`): `cargo test -p
  grus-eda-core --lib power` green; `mbs` still asserts
  `cyclic_unconverged == 0`. Any golden movement is a re-pin with
  prove-red evidence (`verification.md`) — the clip/unknown/jacobi
  changes plausibly move `mbs`/`mba` cyclic-cone goldens.
- **E8 IR-drop gate**: `cargo test -p grus-eda-core --test irdrop`
  green on both designs. If the feed moved, regenerate the committed
  `*.irdrop.voltage.ours.{vpwr,vgnd}.csv` +
  `*.irdrop.summary.ours.json` under `tests/designs/{gcd,picorv32}/`
  with the release binary per `kurena/tasks/e8-solve/design/cli.md`
  (`grus-eda irdrop --reference <design>.irdrop.reference.json
  --out-dir tests/designs/<design>`, no activity file, no
  parasitics); commit the regenerated artifacts **in the same commit**
  — the test's byte-identity check is the proof.
- **Determinism**: identical `power --json` across 2 processes on
  both designs.

## Landing shape

- Code change in `crates/grus-eda-core/src/activity.rs` only (the
  single site above); `power.rs`/`bool_expr.rs` untouched.
- `[workspace.package] version` patch bump in `Cargo.toml` +
  `Cargo.lock` **in the same commit** (output changes ⇒ bump per repo
  rules; 0.18.17 → 0.18.18 expected).
- `docs/results.md` entry: date, both designs, reference vs our
  `inst_feed_total_w` before/after, delta, runtime, all Phase-A legs
  including divergent ones, prove-red evidence for any golden re-pin.
- `docs/status.md` N7 row: residual text updated (element named,
  gap share closed); `docs/roadmap.md` only if N8 follow-up text
  changes.

## Measurement-only landing (`model-mismatch-deepened`)

No `crates/` change, no version bump, no fixture regeneration. The
landing is: Phase-A numbers + verdict in `docs/results.md`, sharpened
named residual in `docs/status.md` — which element(s) survive as the
carrier with their measured `s` values, and the next discriminating
measurement (pre-registered candidate: per-pin OpenSTA *activity*
probe on a deterministic SCC-pin sample via the committed
`pico_act_probe.tcl` pattern inside the librelane container —
`get_property <pin> activity` yields `<density/s> <P(1)> <source>`;
extending it past the current 11 pins would produce the first
per-pin activity golden). `cargo test --workspace --profile verify` +
clippy still run green (trivially — no code moved — but run them to
prove the tree is clean).

## Files

Implementation touches, conditional on verdict:

- `crates/grus-eda-core/src/activity.rs` — the one bounded change.
- `crates/grus-eda-core/src/power.rs` — only if a new diagnostic is
  unavoidable (avoid).
- `crates/grus-eda-core/tests/` — golden re-pins with prove-red, only
  if the change moves a microbench/gcd golden.
- `tests/designs/gcd/`, `tests/designs/picorv32/` — regenerated
  `*.irdrop.voltage.ours.*.csv` / `*.irdrop.summary.ours.json` **only**
  if the feed moved (Phase B); never touched by Phase A or by a
  measurement-only landing.
- `Cargo.toml`, `Cargo.lock` — patch bump, Phase B output change only.
- `docs/results.md` — always. `docs/status.md` — residual text.
  `docs/roadmap.md` — only if N8 text changes.
- `kurena/tasks/n7-model-semantics/design/` — verdict recorded in
  `decision.md`.
