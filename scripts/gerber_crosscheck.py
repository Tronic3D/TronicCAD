#!/usr/bin/env python3
"""Compares what TronicCAD's own Gerber and Excellon reader understands with
gerbonara, a third-party library sharing no code with TronicCAD.

The own reader's view comes as JSON from
`cargo run -p tronic-gerber --example summary -- <directory>`.
Development tool only, not part of the product:
    python scripts/gerber_crosscheck.py <directory> <own.json>
"""
import json
import sys
import warnings
from pathlib import Path

from gerbonara import ExcellonFile, GerberFile
from gerbonara.graphic_objects import Arc, Flash, Line, Region
from gerbonara.utils import MM

directory = Path(sys.argv[1])
own = json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))
errors = []


def key(*values):
    return tuple(round(v, 3) + 0.0 for v in values)


for path in sorted(directory.iterdir()):
    if path.suffix not in (".gbr", ".drl"):
        continue
    mine = own.get(path.name)
    if mine is None or "error" in mine:
        errors.append(f"{path.name}: own reader {mine}")
        continue
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", SyntaxWarning)
        if path.suffix == ".drl":
            theirs = ExcellonFile.open(path)
            holes = sorted(key(o.x, o.y, o.tool.diameter) for o in theirs.drills() if o.unit == MM)
            if holes != sorted(key(*h) for h in mine["holes"]):
                errors.append(f"{path.name}: holes differ ({len(holes)} against {len(mine['holes'])})")
            # A slot by its two ends, in either order, and its width.
            slots = sorted((*sorted([key(o.x1, o.y1), key(o.x2, o.y2)]), *key(o.tool.diameter)) for o in theirs.slots() if o.unit == MM)
            if slots != sorted((*sorted([key(*a), key(*b)]), *key(d)) for a, b, d in mine["slots"]):
                errors.append(f"{path.name}: slots differ ({len(slots)} against {len(mine['slots'])})")
            if len(holes) + len(slots) != len(theirs.objects):
                errors.append(f"{path.name}: objects that are neither hole nor slot, or not in millimetres")
            print(f"{'FAIL ' if any(e.startswith(path.name) for e in errors) else 'ok   '} {path.name}: {len(holes)} holes, {len(slots)} slots")
            continue
        theirs = GerberFile.open(path, override_settings=None)
    flashes = sorted(key(o.x, o.y) for o in theirs.objects if isinstance(o, Flash))
    lines = sorted(key(o.x1, o.y1, o.x2, o.y2) for o in theirs.objects if isinstance(o, Line))
    arcs = [o for o in theirs.objects if isinstance(o, Arc)]
    regions = [o for o in theirs.objects if isinstance(o, Region)]
    if flashes != sorted(key(*f) for f in mine["flashes"]):
        errors.append(f"{path.name}: flashes differ ({len(flashes)} against {len(mine['flashes'])})")
    if not arcs and lines != sorted(key(*a, *b) for a, b in mine["lines"]):
        errors.append(f"{path.name}: lines differ ({len(lines)} against {len(mine['lines'])})")
    dark = sum(1 for r in regions if r.polarity_dark)
    clear = len(regions) - dark
    if (dark, clear) != (mine["dark_regions"], mine["clear_regions"]):
        errors.append(f"{path.name}: regions differ ({dark}/{clear} against {mine['dark_regions']}/{mine['clear_regions']})")
    print(f"ok    {path.name}" if not any(e.startswith(path.name) for e in errors) else f"FAIL  {path.name}")

for error in errors:
    print("FAIL  " + error)
print("Both readers agree" if not errors else f"{len(errors)} differences")
sys.exit(1 if errors else 0)
