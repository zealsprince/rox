"""Draws the icon Windows shows for each audio format rox opens: crates/rox/assets/app/formats/<format>.ico.

    python3 scripts/build-format-icons.py

Needs a Python with fontTools and Pillow, and resvg on the PATH.

Each icon is a page with the logo's shape in the format's colour and a plate that names the
format. The installer (scripts/rox.iss) copies them into the icons folder beside rox.exe, under
the ProgID's name without its "rox." prefix, so a key here has to match one there.
"""

import io, re, struct, subprocess, tempfile
from pathlib import Path

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from PIL import Image

REPO = Path(__file__).resolve().parent.parent
APP = REPO / 'crates/rox/assets/app'
OUT = APP / 'formats'

INK, PAPER, FOLD = '#151515', '#ffffff', '#dcdcdc'

# The sizes rox.ico holds.
SIZES = [16, 32, 48, 64, 128, 256]

# Every colour is light enough for the ink to read on it.
FORMATS = {
    'flac': ('FLAC', '#ffb400'),
    'mp3': ('MP3', '#ff7a45'),
    'wav': ('WAV', '#4aa8ff'),
    'ogg': ('OGG', '#a78bfa'),
    'opus': ('OPUS', '#f06ad8'),
    'm4a': ('M4A', '#4fd07a'),
    'm4b': ('M4B', '#c9a15a'),
    'aac': ('AAC', '#b6dc3c'),
    'aiff': ('AIFF', '#2fd0bd'),
    'mka': ('MKA', '#ff5d6c'),
    'caf': ('CAF', '#c98f6f'),
    'wv': ('WV', '#3fcdf0'),
    'ape': ('APE', '#b9c0cc'),
    'mpc': ('MPC', '#ff8fb3'),
}

# The logo's inner shape, on its 2048 unit square. The outline around it is drawn here instead,
# at the page's own weight.
MARK = re.search(r'<path d="([^"]+)" style="fill:#fff', (APP / 'rox-music.svg').read_text()).group(1)

font = TTFont(REPO / 'crates/rox/assets/fonts/MartianGrotesk-Bold.ttf')
glyphs, cmap = font.getGlyphSet(), font.getBestCmap()
em, cap = font['head'].unitsPerEm, font['OS/2'].sCapHeight


def word(text, centre, baseline, height, room):
    """`text` as one path with caps `height` tall, smaller where that would overrun `room`."""
    placed, x = [], 0
    for letter in text:
        name = cmap[ord(letter)]
        placed.append((name, x))
        x += glyphs[name].width + 0.02 * em

    bounds = BoundsPen(glyphs)
    for name, at in placed:
        glyphs[name].draw(TransformPen(bounds, (1, 0, 0, 1, at, 0)))
    left, _, right, _ = bounds.bounds

    scale = min(height / cap, room / (right - left))
    start = centre - (left + right) / 2 * scale

    # A word that had to shrink stays centred on the line the full size sits on.
    baseline -= (height - cap * scale) / 2

    # Font outlines run y up from the baseline. The picture runs y down.
    path = SVGPathPen(glyphs, ntos=lambda value: f'{value:.2f}'.rstrip('0').rstrip('.'))
    for name, at in placed:
        glyphs[name].draw(TransformPen(path, (scale, 0, 0, -scale, start + at * scale, baseline)))

    return path.getCommands()


