"""Draws rox.music's header wordmark as one SVG path: crates/rox/assets/app/rox-wordmark.svg.

    python3 scripts/build-wordmark.py <src> <out.svg>

<src> holds martian-grotesk-latin.woff2 as rox.music serves it from static/fonts. Needs a
Python with fontTools, brotli and uharfbuzz.

The header sets the word at weight 820 and the face's normal width, tracked in by 0.085em.
rox bundles one weight of Martian Grotesk, 700 at a narrower width, so it can't set this
itself. The view box is the ink's own bounds, so the picture has no side bearings to allow for.
"""

import io, sys
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
import uharfbuzz as hb

SRC = sys.argv[1].rstrip('/') + '/'
OUT = sys.argv[2]

WORD = 'rox'
AXES = {'wght': 820, 'wdth': 100}
TRACKING = -0.085

source = TTFont(SRC + 'martian-grotesk-latin.woff2')
source.flavor = None
font = instantiateVariableFont(source, AXES)
em = font['head'].unitsPerEm

# HarfBuzz places the glyphs, so the face's own kerning is in the advances.
data = io.BytesIO()
font.save(data)
shaper = hb.Font(hb.Face(data.getvalue()))
buffer = hb.Buffer()
buffer.add_str(WORD)
buffer.guess_segment_properties()
hb.shape(shaper, buffer)

glyphs = font.getGlyphSet()
order = font.getGlyphOrder()
placed = []
x = 0
for info, position in zip(buffer.glyph_infos, buffer.glyph_positions):
    placed.append((order[info.codepoint], x + position.x_offset))
    x += position.x_advance + TRACKING * em

bounds = BoundsPen(glyphs)
for name, at in placed:
    glyphs[name].draw(TransformPen(bounds, (1, 0, 0, 1, at, 0)))
left, bottom, right, top = bounds.bounds

# Font outlines run y up from the baseline. The picture runs y down from the ink's top edge.
path = SVGPathPen(glyphs, ntos=lambda value: f'{value:.1f}'.rstrip('0').rstrip('.'))
for name, at in placed:
    glyphs[name].draw(TransformPen(path, (1, 0, 0, -1, at - left, top)))

width, height = right - left, top - bottom
with open(OUT, 'w') as out:
    out.write(
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width:g} {height:g}">'
        f'<path d="{path.getCommands()}"/></svg>\n'
    )

print(f'{OUT}: {width:g} x {height:g}, {width / height:.4f} wide for each one high')
