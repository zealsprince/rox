"""A rox renderer in plain Python: one bar per signal, a stripe for the
playing position, and a dot under the pointer. Its manifest asks for the
palette, so the bars take the theme's accent once rox sends it, and the
background takes the stage's colour when rox names one. It asks for the
spectrum too, and draws a row of thin bars from it along the top. And it
asks for the playing track's tags: the stripe takes a colour worked out from
the title, so each track sweeps in a colour of its own.

rox starts this program for a render target, lends it a block of shared
memory and writes one JSON object per line to its stdin. The program draws
RGBA pixels into one of the block's two slots and prints `f <frame> <slot>`
on stdout when a frame is whole. The full contract is in
docs/03-implementation/11-renderers.md.

`hello` says where the picture is shown. As the backdrop it sits behind the
panels and their text, so the bars draw at half strength there.

Its manifest says `resizes`, so rox makes the block at the target's largest
size and says what size to draw at: in `hello`, then in a `size` line each
time the box it fills settles at another. Each frame is drawn at the newest
size, packed into the start of its slot, and the slot's size words say it.

On Linux and macOS the block is fd 3, named in the environment, and mmap
maps it. On Windows rox lends a section handle instead, named in `hello`, and
`map_section` maps it through ctypes. That and `clock_ns` are all that
differ, and the Windows path has never been run.
"""

import colorsys
import ctypes
import json
import mmap
import os
import queue
import struct
import sys
import threading
import time
import zlib

FPS = 30
HEADER = 4096  # the first slot starts here
PAGE = 4096  # each slot's length is a whole number of these
PIXELS = 64  # a frame's pixels start this far into its slot
COLOURS = [(255, 179, 0), (0, 200, 170), (230, 70, 120), (110, 140, 255)]
BACKGROUND = bytes((18, 18, 24, 255))
WHITE = bytes((255, 255, 255, 255))
TRACK = bytes((40, 40, 52, 255))
SPECTRUM_BARS = 64  # each the louder of two of the spectrum's 128 log bins
FALL = 0.85  # how much of a spectrum bar is left a frame later, if it drops

# MapViewOfFile's access. rox lends the block with map read and map write and
# the spectrum with map read alone, and asking for more than that fails.
FILE_MAP_WRITE = 0x0002  # a view to read and write
FILE_MAP_READ = 0x0004  # a view to read


def fail(why):
    print(f"bars: {why}", file=sys.stderr)  # stderr goes to rox's log
    sys.exit(1)


def block_bytes(width, height):
    """The block's length at that size: the header, then two slots, each the
    pixels and the 64 bytes before them, rounded up to a page."""
    slot = -(-(PIXELS + width * height * 4) // PAGE) * PAGE
    return HEADER + 2 * slot


def lent(hello, frames_width, frames_height):
    """The frame block, and the spectrum or None, as buffers that slice,
    pack and unpack the same on every platform."""
    if sys.platform == "win32":
        frames = map_section(hello.get("handle"), FILE_MAP_WRITE, block_bytes(frames_width, frames_height))
        spectrum = None
        if "spectrum" in hello:
            spectrum = map_section(hello["spectrum"].get("handle"), FILE_MAP_READ, hello["spectrum"]["bytes"])
        return frames, spectrum

    if "ROX_FRAMES_FD" not in os.environ:
        fail("no ROX_FRAMES_FD: rox lends the block as an fd on Linux and macOS")

    # rox made the block and sized it, so the length is the fd's own. Length 0 would ask mmap to
    # work it out, which fails on macOS, where the block is a shared memory object.
    frames = whole(int(os.environ["ROX_FRAMES_FD"]))

    # The spectrum, lent only when the approved manifest asks for it. rox
    # writes it and this end can only read it.
    spectrum = None
    if "ROX_SPECTRUM_FD" in os.environ:
        spectrum = whole(int(os.environ["ROX_SPECTRUM_FD"]), prot=mmap.PROT_READ)
    return frames, spectrum


def whole(fd, **how):
    """All of a block rox lent, mapped from its start."""
    return mmap.mmap(fd, os.fstat(fd).st_size, **how)


def map_section(handle, access, length):
    """A view of a section rox duplicated into this process. Windows only."""
    if not handle:
        fail("hello names no handle to map")

    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    map_view = kernel32.MapViewOfFile
    # HANDLE, DWORD, DWORD, DWORD, SIZE_T, returning a pointer. Left to
    # ctypes' default of int, a 64-bit address would come back cut in half.
    map_view.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_size_t]
    map_view.restype = ctypes.c_void_p

    address = map_view(handle, access, 0, 0, length)
    if not address:
        fail(f"MapViewOfFile of handle {handle} for {length} bytes failed: GetLastError {ctypes.get_last_error()}")
    return memory_at(address, length)


