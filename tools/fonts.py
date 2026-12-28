# Unpacks the letters in src/fonts/*.woff2 into src/fonts/letters.bin for the panel that Rust draws itself: outlines, widths and
# kerning, so the program needs no font reader. Run again after changing a font: pip install fonttools brotli uharfbuzz; python tools/fonts.py
import glob, io, os, struct
import uharfbuzz as hb
from fontTools.pens.basePen import BasePen
from fontTools.ttLib import TTFont

SRC = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'src', 'fonts')


class Pen(BasePen):  # one byte for the kind of line, then its points; quadratic curves stay as they are
    def __init__(self, glyphs):
        super().__init__(glyphs)
        self.out = bytearray()

    def put(self, kind, *points):
        self.out += struct.pack('<B', kind) + b''.join(struct.pack('<hh', round(x), round(y)) for x, y in points)

    def _moveTo(self, p): self.put(1, p)
    def _lineTo(self, p): self.put(2, p)
    def _qCurveToOne(self, a, b): self.put(3, a, b)
    def _closePath(self): self.put(4)
    def _endPath(self): self.put(4)


def unpack(file):
    font = TTFont(file)
    head, hhea, glyphs, cmap = font['head'], font['hhea'], font.getGlyphSet(), font.getBestCmap()
    plain = io.BytesIO()
    font.flavor = None
    font.save(plain)
    shaper, names = hb.Font(hb.Face(plain.getvalue())), font.getGlyphOrder()

    def shape(text):  # digits of one width, as the pages ask for
        buf = hb.Buffer()
        buf.add_str(text)
        buf.guess_segment_properties()
        hb.shape(shaper, buf, {'tnum': True, 'liga': False, 'ccmp': False})
        return [(names[i.codepoint], p.x_advance) for i, p in zip(buf.glyph_infos, buf.glyph_positions)]

    chars = sorted(c for c in cmap if 32 <= c < 384 or 0x2000 <= c < 0x2c00)
    table, lines, alone = b'', bytearray(), {}
    for c in chars:
        (name, wide), pen = shape(chr(c))[0], Pen(glyphs)
        glyphs[name].draw(pen)
        alone[c] = wide
        table += struct.pack('<IHI', c, max(wide, 0), len(lines))
        lines += pen.out + b'\0'
    pairs, count = b'', 0
    for a in range(32, 127):
        for b in range(32, 127):
            if a in alone and b in alone and (kern := shape(chr(a) + chr(b))[0][1] - alone[a]):
                pairs, count = pairs + struct.pack('<BBh', a, b, kern), count + 1
    return struct.pack('<HhhhHH', head.unitsPerEm, hhea.ascent, hhea.descent, hhea.lineGap, len(chars), count) + table + pairs + lines


files = sorted(glob.glob(os.path.join(SRC, '*.woff2')))
fonts = [(os.path.basename(f)[:-6].encode(), unpack(f)) for f in files]
at, index = 2 + sum(1 + len(n) + 4 for n, _ in fonts), b''
for name, data in fonts:
    index += struct.pack('<B', len(name)) + name + struct.pack('<I', at)
    at += len(data)
with open(os.path.join(SRC, 'letters.bin'), 'wb') as f:
    f.write(struct.pack('<H', len(fonts)) + index + b''.join(d for _, d in fonts))
print(len(fonts), 'fonts,', at, 'bytes')
