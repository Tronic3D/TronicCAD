"""Writes pinout-drawing.pdf: a made-up datasheet page with two pinout
drawings, for the tests of the pinout reader. It describes no real product.

Run with any Python 3, no packages needed:  python make_pinout_pdf.py
"""
from pathlib import Path

texts = []  # (x, y, size, angle, text); PDF coordinates, y up


def put(x, y, text, size=6, angle=0):
    texts.append((x, y, size, angle, text))


put(60, 800, "TST8051 Data Sheet", 14)
put(60, 780, "1. Pin Configuration", 10)

# An 8-pin DIP: pins 1-4 down the left, 5-8 up the right.
left = [("VCC", "(AIN0)"), ("RX", "(PCINT1/RXD)"), ("TX", "(PCINT2/TXD)"), ("GND", "")]
right = [("SCK", ""), ("MISO", "(DO)"), ("MOSI", "(DI)"), ("RESET", "(PB5)")]
for row, (name, alt) in enumerate(left):
    y = 700 - 12 * row
    put(120, y, str(row + 1))
    put(92, y, name)
    if alt:
        put(40, y, alt)
for row, (name, alt) in enumerate(right):
    y = 700 - 12 * (3 - row)
    put(160, y, str(row + 5))
    put(176, y, name)
    if alt:
        put(205, y, alt)
put(125, 640, "8 PDIP", 7)

# A 16-pin QFN, 4 a side, no family in its title, with a pad note below.
cx, cy, pitch, half = 420, 680, 10, 22
names = ["P1", "P2", "P3", "P4", "B1", "B2", "B3", "B4", "R1", "R2", "R3", "R4", "T1", "T2", "T3", "T4"]
for i in range(4):
    along = 15 - pitch * i
    # left side, top to bottom
    put(cx - half, cy + along, str(i + 1))
    put(cx - half - 22, cy + along, names[i])
    # bottom side, left to right, names rotated to read upwards
    put(cx - along, cy - half, str(i + 5), angle=90)
    put(cx - along, cy - half - 26, names[4 + i], angle=90)
    # right side, bottom to top
    put(cx + half, cy - along, str(i + 9))
    put(cx + half + 12, cy - along, names[8 + i])
    # top side, right to left
    put(cx + along, cy + half, str(i + 13), angle=90)
    put(cx + along, cy + half + 10, names[12 + i], angle=90)
put(395, 610, "16 Top View", 7)
put(360, 595, "NOTE: Bottom pad should be soldered to ground.", 6)


def escape(text):
    return text.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")


stream = []
for x, y, size, angle, text in texts:
    if angle == 90:
        stream.append(f"BT /F1 {size} Tf 0 1 -1 0 {x} {y} Tm ({escape(text)}) Tj ET")
    else:
        stream.append(f"BT /F1 {size} Tf 1 0 0 1 {x} {y} Tm ({escape(text)}) Tj ET")
content = "\n".join(stream).encode("latin-1")

objects = [
    b"<< /Type /Catalog /Pages 2 0 R >>",
    b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
    b"<< /Length " + str(len(content)).encode() + b" >>\nstream\n" + content + b"\nendstream",
    b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
]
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
Path(__file__).with_name("pinout-drawing.pdf").write_bytes(out)
print("written", len(out), "bytes")
