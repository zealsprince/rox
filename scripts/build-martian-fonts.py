"""Builds the Martian Grotesk and Martian Mono faces under crates/rox/assets/fonts.

    python3 scripts/build-martian-fonts.py <src> <out>

<src> holds the variable fonts' woff2 subsets as rox.music serves them from static/fonts:
martian-grotesk-{latin,cyrillic}.woff2 and martian-mono-{latin,cyrillic}.woff2. Needs a
Python with fontTools and brotli.

gpui on Linux draws a variable font only at its default instance, so each face is cut as a
static one. Martian Grotesk has no italic: the Bold Italic is the Bold with every outline
skewed 12 degrees, the slant rox.music gives its emphasis.
"""

import math, os, sys
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.merge import Merger
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen

SRC = sys.argv[1].rstrip('/') + '/'
OUT = sys.argv[2].rstrip('/') + '/'

def instance(stem, axes, tmp):
    paths = []
    for subset in ('latin', 'cyrillic'):
        f = TTFont(SRC + f'{stem}-{subset}.woff2')
        f.flavor = None
        s = instantiateVariableFont(f, axes, updateFontNames=False)
        for t in ('STAT', 'MVAR', 'HVAR'):
            if t in s:
                del s[t]
        p = f'{tmp}-{subset}.ttf'
        s.save(p)
        paths.append(p)

    merged = Merger().merge(paths)
    for p in paths:
        os.remove(p)

    return merged

def skew(font, degrees):
    gs = font.getGlyphSet()
    t = math.tan(math.radians(degrees))
    glyf = font['glyf']
    new = {}
    for name in font.getGlyphOrder():
        rec = DecomposingRecordingPen(gs)
        gs[name].draw(rec)
        pen = TTGlyphPen(None)
        rec.replay(TransformPen(pen, (1, 0, t, 1, 0, 0)))
        new[name] = pen.glyph()
    for name, g in new.items():
        glyf[name] = g
        g.recalcBounds(glyf)
        adv, _ = font['hmtx'][name]
        font['hmtx'][name] = (adv, getattr(g, 'xMin', 0))
    font['post'].italicAngle = -degrees
    font['hhea'].caretSlopeRise = 1000
    font['hhea'].caretSlopeRun = round(1000 * t)
    os2 = font['OS/2']
    os2.fsSelection = (os2.fsSelection | 0x01) & ~0x40
    font['head'].macStyle |= 0x02

def name(font, family, style, weight):
    n = font['name']
    n.names = [r for r in n.names if r.nameID in (0, 13, 14)]
    full = f'{family} {style}'
    ps = (family + '-' + style).replace(' ', '')
    for nid, val in ((1, family), (2, 'Italic' if 'Italic' in style else 'Regular'), (3, ps), (4, full), (6, ps), (16, family), (17, style)):
        n.setName(val, nid, 3, 1, 0x409)
    font['OS/2'].usWeightClass = weight
    # cosmic-text only falls back to faces of the same stretch, and no CJK face is condensed.
    font['OS/2'].usWidthClass = 5
    if 'fvar' in font:
        del font['fvar']

def strip_hints(font):
    for t in ('fpgm', 'prep', 'cvt ', 'hdmx', 'LTSH', 'VDMX'):
        if t in font:
            del font[t]
    for g in font['glyf'].glyphs.values():
        if hasattr(g, 'program'):
            g.removeHinting()

def done(font, path):
    strip_hints(font)
    font.save(path)
    print(path)

g = instance('martian-grotesk', {'wght': 700, 'wdth': 82}, OUT + 'g')
name(g, 'Martian Grotesk', 'Bold', 700)
done(g, OUT + 'MartianGrotesk-Bold.ttf')

gi = instance('martian-grotesk', {'wght': 700, 'wdth': 82}, OUT + 'gi')
skew(gi, 12)
name(gi, 'Martian Grotesk', 'Bold Italic', 700)
done(gi, OUT + 'MartianGrotesk-BoldItalic.ttf')

m = instance('martian-mono', {'wght': 500, 'wdth': 112.5}, OUT + 'm')
name(m, 'Martian Mono', 'Medium', 500)
done(m, OUT + 'MartianMono-Medium.ttf')
