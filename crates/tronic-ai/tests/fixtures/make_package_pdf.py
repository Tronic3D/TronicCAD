"""Writes package-tables.pdf: a made-up two-page datasheet for the tests of
the dimension table reader. Page 1 has the pinout drawings of an 8-pin DIP
and a 16-pin QFN (as in pinout-drawing.pdf), page 2 the package outlines
with their dimension tables: the DIP in millimetres and inches, the QFN in
millimetres with MIN, TYP and MAX. It describes no real product.

Run with any Python 3, no packages needed:  python make_package_pdf.py
"""
from pathlib import Path

pages = [[], []]  # per page: (x, y, size, angle, text); PDF coordinates, y up


def put(page, x, y, text, size=6, angle=0):
    pages[page].append((x, y, size, angle, text))


# Page 1: pinout drawings.
put(0, 60, 800, "TST8051 Data Sheet", 14)
put(0, 60, 780, "1. Pin Configuration", 10)
left = ["VCC", "RX", "TX", "GND"]
right = ["SCK", "MISO", "MOSI", "RESET"]
for row, name in enumerate(left):
    y = 700 - 12 * row
    put(0, 120, y, str(row + 1))
    put(0, 92, y, name)
for row, name in enumerate(right):
    y = 700 - 12 * (3 - row)
    put(0, 160, y, str(row + 5))
    put(0, 176, y, name)
put(0, 125, 640, "8 PDIP", 7)
cx, cy, pitch, half = 420, 680, 10, 22
names = ["P1", "P2", "P3", "P4", "B1", "B2", "B3", "B4", "R1", "R2", "R3", "R4", "T1", "T2", "T3", "T4"]
for i in range(4):
    along = 15 - pitch * i
    put(0, cx - half, cy + along, str(i + 1))
    put(0, cx - half - 22, cy + along, names[i])
    put(0, cx - along, cy - half, str(i + 5), angle=90)
    put(0, cx - along, cy - half - 26, names[4 + i], angle=90)
    put(0, cx + half, cy - along, str(i + 9))
    put(0, cx + half + 12, cy - along, names[8 + i])
    put(0, cx + along, cy + half, str(i + 13), angle=90)
    put(0, cx + along, cy + half + 10, names[12 + i], angle=90)
put(0, 395, 610, "16 QFN", 7)

# Page 2: package outlines with their tables.
put(1, 60, 800, "2. Package Outline Dimensions", 10)


def table(top, title, units, heads, rows):
    """A table: title, unit labels over their column groups, the head line
    and one line per symbol. Columns sit 34 points apart."""
    put(1, 60, top, title, 8)
    group = len(heads) // len(units)
    for g, unit in enumerate(units):
        put(1, 110 + 34 * g * group + 20 * g + 20, top - 16, unit, 6)
    put(1, 60, top - 28, "SYMBOL", 6)
    for i, head in enumerate(heads):
        put(1, 110 + 34 * i + 20 * (i // group), top - 28, head, 6)
    for r, (symbol, values) in enumerate(rows):
        y = top - 40 - 10 * r
        put(1, 66, y, symbol, 6)
        for i, value in enumerate(values):
            if value:
                put(1, 108 + 34 * i + 20 * (i // group), y, value, 6)
    return top - 40 - 10 * len(rows)


bottom = table(
    760,
    "8-Lead PDIP (300 mil)",
    ["MILLIMETERS", "INCHES"],
    ["MIN", "NOM", "MAX", "MIN", "NOM", "MAX"],
    [
        ("A", ["", "", "5.33", "", "", ".210"]),
        ("A1", ["0.38", "", "", ".015", "", ""]),
        ("b", ["0.36", "0.46", "0.56", ".014", ".018", ".022"]),
        ("c", ["0.20", "0.25", "0.36", ".008", ".010", ".014"]),
        ("D", ["9.02", "9.27", "10.16", ".355", ".365", ".400"]),
        ("E1", ["6.10", "6.35", "7.11", ".240", ".250", ".280"]),
        ("e", ["", "2.54 BSC", "", "", ".100 BSC", ""]),
        ("eA", ["", "7.62 BSC", "", "", ".300 BSC", ""]),
        ("L", ["2.92", "3.30", "3.81", ".115", ".130", ".150"]),
    ],
)
put(1, 60, bottom - 14, "Notes: dimensions D and E1 do not include mold flash.", 6)

table(
    bottom - 70,
    "16-Lead QFN 3x3 mm",
    ["MILLIMETERS"],
    ["MIN", "TYP", "MAX"],
    [
        ("A", ["0.80", "0.90", "1.00"]),
        ("A1", ["0.00", "0.02", "0.05"]),
        ("b", ["0.18", "0.25", "0.30"]),
        ("D", ["2.90", "3.00", "3.10"]),
        ("D2", ["1.55", "1.70", "1.80"]),
        ("E", ["2.90", "3.00", "3.10"]),
        ("E2", ["1.55", "1.70", "1.80"]),
        ("e", ["", "0.50", ""]),
        ("L", ["0.30", "0.40", "0.50"]),
    ],
)


def escape(text):
    return text.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")


def content(texts):
    stream = []
    for x, y, size, angle, text in texts:
        matrix = "0 1 -1 0" if angle == 90 else "1 0 0 1"
        stream.append(f"BT /F1 {size} Tf {matrix} {x} {y} Tm ({escape(text)}) Tj ET")
    return "\n".join(stream).encode("latin-1")


kids = " ".join(f"{3 + 2 * i} 0 R" for i in range(len(pages)))
objects = [
    b"<< /Type /Catalog /Pages 2 0 R >>",
    f"<< /Type /Pages /Kids [{kids}] /Count {len(pages)} >>".encode(),
]
font = 3 + 2 * len(pages)
for i, texts in enumerate(pages):
    body = content(texts)
    objects.append(
        f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 {font} 0 R >> >> /Contents {4 + 2 * i} 0 R >>".encode()
    )
    objects.append(b"<< /Length " + str(len(body)).encode() + b" >>\nstream\n" + body + b"\nendstream")
objects.append(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")
out = bytearray(b"%PDF-1.4\n")
offsets = []
for number, body in enumerate(objects, start=1):
    offsets.append(len(out))
    out += f"{number} 0 obj\n".encode() + body + b"\nendobj\n"
xref = len(out)
out += f"xref\n0 {len(objects) + 1}\n0000000000 65535 f \n".encode()
for offset in offsets:
    out += f"{offset:010d} 00000 n \n".encode()
out += f"trailer\n<< /Size {len(objects) + 1} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode()
Path(__file__).with_name("package-tables.pdf").write_bytes(out)
print("written", len(out), "bytes")
