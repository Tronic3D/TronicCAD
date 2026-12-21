"""Reads TronicCAD's STEP files with an independent reader, Open CASCADE as
FreeCAD ships it, and checks them against what the writer meant to write:
valid closed solids, the board's extent and volume, and every hole with its
centre and radius to 0.01 mm.

    cargo run -p tronic-step --example crosscheck -- target/step-sample
    "C:/Program Files/FreeCAD 1.1/bin/freecadcmd.exe" scripts/step_crosscheck.py

FreeCAD takes further arguments as files to open, so the directory comes
from TRONICCAD_STEP_DIR, else it is target/step-sample in the repository.
"""
import json
import math
import os
import sys

import Part  # noqa: E402  (FreeCAD module)

TOLERANCE = 0.01


def fail(message):
    print("FAIL", message, flush=True)
    sys.exit(1)


def check(directory, case):
    path = os.path.join(directory, case["file"])
    shape = Part.Shape()
    shape.read(path)
    solids = shape.Solids
    if len(solids) != case["solids"]:
        fail(f"{case['file']}: {len(solids)} solids, expected {case['solids']}")
    for index, solid in enumerate(solids):
        if not solid.isValid() or not solid.isClosed() or solid.Volume <= 0:
            fail(f"{case['file']}: solid {index} is not a valid closed solid")
    x0, x1, y0, y1 = case["bbox"]
    t = case["thickness"]
    boards = [
        s for s in solids
        if abs(s.BoundBox.XMin - x0) < TOLERANCE and abs(s.BoundBox.XMax - x1) < TOLERANCE
        and abs(s.BoundBox.YMin - y0) < TOLERANCE and abs(s.BoundBox.YMax - y1) < TOLERANCE
        and abs(s.BoundBox.ZMin + t) < TOLERANCE and abs(s.BoundBox.ZMax) < TOLERANCE
    ]
    if len(boards) != 1:
        fail(f"{case['file']}: no solid with the board's extent {case['bbox']} and thickness {t}")
    board = boards[0]
    holes = case["holes"]
    slots = case["slots"]
    cut = sum(math.pi * r * r for _, _, r in holes)
    cut += sum(math.pi * r * r + 2 * r * math.dist((ax, ay), (bx, by)) for ax, ay, bx, by, r in slots)
    volume = (case["area"] - cut) * t
    if abs(board.Volume - volume) > max(1e-6 * volume, 1e-3):
        fail(f"{case['file']}: board volume {board.Volume:.4f}, expected {volume:.4f}")
    found = {}
    for face in board.Faces:
        surface = face.Surface
        if isinstance(surface, Part.Cylinder):
            key = (round(surface.Center.x, 2), round(surface.Center.y, 2))
            found.setdefault(key, surface.Radius)
    ends = [(x, y, r) for ax, ay, bx, by, r in slots for x, y in ((ax, ay), (bx, by))]
    for x, y, r in holes + ends:
        match = [k for k in found if abs(k[0] - x) < TOLERANCE and abs(k[1] - y) < TOLERANCE]
        if not match or abs(found[match[0]] - r) > TOLERANCE:
            fail(f"{case['file']}: hole at {x} / {y} with radius {r} not found")
    if len(found) != len(holes) + len(ends):
        fail(f"{case['file']}: {len(found)} holes and slot ends in the board, expected {len(holes) + len(ends)}")
    print(f"ok   {case['file']}: {len(solids)} solids, board {x1 - x0:.2f} x {y1 - y0:.2f} x {t} mm, {len(holes)} holes, {len(slots)} slots", flush=True)


def main():
    repo = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    directory = os.environ.get("TRONICCAD_STEP_DIR") or os.path.join(repo, "target", "step-sample")
    with open(os.path.join(directory, "expected.json"), encoding="utf-8") as handle:
        cases = json.load(handle)
    for case in cases:
        check(directory, case)
    print("all STEP files read back as written", flush=True)


main()
