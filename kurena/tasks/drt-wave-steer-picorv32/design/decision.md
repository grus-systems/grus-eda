# decision — posture criteria (pre-registered; outcome filled by measurement)

This file fixes the criteria the measurement legs apply. The
posture outcome section at the bottom is written when the legs
complete — do not pre-fill it.

## 1. Ship posture — criteria, not a choice

`wave_steer` stays `false` (opt-in, `--wave-steer`) unless ALL of
`measurement.md` §5 hold on the picorv32 A/B. The gcd evidence
already fails the `route_ms` bound at shipped `ATTACH_BLOCK_PRICE`
(≥16×) — flipping the default on that basis alone is foreclosed;
only a swept `B*` that meets the bound on both designs reopens it.

- **Default-on**: every §5 criterion green, including
  `route_ms` ≤ ~1.5× OFF and census benefit. If it lands at a
  non-shipped `B*`, the `attach_block_price` default moves to `B*`
  in the same commit (pick recorded here + `docs/results.md`).
- **Opt-in (expected)**: any census benefit that fails a cost
  bound, benefit too small to justify a default change, or a
  sweep that finds no better price — numbers recorded either way.
  `ATTACH_BLOCK_PRICE` stays the shipped value unless §2's pick
  rule produced a justified `B*` *and* the card elects to ship it
  as the recommended (still opt-in) value.
- **Negative result**: ON leg infeasible at the §6 bound, or
  strictly worse census at prohibitive cost, or zero steer
  engagement (`steer_paid == steer_blocked == 0` on every
  iteration ⇒ offers uniform ⇒ mechanism inert on picorv32).
  Recorded with the same numbers; `--wave-steer` stays opt-in,
  bounded-cost variant stays the named follow-up.

## 2. Open questions for the implementation card

1. **Sweep set** `{4096, 16384, 65536, 1048576}` — downward
   explores the flood-radius/cost trade-off that killed the gcd
   default; 2^20 is one upper probe. Accept, or adjust after Leg
   G shows where gcd's ordering boundary sits?
2. **`GRUS_DRT_BLOCK_PRICE` env-driven sweep leg** (`api.md` §3)
   vs CLI-only confirm — accept the env knob confined to
   `#[ignore]`d measurement legs, or take the CLI fallback
   (census + route_ms, no probe)?
3. **Refactor `test_unrouted_probe_gcd_steer` onto `GCD_STEER_LEG`**
   — saves a duplicate steered gcd route when legs co-run; the
   route is bit-identical (same cfg/inputs), only the execution
   site changes. Accept?
4. **`attach_block_price` through `probe_unrouted`** — a `pub`
   signature change riding the same patch bump as `wave_steer`'s
   did. Required for probe/route mirror at non-default prices;
   alternatively defer and name "probe at B* unmeasured" a
   residual. Accept the plumbing now?

## 3. Fallback branch (pre-authorized)

If Leg ON exceeds the 48 h bound: kill, record partial iter
progress, then EITHER (a) run Leg C directly at the smallest gcd-
swept `B` that held census non-inferior (smaller B is the only
knob that shrinks the flood radius — the sole feasibility lever
in scope), OR (b) record the negative result if the gcd sweep
shows no such `B`. Pick at measurement time; record which branch
and why here.

## 4. Outcome (filled at measurement time)

- Posture: _TBD_
- picorv32 A/B: _TBD_
- Sweep pick `B*`: _TBD_
- Evidence pointers: `docs/results.md` entries, committed leg
  logs under `tests/designs/picorv32/`