def memory_at(address, length):
    """`length` bytes at `address` as a memoryview, which slices, packs and
    has a length the way an mmap does."""
    # ctypes calls its bytes "<B", and a memoryview takes slice assignment
    # only as plain "B".
    return memoryview((ctypes.c_ubyte * length).from_address(address)).cast("B")


def clock_ns():
    """The clock rox reads in `stamp_ns`: CLOCK_MONOTONIC on Unix, and on
    Windows, which has no CLOCK_MONOTONIC, the system clock since the epoch."""
    if sys.platform == "win32":
        return time.time_ns()
    return time.clock_gettime_ns(time.CLOCK_MONOTONIC)


def read_lines():
    """A queue that rox's lines arrive on, then None once stdin closes. A
    thread reads them, since select can't wait on a pipe on Windows and a
    queue waits with a timeout everywhere."""
    lines = queue.Queue()

    def read():
        for line in sys.stdin.buffer:
            lines.put(line)
        lines.put(None)

    threading.Thread(target=read, daemon=True).start()
    return lines


def waiting(lines, wait):
    """Every line that came in, once the first does or `wait` seconds pass.
    A wait of None waits as long as it takes."""
    try:
        got = [lines.get(timeout=wait)]
    except queue.Empty:
        return []

    while True:
        try:
            got.append(lines.get_nowait())
        except queue.Empty:
            return got


def read_spectrum():
    """The log row, 128 values from 0 to 1, or None if rox is mid-write."""
    for _ in range(3):
        (seq,) = struct.unpack_from("<Q", spectrum, 8)
        if seq & 1:
            continue  # odd: rox is writing it
        row = struct.unpack_from(f"<{log_bins}f", spectrum, log_at)
        if struct.unpack_from("<Q", spectrum, 8)[0] == seq:
            return row  # the counter didn't move, so the copy is whole
    return None


def hex_colour(text):
    """`#rrggbb` as an (r, g, b) tuple, or None for anything else."""
    if not (isinstance(text, str) and len(text) == 7 and text[0] == "#"):
        return None
    try:
        return tuple(bytes.fromhex(text[1:]))
    except ValueError:
        return None


def title_colour(title):
    """A bright colour of the title's own, the same each time it plays, or
    white with no title."""
    if not title:
        return WHITE
    hue = zlib.crc32(title.encode()) % 360 / 360
    return bytes(round(c * 255) for c in colorsys.hsv_to_rgb(hue, 0.6, 1.0)) + b"\xff"


