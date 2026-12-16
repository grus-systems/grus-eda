#!/usr/bin/env python3
"""Structural Liberty patcher for the sta_edge/min_period fixture.

Reads the unmodified sky130_fd_sc_hd tt_025C_1v80 library and writes a
patched copy carrying synthetic `min_period` pin attributes and
`timing_type : "minimum_period"` arcs on three cells:

  sky130_fd_sc_hd__dfxtp_1  pin ("CLK")
  sky130_fd_sc_hd__dfrtn_1  pin ("CLK_N")
  sky130_fd_sc_hd__dlxtn_1  pin ("GATE_N")

Cell and pin blocks are located by brace-depth matching — no fixed
line numbers. The script exits nonzero with a stderr message when an
expected cell/pin is absent or ambiguous, or when the number of
inserted attributes/arcs differs from the variant spec.

Usage: patch_min_period.py --lib <in.lib> --variant <name> --out <out.lib>
"""

import argparse
import re
import sys

CELL_PREFIX = "sky130_fd_sc_hd__"

# arc: {"rise": v, "fall": v, "when": "expr"} — at least one of rise/fall.
# attr: pin-level `min_period : <v>;` value, or None to omit it.
MAIN = {
    "dfxtp_1": {
        "pin": "CLK",
        "attr": 0.700,
        "arcs": [
            {"rise": 0.950, "when": "!D"},
            {"rise": 0.900, "when": "D"},
        ],
    },
    "dfrtn_1": {
        "pin": "CLK_N",
        "attr": 1.100,
        "arcs": [
            {"fall": 1.300, "when": "D"},
            {"fall": 1.500, "when": "!D"},
        ],
    },
    "dlxtn_1": {
        "pin": "GATE_N",
        "attr": 2.000,
        "arcs": [
            {"rise": 2.950, "when": "!D"},
            {"rise": 2.900, "when": "D"},
            {"rise": 2.850, "when": "!D"},
        ],
    },
}

VARIANTS = {
    "main": MAIN,
    # dfrtn_1 keeps its fall-only arcs but loses the pin attribute:
    # measures whether the row disappears without the attr fallback.
    "noattr": {
        **MAIN,
        "dfrtn_1": {**MAIN["dfrtn_1"], "attr": None},
    },
    # dfxtp_1's two rise arcs collapse into one arc carrying both a
    # rise and a fall table: measures which table is reported.
    "both": {
        **MAIN,
        "dfxtp_1": {
            **MAIN["dfxtp_1"],
            "arcs": [{"rise": 0.900, "fall": 1.300, "when": "D"}],
        },
    },
    # No min_period attributes anywhere: isolates "arcs alone produce
    # rows" from "the attribute creates the check".
    "arcs": {
        cell: {**spec, "attr": None} for cell, spec in MAIN.items()
    },
}


def fail(msg):
    sys.stderr.write(f"patch_min_period: {msg}\n")
    sys.exit(1)


def matching_brace(text, open_idx):
    """Return the index of the '}' matching the '{' at open_idx.

    Brace counting ignores braces inside double-quoted strings.
    """
    depth = 0
    in_str = False
    esc = False
    for i in range(open_idx, len(text)):
        c = text[i]
        if in_str:
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == '"':
                in_str = False
            continue
        if c == '"':
            in_str = True
        elif c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return i
    fail("unbalanced braces in library")


def find_cell_span(text, cell_name):
    """Locate `cell ("<cell_name>") { ... }`; return (open, close) of the
    cell body braces. Fails on zero or multiple matches."""
    full = CELL_PREFIX + cell_name
    pat = re.compile(r'cell\s*\(\s*"' + re.escape(full) + r'"\s*\)\s*\{')
    matches = list(pat.finditer(text))
    if not matches:
        fail(f'cell ("{full}") not found')
    if len(matches) > 1:
        fail(f'cell ("{full}") is ambiguous ({len(matches)} matches)')
    m = matches[0]
    open_idx = text.index("{", m.start())
    close_idx = matching_brace(text, open_idx)
    return open_idx, close_idx


