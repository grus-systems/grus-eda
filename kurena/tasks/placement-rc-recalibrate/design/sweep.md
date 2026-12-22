# placement-rc-recalibrate — refined-sweep audit design (revision 2)

No sweep is re-run. The committed fine-grid JSONL already contains
every scored point; this step turns it into an auditable table and
fills the one missing STA leg (the strict argmin) through the
existing gitignored emit path.

## Definitions (state verbatim in the shard)

- **Case-score term** for case `c` at `(α, κ)`:
  `|ln median| + |ln total|` on `routed_cap_pf / (α·w_pf + κ·c_pf)`,
  exactly `_case_score`'s per-case body in
  `tests/designs/emit_placement_tree_probe.py`.
- **Committed score**: mean of the four case terms over
  {`gcd`, `picorv32`, `jpeg.ours`, `jpeg.ref`} — unchanged.
- **Worst case term**: `max` of the four case terms. This is the
  minimax criterion used for the non-argmin shipment decision; the
  shard must use this definition for the old point, ridge top,
  argmin, and shipped point alike.

Deriving per-case terms uses the committed helpers only:

```bash
python3 - <<'PY'
import json, math, sys
from pathlib import Path
sys.path.insert(0, "tests/designs")
import emit_placement_tree_probe as probe

cases = probe._load_joined_cases()
rows = [json.loads(l) for l in Path(
    "tests/designs/gcd/runs/placement-tree-probe/"
    "calibration.pd.sweep.fine.jsonl").open()]
rows.sort(key=lambda r: r["score"])

def terms(alpha, kappa):
    out = {}
    for case, recs in cases.items():
        est, routed = [], []
        for r in recs:
            c = r["ctors"]["pd"]
            if c["w_pf"] is None or r["routed_cap_pf"] is None:
                continue
            e = alpha * c["w_pf"] + kappa * c["c_pf"]
            if e <= 0 or r["routed_cap_pf"] <= 0:
                continue
            est.append(e)
            routed.append(r["routed_cap_pf"])
        st = probe._ratio_stats(est, routed)
        out[case] = (abs(math.log(st["median"]))
                     + abs(math.log(st["total"]))) if st else float("inf")
    return out

for i, r in enumerate(rows[:15], 1):
    t = terms(r["alpha"], r["kappa"])
    worst_case, worst = max(t.items(), key=lambda kv: kv[1])
    print(f"{i:2d} a={r['alpha']} k={r['kappa']} "
          f"score={r['score']:.9f} worst={worst:.6f} ({worst_case})")
PY
```

Record the command and the table in the shard. Also evaluate the
old point `(1.4, 3e-5)`, the score #2 `(1.014, 5.56e-5)`, the strict
argmin `(1.076, 5.9e-5)`, and the shipped `(1.04, 5.7e-5)` explicitly
so every row in the tie-break table has score + worst-case term.

Expected output (verified during planning by running exactly this
snippet against the committed helpers and the gitignored fine JSONL —
re-run it and paste the fresh table into the shard; treat any
difference as a stop-and-check, not something to hand-edit):

| rank | (α, κ) | score | worst case term | worst case |
|---:|---|---:|---:|---|
| 1 | (1.076, 5.9e-5) argmin | 0.138323286 | 0.229083 | jpeg.ours |
| 2 | (1.014, 5.56e-5) | 0.138323329 | 0.205175 | jpeg.ref |
| 3 | (1.026, 5.62e-5) | 0.138323585 | 0.182535 | jpeg.ref |
| 4 | (1.07, 5.86e-5) | 0.138323803 | 0.216827 | jpeg.ours |
| 5 | (1.048, 5.74e-5) | 0.138323907 | 0.175354 | jpeg.ours |
| 6 | (1.054, 5.78e-5) | 0.138324208 | 0.187861 | jpeg.ours |
| 7 | (1.036, 5.68e-5) | 0.138324895 | 0.162346 | jpeg.ref |
| 8 | (1.08, 5.92e-5) | 0.138325389 | 0.236219 | jpeg.ours |
| 9 | (1.018, 5.58e-5) | 0.138325416 | 0.197605 | jpeg.ref |
| 10 | (1.032, 5.66e-5) | 0.138325515 | 0.169786 | jpeg.ref |
| **11** | **(1.04, 5.7e-5) shipped** | **0.138325519** | **0.160623** | **jpeg.ours** |
| 12 | (1.066, 5.84e-5) | 0.138325551 | 0.209629 | jpeg.ours |
| 13 | (1.058, 5.8e-5) | 0.138325593 | 0.195148 | jpeg.ours |
| 14 | (1.062, 5.82e-5) | 0.138325618 | 0.202402 | jpeg.ours |
| 15 | (1.022, 5.6e-5) | 0.138325759 | 0.190061 | jpeg.ref |

Explicit-point terms (same run): old `(1.4, 3e-5)` worst **0.209677
(picorv32)** — terms gcd 0.0601 / picorv32 0.2097 / jpeg.ours 0.1316 /
jpeg.ref 0.1858, so the shard's "~0.186" was the jpeg.ref term, not
the four-surface worst; score #2 worst **0.205175 (jpeg.ref)**;
argmin worst **0.229083 (jpeg.ours)**; shipped worst
**0.160623 (jpeg.ours)** — the minimum across the published ridge
top, which is the minimax rationale for the non-argmin ship.

