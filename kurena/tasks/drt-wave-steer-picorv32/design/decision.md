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

- Posture: **opt-in confirmed** — `--wave-steer` stays default-off;
  `ATTACH_BLOCK_PRICE` stays `1<<16`. Census benefit is real
  (picorv32 −15.1 % unrouted nets) but `route_ms` 2.89× OFF fails
  the §5 ≤1.5× bound — the `iter_prov` tail is *equal* to OFF's
  (both flat at 378,248×7 on this build), so that criterion ties,
  not fails. §1 default-on fails on cost alone; no default flip.
- picorv32 A/B: ON 6,744/4,930/**1,814** unrouted vs OFF
  6,744/4,607/**2,137** (−323 nets, −15.1 %); unrouted pins
  3,188 vs 3,489; probe negotiation share 83.1 % vs 84.6 %
  (`neg_attach_stub` 1,077 vs 1,539, `neg_wave` 1,477 vs 1,312 —
  the attach↔wave frontier shift at scale). `route_ms`
  9,795,082 vs 3,392,226 same-session (**2.89×**); peak RSS
  938.8 MB vs 923.4 MB (+1.7 %). Full tables: `docs/results.md`
  2026-12-01 `drt-wave-steer-picorv32` Leg G/ON/OFF/S entries.
- Sweep pick `B*`: **65,536 — flat sweep, status quo.** gcd CLI
  legs at {4096, 16384, 65536, 1048576} all reproduce 199/70 with
  identical iter series and `route_ms` within −6.4 % to +2.2 % of
  control; `steer_paid`
  scales ∝B but the flood is structural (blocked set is
  price-invariant). No `B*≠65536`, so Leg C was skipped — Leg ON
  is the shipped-price confirm.
- Mechanism note for follow-ups: the cost is the hard iteration's
  all-`ATTACH_BLOCK_PRICE` frontier, concentrated in rare giant
  nets (picorv32 `net[4593]` 1,192,719 nodes → 1,157.5 s;
  `net[4958]` 1,853 nodes → 4,318.9 s — frontier flooding, not
  graph size). Bounded-surcharge/windowed steering remains the
  named follow-up; a smaller `B` does not shrink the flood radius.
- Evidence pointers: `docs/results.md` entries; raw leg logs
  `tests/designs/{gcd,picorv32}/runs/leg-*.log` (gitignored);
  Leg G reproduced the recorded gcd steered shape exactly
  (199/70, probe 40/40/4).
- §2 open questions resolved as implemented: sweep set accepted;
  env-knob sweep leg (§3 `GRUS_DRT_BLOCK_PRICE`) not needed — the
  flat sweep produced no `B*` to confirm; `GCD_STEER_LEG` refactor
  and `probe_unrouted` `attach_block_price` param accepted and
  landed.