def draw(levels, position, playing, pointer, pressed, accent, background, bands, backdrop, marker):
    """One frame as bytes, top row first: four bytes a pixel, R G B A."""
    count = max(len(levels), 1)
    edges = [width * i // count for i in range(count + 1)]
    stripe = int(width * (position % 10.0) / 10.0)  # one sweep every 10 s played
    sweep = marker if playing else TRACK  # grey once the music stops
    dot = height // 24
    strip = height // 4 if bands else 0  # the spectrum's row along the top
    thin = [width * i // SPECTRUM_BARS for i in range(SPECTRUM_BARS + 1)]
    faint = bytes(tuple((a + b) // 2 for a, b in zip(accent or COLOURS[0], background)) + (255,))

    rows = []
    for y in range(height):
        if y >= height - 6:
            rows.append(sweep * stripe + background * (width - stripe))
            continue

        row = bytearray()
        if y < strip:
            for i in range(SPECTRUM_BARS):
                span = thin[i + 1] - thin[i]
                lit = (strip - y) <= bands[i] * (strip - 4)
                gap = 1 if span > 1 else 0
                row += (faint if lit else background) * (span - gap) + background * gap
            rows.append(bytes(row))
            continue

        for i in range(count):
            span = edges[i + 1] - edges[i]
            gap = max(span // 8, 1)
            lit = i < len(levels) and (height - y) <= levels[i] * (height - 12 - strip)
            hue = accent or COLOURS[i % len(COLOURS)]
            if backdrop:
                hue = tuple((a + b) // 2 for a, b in zip(hue, background))
            colour = bytes(hue + (255,)) if lit else TRACK
            row += background * gap + colour * (span - 2 * gap) + background * gap

        if pointer and abs(y - pointer[1] * height) < dot:
            x = int(pointer[0] * width)
            x0, x1 = max(x - dot, 0), min(x + dot, width)
            ink = (255, 255, 255, 255) if pressed else (255, 255, 255, 160)
            row[x0 * 4 : x1 * 4] = bytes(ink) * (x1 - x0)
        rows.append(bytes(row))

    return b"".join(rows)


def publish(n, pixels):
    """Writes frame `n` into slot n % 2 and announces it."""
    slot = n % 2
    base = HEADER + slot * slot_bytes

    # Odd first: rox throws away any copy it makes from here on.
    struct.pack_into("<Q", mem, base, 2 * n + 1)
    mem[base + PIXELS : base + PIXELS + len(pixels)] = pixels
    struct.pack_into("<QII", mem, base + 8, clock_ns(), width, height)
    # Even last: the slot holds one whole frame again.
    struct.pack_into("<Q", mem, base, 2 * n + 2)

    # Bytes, so the line is the same everywhere. Windows' text stdout writes
    # "\n" as "\r\n", which rox takes too.
    sys.stdout.buffer.write(b"f %d %d\n" % (n, slot))
    sys.stdout.buffer.flush()


if __name__ == "__main__":
    lines = read_lines()

    # hello is always the first line. On Windows it names what rox lent.
    first = lines.get()
    if first is None:
        sys.exit(0)
    hello = json.loads(first)

    # The block's size. The size to draw at comes in hello, and can be smaller.
    frames_width = int(os.environ["ROX_FRAMES_WIDTH"])
    frames_height = int(os.environ["ROX_FRAMES_HEIGHT"])
    width, height = frames_width, frames_height

    mem, spectrum = lent(hello, frames_width, frames_height)

    # The header says what rox made. Trust nothing that doesn't match.
    magic, version, w, h, stride, slots, slot_bytes = struct.unpack_from("<4sIIIIIQ", mem, 0)
    if (magic, version, w, h, stride, slots) != (b"RXF1", 1, frames_width, frames_height, frames_width * 4, 2):
        fail("the mapping's header isn't the one this example knows")

    # macOS rounds the block up to its page, so there it can be longer than its two slots.
    if len(mem) < HEADER + 2 * slot_bytes:
        fail("the mapping isn't the size its header says")

    if spectrum:
        magic, version = struct.unpack_from("<4sI", spectrum, 0)
        (log_bins,) = struct.unpack_from("<I", spectrum, 36)
        (log_at,) = struct.unpack_from("<I", spectrum, 64)
        if magic != b"RXS1" or version < 1 or log_bins != 2 * SPECTRUM_BARS:
            fail("the spectrum's header isn't the one this example knows")

    levels, position, playing = [], 0.0, False
    pointer, pressed, paused = None, False, False
    rate = FPS
    backdrop = False  # hello's host; a missing or unknown one is a panel
    accent = None  # the theme's, once a palette line comes
    background = BACKGROUND  # the stage's, while a palette line names one
    marker = WHITE  # the stripe's colour, from the title in the newest tags line
    bands = [0.0] * SPECTRUM_BARS if spectrum else None
    frame = 0
    due = time.monotonic()

    received = [first]  # hello goes through the loop like any other line
    while True:
        for line in received:
            if line is None:
                sys.exit(0)  # stdin closed: rox wants this renderer gone

            message = json.loads(line)
            if "max_fps" in message:  # in hello, or a line of its own; null lifts it
                rate = min(FPS, message["max_fps"] or FPS)
            if "hello" in message or "size" in message:
                # The size to draw at, never past the block.
                size = message if "hello" in message else message["size"]
                if "hello" in message:
                    backdrop = message.get("host") == "backdrop"
                width = min(size["width"], frames_width)
                height = min(size["height"], frames_height)
            elif "pause" in message:
                paused = message["pause"]
            elif "pool" in message:  # the signals by name, before any value arrives
                levels = [0.0] * len(message["pool"])
            elif "signals" in message:
                levels, position = message["signals"], message["time"]
                playing = message["playing"]
            elif "palette" in message:
                accent = hex_colour(message["palette"].get("accent"))
                stage = hex_colour(message["palette"].get("stage"))
                background = bytes(stage + (255,)) if stage else BACKGROUND
            elif "tags" in message:  # {} with nothing playing
                marker = title_colour(message["tags"].get("title"))
            elif "pointer" in message:
                event = message["pointer"]
                if event["kind"] == "leave":  # off the surface, and any press ends
                    pointer, pressed = None, False
                else:
                    pointer = (event["x"], event["y"])
                    pressed = {"down": True, "up": False}.get(event["kind"], pressed)
            # a line this doesn't know is skipped

        now = time.monotonic()
        if not paused and now >= due:
            if spectrum:
                row = read_spectrum()
                if row:
                    # Raw each write, so the bars fall back slowly on their own.
                    pairs = [max(row[2 * i], row[2 * i + 1]) for i in range(SPECTRUM_BARS)]
                    fall = FALL ** (FPS / rate)  # as fast under a limit as without one
                    bands = [max(new, old * fall) for new, old in zip(pairs, bands)]

            publish(frame, draw(levels, position, playing, pointer, pressed, accent, background, bands, backdrop, marker))
            frame += 1
            due = max(due + 1 / rate, now)  # fall behind, and it doesn't race to catch up

        # Wait for a line or the next frame, whichever comes first. Paused,
        # only a line can wake it.
        wait = None if paused else max(due - time.monotonic(), 0.0)
        received = waiting(lines, wait)