## Top-15 audit table (shard)

Publish the fine-grid top-15 as score audit only: rank, `(α, κ)`,
score, worst-case term + case. Mark the strict argmin, the shipped
point, and the score #2. Do **not** put STA columns in this table —
STA exists only for the three emitted candidates below, and jpeg has
no STA leg at all.

## Emitting and STA'ing the strict argmin

`placement_tree_probe_emit` reads `calibration.json`'s `pd` entry per
design and writes `<design>.pd.placement.spef`; `cmd_sta` then diffs
that SPEF against routed truth. Both are gitignored under
`tests/designs/<design>/runs/placement-tree-probe/`. No production
or probe code changes are needed.

1. **Preconditions**
   - Release artifacts built: `cargo build --release -p grus-eda`
     and the release test binary
     (`cargo test --release -p grus-eda-core --no-run`).
   - Probe inputs present: `joined.*.jsonl`,
     `calibration.pd.sweep.fine.jsonl`, placed DEFs/SDCs, routed
     SPEFs (same set the original run used — do not regenerate).
2. **Preserve shipped-fit STA summaries.** The current
   `sta.<design>.pd.json` files are the shipped-fit `(1.04, 5.7e-5)`
   measurements. Copy them aside before the argmin run, e.g.
   `sta.gcd.pd.shipped-fit.json` and
   `sta.picorv32.pd.shipped-fit.json` (gitignored names are free).
3. **Back up `calibration.json` ×3**
   (`tests/designs/{gcd,picorv32,jpeg}/runs/placement-tree-probe/
   calibration.json`) to `calibration.json.pre-argmin-audit`.
4. **Point `pd` at the argmin** in all three files (keep the other
   ctor entries untouched):

   ```bash
   python3 - <<'PY'
   import json
   from pathlib import Path
   for d in ("gcd", "picorv32", "jpeg"):
       p = Path(f"tests/designs/{d}/runs/placement-tree-probe/calibration.json")
       cal = json.loads(p.read_text())
       cal["pd"] = {"alpha": 1.076, "kappa": 5.9e-5,
                    "score": 0.13832328602057556}
       p.write_text(json.dumps(cal, indent=2, sort_keys=True) + "\n")
   PY
   ```

5. **Emit**: `cargo test --release -p grus-eda-core
   placement_tree_probe_emit -- --ignored --nocapture`. This writes
   `pd` SPEFs at the argmin and `pd-shipped` at `CALIBRATED`
   (already the shipped fit — do not use it as the old-constants
   leg; the pre-flip `pd-shipped` JSONs from the original run remain
   the `(1.4, 3e-5)` evidence).
6. **STA the argmin**: `python3
   tests/designs/emit_placement_tree_probe.py sta gcd pd` and `sta
   picorv32 pd`. Capture `endpoint_join.delta_max_slack_ns`
   median/mean/p90 from the printed output and the rewritten
   `sta.<design>.pd.json`.
7. **Restore** `calibration.json` ×3 from the `.pre-argmin-audit`
   backups. Optionally re-run `placement_tree_probe_emit` to leave
   the gitignored `pd` SPEFs at the shipped fit again — if you do,
   do **not** re-run `sta`, or it will overwrite the argmin summary.
   The argmin measurement remains auditable through the preserved
   `sta.<design>.pd.json` `inputs.ctor_spef.sha256` and the shard
   table.

## Tie-break table (shard)

Three emitted candidates, no blank cells:

| point | score | worst case term | picorv32 STA Δslack med | gcd STA Δslack med |
|---|---:|---:|---:|---:|
| (1.076, 5.9e-5) strict argmin | 0.138323286 | 0.229083 (jpeg.ours) | **new measurement** | **new measurement** |
| (1.014, 5.56e-5) score #2 | 0.138323329 | 0.205175 (jpeg.ref) | existing 0.2038 ns | existing +0.0021 ns |
| **(1.04, 5.7e-5) shipped** | 0.138325519 | 0.160623 (jpeg.ours) | existing 0.144971 ns | existing −0.004191 ns |

State explicitly which points were emitted/STA'd: the strict argmin,
the score #2, and the shipped box winner. If mean/p90 are cheap to
add for the argmin-vs-shipped pair, include them in prose; the
median columns are the required audit surface.

## Decision rule

- Shipped constants remain `(1.04, 5.7e-5)`; this follow-up does not
  change them.
- If the argmin STA leg contradicts the recorded rationale (e.g. it
  also lands on the ~0.145 ns picorv32 level *and* the minimax
  worst-case advantage is the only remaining reason), rewrite the
  justification to rest on the defined worst-case term — do not
  leave the "only candidate" phrasing if it is no longer true.
- If the argmin is better on committed score **and** on the STA
  guardrails, stop and escalate: that would mean the non-argmin ship
  needs re-review, which is outside a docs-only follow-up.
