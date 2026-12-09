# drt-met1-hull-penalty — run record

Phase-A arm-sweep record. Created during implementation; every
number below is re-derived by `tests/designs/met1_underuse_census.py`
(`--single-def`), `grus-eda drc --json`, or the emit log — never
hand-entered. Probe DEFs/logs/census/drc JSONs live under
`tests/designs/<d>/runs/drt-met1-hull-penalty/` (gitignored
measurement artifacts).

## 0. Artifact provenance (sha-verified)

| artifact | path | check |
|---|---|---|
| ours picorv32 DEF (cmp target) | `tests/designs/picorv32/picorv32.drt.ours.routed.def` | _filled during WP0_ |
| committed routed DEFs | `tests/designs/gcd/gcd.drt.ours.routed.def` + picorv32 ours DEF | sha/cmp vs reference JSONs |
| PDK | `~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/{techlef/…,lef/…}` | same paths as `generate_drt_ours.sh` |
| Phase-A patch | `runs/drt-met1-hull-penalty/phase-a.patch` | `git diff` verbatim, applied to working tree only |

Baseline pins (WP0): picorv32 {unrouted 1,814, met1 0.0970,
met2+ 0.8910, antenna 119, findings {met1.2:3, met3.6:1}=4};
gcd {unrouted 70, findings 0}; aes anchors {3,122 / 228,134 µm /
0.1056}.

## 1. Phase-A patch

_(verbatim diff + file list + test/clippy output land here)_

## 2. Inertness gate

| leg | design | result |
|---|---|---|
| masked sanity | gcd | _pending_ |
| masked control | picorv32 | _pending_ |
| masked control | aes | _pending_ |

## 3. Arm table

| design | arm | K | routed | unrouted | WL µm | met1 share | met2+ share | antenna | findings | route_ms | hull_masked | DEF sha256_16 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| gcd | masked | — | | | | | | | | | | |
| gcd | open | 0 | | | | | | | | | | |
| gcd | p8 | 8 | | | | | | | | | | |
| gcd | p32 | 32 | | | | | | | | | | |
| gcd | p128 | 128 | | | | | | | | | | |
| gcd | p512 | 512 | _conditional — decision.md §4 upward rule_ | | | | | | | | | |
| gcd | p4 | 4 | _conditional — decision.md §4 downward rule_ | | | | | | | | | |
| aes | masked | — | | | | | | | | | | |
| aes | open | 0 | | | | | | | | | | |
| aes | p8 | 8 | | | | | | | | | | |
| aes | p32 | 32 | | | | | | | | | | |
| aes | p128 | 128 | | | | | | | | | | |
| aes | p512 | 512 | _conditional — decision.md §4 upward rule_ | | | | | | | | | |
| aes | p4 | 4 | _conditional — decision.md §4 downward rule_ | | | | | | | | | |
| picorv32 | masked | — | | | | | | | | | | |
| picorv32 | open | 0 | | | | | | | | | | |
| picorv32 | p8 | 8 | | | | | | | | | | |
| picorv32 | p32 | 32 | | | | | | | | | | |
| picorv32 | p128 | 128 | | | | | | | | | | |
| picorv32 | p512 | 512 | _conditional — decision.md §4 upward rule_ | | | | | | | | | |
| picorv32 | p4 | 4 | _conditional — decision.md §4 downward rule_ | | | | | | | | | |

## 4. Verdict computation

G = max picorv32 met2+ share decrease across priced arms = _pending_.

```
verdict: _pending_
ship gate clauses per arm: _pending_
tie-break (if shipped): _pending_
extension rule (p512): _pending_
```

## 5. Runtimes

| leg | emit wall-clock | census | drc |
|---|---|---|---|
| _per leg_ | | | |

## 6. Ran vs pending

- _filled at completion_
