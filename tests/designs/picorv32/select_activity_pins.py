#!/usr/bin/env python3
"""Deterministic pin-sample selection for the picorv32 per-pin OpenSTA
activity golden (design/sampling.md).

Reads the `GRUS_MODEL_DUMP` artifacts (`<prefix>.census.tsv`,
`<prefix>.summary.txt`, `<prefix>.nets.tsv`) and emits two files:

  --out   pico_act_pins.tsv           committed probe manifest
  --ours  picorv32.activity.ours.tsv  committed ours-side record

Selection rule (sampling.md section 2): five strata over the giant
sequential-feedback SCC plus an out-of-SCC propagated control —

  sm_comb_rho_pos   giant SCC, comb, still_moving, rho > 0     target 12
  sm_comb_rho_zero  giant SCC, comb, still_moving, rho = 0     target 12
  sm_seq            giant SCC, seq,  still_moving              target  8
  cv_scc            giant SCC, still_moving = 0                target  8
                    (4 comb + 4 seq; a half short of 4 lets the
                    other exceed 4 up to the stratum total)
  ctrl_outside      propagated, cell-driven, outside the giant    target  8
                    SCC (non-giant candidates + acyclic nets;
                    4 comb-driven + 4 seq-driven, same rule)

Within a stratum: drop driver pins containing DEF-escape/Tcl
metacharacters, sort by (topo_level, net) for comb rows and (net,)
for seq/control rows, then take evenly spaced quantiles
floor(j*n/k). A giant-SCC stratum short of target fills from the
same stratum outside the giant SCC (still in_set candidates).

Everything is deterministic: sorted iteration only, no PRNG, no
wall-clock input. `--check` re-derives both outputs from the dump and
compares them to the committed files — the `# generated`/`# dump`
provenance comment lines are exempt (they legitimately differ across
regenerations); every data row and every data-derived comment must
match byte-for-byte.
"""

import argparse
import datetime
import sys
from pathlib import Path

# driver_pin characters that break the DEF-escape/Tcl boundary or the
# TSV/probe column contract (sampling.md section 2.3.1).
UNSAFE_PIN_CHARS = set("\\ ;()#[]")

STRATUM_ORDER = [
    "ctrl_outside",
    "cv_scc",
    "sm_comb_rho_pos",
    "sm_comb_rho_zero",
    "sm_seq",
]

TOPO_SENTINEL = 4294967295  # u32::MAX emitted by the census dump


def read_kv(path):
    """summary.txt: `key\\tvalue` rows, `#` comments skipped."""
    out = {}
    for line in Path(path).read_text().splitlines():
        if not line or line.startswith("#"):
            continue
        k, _, v = line.partition("\t")
        out[k] = v
    return out


def read_tsv(path):
    """Header-keyed rows from a .tsv dump file."""
    lines = Path(path).read_text().splitlines()
    header = lines[0].split("\t")
    rows = []
    for line in lines[1:]:
        if line:
            rows.append(dict(zip(header, line.split("\t"))))
    return rows


def safe_pin(driver_pin):
    return not any(c in UNSAFE_PIN_CHARS for c in driver_pin)