def icon(label, colour, size):
    """One size's picture on a 256 unit square. The small sizes are drawn for, not scaled down to."""
    small, tiny = size <= 32, size <= 16

    # Lines heavy enough to stay about a pixel wide at the size they're drawn for.
    stroke = 22 if tiny else 14 if small else 9
    half = stroke / 2

    left, right, top, bottom, radius = (40, 216, 8, 248, 14) if small else (52, 204, 8, 248, 16)
    fold = 56 if small else 46

    page = (
        f'M{left + radius},{top + half} H{right - fold} L{right - half},{top + fold} V{bottom - radius - half} '
        f'Q{right - half},{bottom - half} {right - radius},{bottom - half} H{left + radius} '
        f'Q{left + half},{bottom - half} {left + half},{bottom - radius - half} V{top + radius + half} '
        f'Q{left + half},{top + half} {left + radius},{top + half} Z'
    )
    corner = f'M{right - fold},{top + half} V{top + fold} H{right - half} Z'
    line = f'stroke="{INK}" stroke-width="{stroke}" stroke-linejoin="round"'

    parts = [
        f'<path d="{page}" fill="{PAPER}" {line}/>',
        f'<path d="{corner}" fill="{FOLD}" {line}/>',
    ]

    # Sixteen pixels hold the page and the format's colour and nothing else.
    if tiny:
        parts.append(
            f'<rect x="{left + stroke}" y="132" width="{right - left - 2 * stroke}" '
            f'height="{bottom - 132 - stroke}" fill="{colour}"/>'
        )
        return svg(parts, size)

    scale = (96 if small else 108) / 2048
    parts.append(
        f'<g transform="translate({128 - 1024 * scale},{38 if small else 34}) scale({scale})">'
        f'<path d="{MARK}" fill="{colour}" stroke="{INK}" stroke-width="{stroke / scale}" stroke-linejoin="round"/></g>'
    )

    # The plate is wider than the page, which gives a four letter name its room.
    plate_left, plate_right = (12, 244) if small else (14, 242)
    plate_top, plate_bottom = (150, 232) if small else (160, 228)
    parts.append(
        f'<rect x="{plate_left + half}" y="{plate_top}" width="{plate_right - plate_left - stroke}" '
        f'height="{plate_bottom - plate_top}" rx="{8 if small else 10}" fill="{colour}" {line}/>'
    )

    # Letters are mush at 32 pixels, so the plate goes without them there.
    if not small:
        height = 36
        baseline = plate_bottom - (plate_bottom - plate_top - height) / 2
        room = plate_right - plate_left - stroke - 34
        parts.append(f'<path d="{word(label, 128, baseline, height, room)}" fill="{INK}"/>')

    return svg(parts, size)


def svg(parts, size):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="{size}" height="{size}">'
        f'{"".join(parts)}</svg>'
    )


def render(picture, work):
    source, target = work / 'icon.svg', work / 'icon.png'
    source.write_text(picture)
    subprocess.run(['resvg', str(source), str(target)], check=True)

    return Image.open(target).convert('RGBA')


def bitmap(image):
    """An icon's uncompressed form: a 32 bit DIB, bottom row first, twice its real height in the
    header to cover the one bit mask that follows. Alpha does the masking, so the mask is empty."""
    width, height = image.size
    header = struct.pack('<IiiHHIIiiII', 40, width, height * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    pixels = image.transpose(Image.Transpose.FLIP_TOP_BOTTOM).tobytes('raw', 'BGRA')
    mask = bytes(((width + 31) // 32) * 4 * height)

    return header + pixels + mask


def packed(image):
    data = io.BytesIO()
    image.save(data, 'PNG', optimize=True)

    return data.getvalue()


def ico(images):
    """Only the largest entry is a PNG, the usual arrangement for a Windows icon. The smaller
    sizes go in uncompressed."""
    blobs = [packed(image) if image.width >= 256 else bitmap(image) for image in images]

    out = struct.pack('<HHH', 0, 1, len(images))
    at = 6 + 16 * len(images)
    for image, blob in zip(images, blobs):
        # A side of 256 is written as 0.
        side = image.width % 256
        out += struct.pack('<BBBBHHII', side, side, 0, 0, 1, 32, len(blob), at)
        at += len(blob)

    return out + b''.join(blobs)


OUT.mkdir(exist_ok=True)
with tempfile.TemporaryDirectory() as work:
    for name, (label, colour) in FORMATS.items():
        images = [render(icon(label, colour, size), Path(work)) for size in SIZES]
        (OUT / f'{name}.ico').write_bytes(ico(images))

print(f'{len(FORMATS)} icons in {OUT.relative_to(REPO)}')