def find_pin_close(text, cell_open, cell_close, pin_name):
    """Locate `pin ("<pin_name>") { ... }` directly inside the cell span;
    return the index of the pin block's closing '}'."""
    # (?<![A-Za-z_]) keeps `pg_pin ("...")` from matching `pin ("...")`.
    pat = re.compile(
        r'(?<![A-Za-z_])pin\s*\(\s*"' + re.escape(pin_name) + r'"\s*\)\s*\{'
    )
    matches = [
        m for m in pat.finditer(text, cell_open, cell_close)
    ]
    if not matches:
        fail(f'pin ("{pin_name}") not found inside cell span')
    if len(matches) > 1:
        fail(f'pin ("{pin_name}") is ambiguous ({len(matches)} matches)')
    m = matches[0]
    open_idx = text.index("{", m.start())
    return matching_brace(text, open_idx)


def render_constraint(kind, value):
    return (
        f"                {kind}_constraint(scalar) {{\n"
        f'                    values("{value:.3f}");\n'
        "                }"
    )


def render_arc(arc, pin_name):
    lines = ["            timing () {"]
    lines.append('                related_output_pin : "Q";')
    lines.append(f'                related_pin : "{pin_name}";')
    if "rise" in arc:
        lines.append(render_constraint("rise", arc["rise"]))
    if "fall" in arc:
        lines.append(render_constraint("fall", arc["fall"]))
    lines.append('                sim_opt : "runlvl=5 accurate=1";')
    lines.append('                timing_type : "minimum_period";')
    when = arc.get("when")
    if when is not None:
        lines.append(f'                when : "{when}";')
    lines.append("            }")
    return "\n".join(lines)


def pin_insert_pos(text, pin_close):
    """Position where inserted lines go: start of the whitespace run
    preceding the pin block's closing '}', so the '}' keeps its own
    line and indentation."""
    i = pin_close - 1
    while i >= 0 and text[i] in " \t":
        i -= 1
    if i < 0 or text[i] != "\n":
        fail("pin block closing brace is not on its own line")
    return i + 1


def patch(text, variant):
    """Apply the variant spec; return (patched_text, per-pin summaries)."""
    specs = VARIANTS[variant]
    # Collect (insert_pos, text) pairs first; positions refer to the
    # original text and are applied in one pass so earlier insertions
    # cannot shift later ones.
    insertions = []
    summaries = []
    for cell_name in sorted(specs):
        spec = specs[cell_name]
        pin_name = spec["pin"]
        cell_open, cell_close = find_cell_span(text, cell_name)
        pin_close = find_pin_close(text, cell_open, cell_close, pin_name)

        lines = []
        if spec["attr"] is not None:
            lines.append(f"            min_period : {spec['attr']:.3f};")
        for arc in spec["arcs"]:
            lines.extend(render_arc(arc, pin_name).split("\n"))
        insertions.append((pin_insert_pos(text, pin_close), "".join(l + "\n" for l in lines)))

        attr_desc = (
            f"attr={spec['attr']:.3f}" if spec["attr"] is not None else "attr=-"
        )
        summaries.append(
            f"{CELL_PREFIX}{cell_name} pin ({pin_name}): "
            f"{attr_desc} arcs={len(spec['arcs'])}"
        )

    for pos, chunk in sorted(insertions, key=lambda t: -t[0]):
        text = text[:pos] + chunk + text[pos:]
    return text, summaries


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--lib", required=True, help="input Liberty file")
    ap.add_argument("--variant", required=True, choices=sorted(VARIANTS))
    ap.add_argument("--out", required=True, help="output Liberty file")
    args = ap.parse_args()

    with open(args.lib, "r") as f:
        text = f.read()

    patched, summaries = patch(text, args.variant)

    # Post-check: the number of inserted attributes and arcs must match
    # the variant spec exactly — a silent partial patch is a bug.
    spec = VARIANTS[args.variant]
    want_attrs = sum(1 for s in spec.values() if s["attr"] is not None)
    want_arcs = sum(len(s["arcs"]) for s in spec.values())
    got_attrs = len(re.findall(r"(?m)^            min_period : ", patched))
    got_arcs = len(re.findall(r'timing_type : "minimum_period"', patched))
    if got_attrs != want_attrs:
        fail(f"attr count {got_attrs} != expected {want_attrs}")
    if got_arcs != want_arcs:
        fail(f"arc count {got_arcs} != expected {want_arcs}")

    with open(args.out, "w") as f:
        f.write(patched)
    for line in summaries:
        print(line)


if __name__ == "__main__":
    main()
