"""Turns the pixel font in src/font.rs into site/hotn.woff2. Needs `pip install fonttools brotli`."""
import re
from pathlib import Path
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

here = Path(__file__).parent
table = (here / "../src/font.rs").read_text().split("const LETTERS", 1)[1].split("];\n", 1)[0]
P = 100  # units for a pixel
glyphs, widths, letters = {}, {}, {}
for name in (".notdef", "space"):
    glyphs[name], widths[name] = TTGlyphPen(None).glyph(), (3 * P, 0)
for ch, rows in re.findall(r"\('(\\?.)', \[([^\];]+)\]\)", table):
    ch, name = ch[-1], f"uni{ord(ch[-1]):04X}"
    pen = TTGlyphPen(None)
    rows = [int(r, 0) for r in rows.split(",")]
    # Narrow letters take less room, unlike in the renderer.
    used = [x for x in range(5) if any(r & 16 >> x for r in rows)]
    for y, row in enumerate(rows):
        x = 0
        while x < 5:
            start = x
            while x < 5 and row & 16 >> x:
                x += 1
            if x > start:  # one box for each run of pixels
                a, b, low = (start - used[0]) * P, (x - used[0]) * P, (6 - y) * P
                for i, p in enumerate([(a, low), (a, low + P), (b, low + P), (b, low)]):
                    pen.lineTo(p) if i else pen.moveTo(p)
                pen.closePath()
            x += 1
    glyphs[name], widths[name], letters[ord(ch)] = pen.glyph(), ((used[-1] - used[0] + 2) * P, 0), name
letters |= {ord(chr(c).lower()): n for c, n in letters.items()} | {32: "space"}
font = FontBuilder(1000, isTTF=True)
font.setupGlyphOrder(list(glyphs))
font.setupCharacterMap(letters)
font.setupGlyf(glyphs)
font.setupHorizontalMetrics(widths)
font.setupHorizontalHeader(ascent=800, descent=-200)
font.setupNameTable({"familyName": "hotn", "styleName": "Regular"})
font.setupOS2(sTypoAscender=800, sTypoDescender=-200, usWinAscent=800, usWinDescent=200)
font.setupPost()
font.font.flavor = "woff2"
font.save(here / "hotn.woff2")
print(len(letters), "characters")