def quantile_pick(sorted_rows, k):
    """Evenly spaced picks: indices floor(j*n/k), j = 0..k-1; all rows
    when the pool does not reach k."""
    n = len(sorted_rows)
    if n <= k:
        return list(sorted_rows)
    return [sorted_rows[(j * n) // k] for j in range(k)]


def select(primary, fallback, k, key):
    """Pick up to k rows: quantiles over `primary` when it reaches k,
    else all of `primary` plus quantiles over `fallback` for the
    deficit. Returns (picks, stats)."""
    primary = sorted(primary, key=key)
    fallback = sorted(fallback, key=key)
    stats = {"primary": len(primary), "fallback": len(fallback)}
    if len(primary) >= k:
        return quantile_pick(primary, k), stats
    picks = list(primary)
    deficit = k - len(picks)
    if deficit > 0 and fallback:
        picks += quantile_pick(fallback, min(deficit, len(fallback)))
    stats["shortfall"] = k - len(picks)
    return picks, stats


def comb_key(row):
    # topo_level sentinel sorts last; net id breaks ties.
    return (int(row["topo_level"]), int(row["net"]))


def net_key(row):
    return (int(row["net"]),)


def topo_out(topo):
    return "-" if topo in ("-", str(TOPO_SENTINEL)) else topo


def manifest_row(pin, n, net_name, kind, stratum, sm, rho, topo, scc_size):
    return "\t".join(
        [pin, str(n), net_name, kind, stratum, sm, rho, topo_out(topo), scc_size]
    )


def ours_row(pin, net_name, kind, stratum, sm, rho, topo, prob_one, density, origin):
    return "\t".join(
        [
            pin, net_name, kind, stratum, sm, rho, topo_out(topo),
            prob_one, density, origin,
        ]
    )


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--dump", required=True, help="GRUS_MODEL_DUMP prefix")
    ap.add_argument("--out", required=True, help="manifest output path")
    ap.add_argument("--ours", required=True, help="ours TSV output path")
    ap.add_argument(
        "--check",
        action="store_true",
        help="re-derive and compare against the committed --out/--ours",
    )
    args = ap.parse_args()

    prefix = Path(args.dump)
    census = read_tsv(f"{prefix}.census.tsv")
    summary = read_kv(f"{prefix}.summary.txt")
    nets = {int(r["net"]): r for r in read_tsv(f"{prefix}.nets.tsv")}

    giant_id = int(summary["giant_scc_id"])
    giant = lambda r: int(r["scc_id"]) == giant_id  # noqa: E731

    name_drops = 0
    stats = {}

    def safe_census(rows):
        nonlocal name_drops
        kept, dropped = [], 0
        for r in rows:
            if safe_pin(nets[int(r["net"])]["driver_pin"]):
                kept.append(r)
            else:
                dropped += 1
        name_drops += dropped
        return kept

    def census_stratum(name, filt, k, key):
        """Giant-SCC candidates matching `filt`, fallback = the same
        filter outside the giant SCC (still in_set)."""
        prim = safe_census([r for r in census if giant(r) and filt(r)])
        all_prim = [r for r in census if giant(r) and filt(r)]
        fb = safe_census([r for r in census if not giant(r) and filt(r)])
        picks, st = select(prim, fb, k, key)
        st["pool_total"] = len(all_prim) + len(
            [r for r in census if not giant(r) and filt(r)]
        )
        stats[name] = st
        return picks

    sm_pos = lambda r: r["kind"] == "comb" and int(r["still_moving"]) == 1 and int(r["rho"]) > 0
    sm_zero = lambda r: r["kind"] == "comb" and int(r["still_moving"]) == 1 and int(r["rho"]) == 0
    sm_seq_f = lambda r: r["kind"] == "seq" and int(r["still_moving"]) == 1

    picks = {}
    picks["sm_comb_rho_pos"] = census_stratum("sm_comb_rho_pos", sm_pos, 12, comb_key)
    picks["sm_comb_rho_zero"] = census_stratum("sm_comb_rho_zero", sm_zero, 12, comb_key)
    picks["sm_seq"] = census_stratum("sm_seq", sm_seq_f, 8, net_key)

    # cv_scc: converged in_set candidates, 4 comb + 4 seq; a half short
    # of 4 lets the other exceed 4 up to the stratum total of 8.
    cv_f = lambda r: int(r["still_moving"]) == 0
    cv_prim = safe_census([r for r in census if giant(r) and cv_f(r)])
    cv_fb = safe_census([r for r in census if not giant(r) and cv_f(r)])
    comb_p, comb_s = select(
        [r for r in cv_prim if r["kind"] == "comb"],
        [r for r in cv_fb if r["kind"] == "comb"],
        4, comb_key,
    )
    seq_p, seq_s = select(
        [r for r in cv_prim if r["kind"] == "seq"],
        [r for r in cv_fb if r["kind"] == "seq"],
        4, net_key,
    )
    if len(comb_p) < 4 and len(seq_p) == 4:
        seq_p, seq_s = select(
            [r for r in cv_prim if r["kind"] == "seq"],
            [r for r in cv_fb if r["kind"] == "seq"],
            8 - len(comb_p), net_key,
        )
    elif len(seq_p) < 4 and len(comb_p) == 4:
        comb_p, comb_s = select(
            [r for r in cv_prim if r["kind"] == "comb"],
            [r for r in cv_fb if r["kind"] == "comb"],
            8 - len(seq_p), comb_key,
        )
    picks["cv_scc"] = comb_p + seq_p
    stats["cv_scc"] = {"comb": comb_s, "seq": seq_s}

    # ctrl_outside: propagated cell-driven nets outside the giant SCC —
    # non-giant in_set candidates (small SCCs) plus acyclic/Kahn-
    # resolved nets absent from the census. Amended pool (sampling.md
    # section 2.1): picorv32 has exactly one acyclic propagated net, so
    # the non-giant candidates carry the stratum. No SCC notion for the
    # acyclic row — shortfall just shrinks.
    census_by_net = {int(r["net"]): r for r in census}
    control_all = [
        r
        for n, r in sorted(nets.items())
        if r["origin"] == "propagated"
        and r["driver_kind"] in ("comb", "seq")
        and "/" in r["driver_pin"]
        and (n not in census_by_net or not giant(census_by_net[n]))
    ]
    ctl = []
    for r in control_all:
        if safe_pin(r["driver_pin"]):
            ctl.append(r)
        else:
            name_drops += 1
    ccomb, ccomb_s = select(
        [r for r in ctl if r["driver_kind"] == "comb"], [], 4, net_key
    )
    cseq, cseq_s = select(
        [r for r in ctl if r["driver_kind"] == "seq"], [], 4, net_key
    )
    if len(ccomb) < 4 and len(cseq) == 4:
        cseq, cseq_s = select(
            [r for r in ctl if r["driver_kind"] == "seq"], [], 8 - len(ccomb), net_key
        )
    elif len(cseq) < 4 and len(ccomb) == 4:
        ccomb, ccomb_s = select(
            [r for r in ctl if r["driver_kind"] == "comb"], [], 8 - len(cseq), net_key
        )
    picks["ctrl_outside"] = ccomb + cseq
    stats["ctrl_outside"] = {"comb": ccomb_s, "seq": cseq_s}

    # ---- emit ---------------------------------------------------------
    rows = []  # (stratum, pin, manifest_line, ours_line)
    for stratum in STRATUM_ORDER:
        for r in picks[stratum]:
            if stratum == "ctrl_outside":
                n = int(r["net"])
                pin = r["driver_pin"]
                kind = r["driver_kind"]
                nr = nets[n]
                # Candidate rows carry their census context; the acyclic
                # row (absent from census.tsv) prints `-`.
                cr = census_by_net.get(n)
                if cr is not None:
                    sm = cr["still_moving"]
                    rho = cr["rho"] if kind == "comb" else "-"
                    topo, scc_size = cr["topo_level"], cr["scc_size"]
                else:
                    sm = rho = topo = scc_size = "-"
                rows.append(
                    (
                        stratum,
                        pin,
                        manifest_row(pin, n, nr["net_name"], kind, stratum, sm, rho, topo, scc_size),
                        ours_row(
                            pin, nr["net_name"], kind, stratum, sm, rho, topo,
                            nr["prob_one"], nr["eff_toggles_rate"], nr["origin"],
                        ),
                    )
                )
            else:
                n = int(r["net"])
                nr = nets[n]
                pin = nr["driver_pin"]
                kind = r["kind"]
                sm, rho = r["still_moving"], (r["rho"] if kind == "comb" else "-")
                rows.append(
                    (
                        stratum,
                        pin,
                        manifest_row(
                            pin, n, nr["net_name"], kind, stratum, sm, rho,
                            r["topo_level"], r["scc_size"],
                        ),
                        ours_row(
                            pin, nr["net_name"], kind, stratum, sm, rho, r["topo_level"],
                            nr["prob_one"], nr["eff_toggles_rate"], nr["origin"],
                        ),
                    )
                )

    rows.sort(key=lambda t: (t[0], t[1]))
    pins = [t[1] for t in rows]
    if len(set(pins)) != len(pins):
        sys.exit("duplicate pin in manifest — selection bug")

    manifest_lines = [
        "pin\tnet\tnet_name\tkind\tstratum\tstill_moving\trho\ttopo_level\tscc_size"
    ]
    ours_lines = [
        "pin\tnet_name\tkind\tstratum\tstill_moving\trho\ttopo_level\tprob_one\tdensity\torigin"
    ]
    for _s, _p, m, o in rows:
        manifest_lines.append(m)
        ours_lines.append(o)

    footer = [
        f"# generated: {datetime.date.today().isoformat()}",
        f"# dump: {args.dump}",
        f"# giant_scc_id: {giant_id}  giant_scc_size: {summary['giant_scc_size']}",
        f"# name_filter_drops: {name_drops}",
    ]
    for s in STRATUM_ORDER:
        st = stats[s]
        n_picked = sum(1 for t in rows if t[0] == s)
        if "comb" in st:
            footer.append(
                f"# stratum {s}: comb pool={st['comb'].get('primary', 0)}+"
                f"fb{st['comb'].get('fallback', 0)} "
                f"seq pool={st['seq'].get('primary', 0)}+fb{st['seq'].get('fallback', 0)} "
                f"picked={n_picked}"
            )
        else:
            footer.append(
                f"# stratum {s}: pool={st.get('primary', 0)}+fb{st.get('fallback', 0)} "
                f"shortfall={st.get('shortfall', 0)} picked={n_picked}"
            )
    manifest_lines += footer
    ours_lines += footer

    manifest_text = "\n".join(manifest_lines) + "\n"
    ours_text = "\n".join(ours_lines) + "\n"

    if args.check:
        ok = True
        for path, text in ((args.out, manifest_text), (args.ours, ours_text)):
            committed = Path(path).read_text()

            def strip_prov(t):
                return "\n".join(
                    l
                    for l in t.splitlines()
                    if not l.startswith("# generated") and not l.startswith("# dump")
                ) + "\n"

            if strip_prov(committed) != strip_prov(text):
                print(f"CHECK FAIL: {path} differs from re-derivation", file=sys.stderr)
                ok = False
        if not ok:
            sys.exit(1)
        print("check clean: manifest + ours re-derive identically")
        return

    Path(args.out).write_text(manifest_text)
    Path(args.ours).write_text(ours_text)
    print(f"wrote {args.out} ({len(rows)} pins) and {args.ours}")


if __name__ == "__main__":
    main()
