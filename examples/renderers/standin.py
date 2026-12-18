#!/usr/bin/env python3
"""A stand-in for rox, for running a renderer outside it while you write one.

This is a development tool. It grants the renderer everything its flags ask
for, the cover and the spectrum included, with no enable card and no
approval, and it runs whatever command it's given as you. Run it only on a
renderer you trust.

It plays rox's part as docs/03-implementation/11-renderers.md specifies it:
it makes the frame mapping with its header, at --frames for a renderer whose
manifest says `resizes` (or with --resizes after `--`), and sends that one
the sizes --resize names on `size` lines. It checks the manifest's settings
against rox's rules and stops with rox's reason for one rox would refuse.
It holds --settings to what the manifest declares, sends them in `hello`,
and sends each --set on a `settings` line at its time. With --cover and
--spectrum
the cover mapping (a generated test picture) and the spectrum mapping (a
synthetic spectrum). It starts the renderer with those at fd 3 and up and the
environment rox gives one, writes `hello` with --locale as its language, a
pool line, signals lines about 60 a second from a scripted drive (a rest, a
bass swell, then beats), palette, cover and, with --tempo and --tags,
tempo and tags lines, a pause and a resume, pointer events, and the music stopping,
then closes stdin. It reads the renderer's announces and copies slots the way
rox does, and reports what rox would have made of them. With --folder it
answers the renderer's `files` requests from those folders, with paths, as
rox answers on Linux and macOS.

Linux, macOS and Windows, Python 3.8 or later, the standard library alone.
On Windows the blocks are sections whose handles `hello` names, as rox lends
them there, and nothing is at fd 3. --foreign-texture adds a GPU texture of
another system's shape to `hello`, which a renderer has to pass over.

    standin.py [options] <renderer folder>
    standin.py [options] -- <command> [args...]

A folder is started from its renderer.json the way rox starts it. After `--`
the command runs as given, in the current folder. `--help` lists the options.
"""

import argparse
import ctypes
import hashlib
import json
import math
import mmap
import os
import platform
import queue
import select
import signal
import struct
import subprocess
import sys
import tempfile
import threading
import time
import unicodedata

WINDOWS = sys.platform == "win32"
if WINDOWS:
    import msvcrt
else:
    import fcntl
    import termios

# ── The layout ─────────────────────────────────────────────────────────────
#
# Every number below is one of rox-frames' constants, named after it. A test
# in crates/rox-frames/tests/standin.rs reads these lines and fails when one
# drifts from the crate, so keep them one assignment a line.

# crates/rox-frames/src/layout.rs
FRAME_MAGIC = b"RXF1"  # MAGIC
FRAME_VERSION = 1  # VERSION
HEADER_BYTES = 4096  # HEADER_BYTES
SLOTS = 2  # SLOTS
PAGE = 4096  # PAGE
PIXEL = 4  # PIXEL
WIDTH_MIN = 16  # WIDTH.start()
WIDTH_MAX = 3840  # WIDTH.end()
HEIGHT_MIN = 16  # HEIGHT.start()
HEIGHT_MAX = 2160  # HEIGHT.end()
H_MAGIC = 0  # header::MAGIC
H_VERSION = 4  # header::VERSION
H_WIDTH = 8  # header::WIDTH
H_HEIGHT = 12  # header::HEIGHT
H_STRIDE = 16  # header::STRIDE
H_SLOTS = 20  # header::SLOTS
H_SLOT_BYTES = 24  # header::SLOT_BYTES
S_SEQ = 0  # slot::SEQ
S_STAMP_NS = 8  # slot::STAMP_NS
S_WIDTH = 16  # slot::WIDTH
S_HEIGHT = 20  # slot::HEIGHT
S_PIXELS = 64  # slot::PIXELS

# crates/rox-frames/src/lib.rs
ANNOUNCE_MAX = 64  # ANNOUNCE_MAX

# crates/rox-frames/src/cover.rs
COVER_MAGIC = b"RXC1"  # cover::MAGIC
COVER_VERSION = 1  # cover::VERSION
COVER_SIZE = 256  # cover::SIZE
COVER_BYTES = 266240  # cover::BYTES
COVER_WIDTH = 8  # cover::header::WIDTH
COVER_HEIGHT = 12  # cover::header::HEIGHT
COVER_SEQ = 16  # cover::header::SEQ
COVER_PIXELS = 64  # cover::header::PIXELS

# crates/rox-frames/src/spectrum.rs
SPECTRUM_MAGIC = b"RXS1"  # spectrum::MAGIC
SPECTRUM_VERSION = 1  # spectrum::VERSION
SPECTRUM_BYTES = 4096  # spectrum::BYTES
LOG_BINS = 128  # spectrum::LOG_BINS
LOG_LOW_HZ = 20.0  # spectrum::LOG_LOW_HZ
LOG_HIGH_HZ = 20000.0  # spectrum::LOG_HIGH_HZ
LINEAR_BINS = 512  # spectrum::LINEAR_BINS
LINEAR_BIN_HZ = 21.533203125  # spectrum::LINEAR_BIN_HZ
FLOOR_DB = -66.0  # spectrum::FLOOR_DB
MAX_DB = -12.0  # spectrum::MAX_DB
SPECTRUM_RATE = 62.5  # spectrum::RATE
PLAYING = 1  # spectrum::PLAYING
SP_SEQ = 8  # spectrum::header::SEQ
SP_STAMP_NS = 16  # spectrum::header::STAMP_NS
SP_FLAGS = 24  # spectrum::header::FLAGS
SP_SAMPLE_RATE = 28  # spectrum::header::SAMPLE_RATE
SP_RATE = 32  # spectrum::header::RATE
SP_LOG_BINS = 36  # spectrum::header::LOG_BINS
SP_LOG_LOW_HZ = 40  # spectrum::header::LOG_LOW_HZ
SP_LOG_HIGH_HZ = 44  # spectrum::header::LOG_HIGH_HZ
SP_LINEAR_BINS = 48  # spectrum::header::LINEAR_BINS
SP_LINEAR_BIN_HZ = 52  # spectrum::header::LINEAR_BIN_HZ
SP_FLOOR_DB = 56  # spectrum::header::FLOOR_DB
SP_MAX_DB = 60  # spectrum::header::MAX_DB
SP_LOG_AT = 64  # spectrum::header::LOG_AT
SP_LINEAR_AT = 68  # spectrum::header::LINEAR_AT
SP_LOG_BYTES_AT = 72  # spectrum::header::LOG_BYTES_AT
SP_LINEAR_BYTES_AT = 76  # spectrum::header::LINEAR_BYTES_AT
ROW_LOG = 128  # spectrum::rows::LOG
ROW_LINEAR = 640  # spectrum::rows::LINEAR
ROW_LOG_BYTES = 2688  # spectrum::rows::LOG_BYTES
ROW_LINEAR_BYTES = 2816  # spectrum::rows::LINEAR_BYTES

# ── rox's side of the session ──────────────────────────────────────────────
#
# These come from the renderer host and the render target, and tests in
# crates/rox-services/src/renderers.rs and crates/rox/src/canvas/target.rs
# compare them against this file.

# crates/rox-services/src/renderers.rs
API = 1  # API: `ROX_RENDER_API` and hello's number
FIRST_FD = 3  # FIRST_FD: the frame mapping's fd, with the cover's and the spectrum's after it
GRACE_MS = 200  # GRACE: after stdin closes, then the kill
HOSTS = ["panel", "target", "backdrop"]  # HostKind::key: where hello says the picture is shown

# crates/rox/src/canvas/target.rs
FLOOD_LINES = 500  # LIMITS.flood_lines in one span
FLOOD_SPAN_MS = 1000  # LIMITS.flood_span
FLOOD_SPANS = 2  # LIMITS.flood_spans in a row stop it
REFUSED_RUN = 60  # LIMITS.refused_run refused frames in a row stop it
MOVE_GAP_MS = 8  # MOVE_GAP: moves go at most this often
TAG_BYTES = 256  # a tag's text is cut here

STDERR_LINE = 4096  # a stderr line is cut here (STDERR_LINE, rox-plugins/src/process.rs)

# crates/rox-library/src/tempo.rs, which a test there compares with these lines.
TEMPO_SLOWEST = 40.0  # SLOWEST: the slowest tempo rox keeps
TEMPO_FASTEST = 300.0  # FASTEST: the fastest

# crates/rox-plugins/src/renderer_settings.rs, which a test there compares
# with these lines and runs check_settings and settings_for against its own.
MAX_SETTINGS = 32  # MAX_SETTINGS
MAX_CHOICES = 32  # MAX_CHOICES
KEY_MAX = 32  # KEY_MAX
TEXT_MAX = 48  # TEXT_MAX
VALUE_MAX = 64  # VALUE_MAX
DECIMALS_MAX = 6  # DECIMALS_MAX

# The names a renderer inherits from rox when they're set, ALLOWED in
# crates/rox-plugins/src/env.rs, which a test there compares with this list.
# Every LC_* passes too, and the names ROX_PLUGIN_ENV lists.
ALLOWED = [
    "HOME", "USER", "LOGNAME", "LANG", "LANGUAGE", "LOCALE_ARCHIVE", "TZ",
    "TMPDIR", "TEMP", "TMP", "XDG_RUNTIME_DIR", "XDG_DATA_HOME",
    "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_DIRS", "XDG_CONFIG_DIRS",
    "WAYLAND_DISPLAY", "DISPLAY", "XAUTHORITY", "XDG_SESSION_TYPE",
    "XDG_CURRENT_DESKTOP", "DBUS_SESSION_BUS_ADDRESS", "LD_LIBRARY_PATH",
    "VK_ICD_FILENAMES", "VK_DRIVER_FILES", "VK_ADD_DRIVER_FILES",
    "VK_LAYER_PATH", "VK_ADD_LAYER_PATH", "__EGL_VENDOR_LIBRARY_FILENAMES",
    "__EGL_VENDOR_LIBRARY_DIRS", "LIBGL_DRIVERS_PATH", "DRI_PRIME",
    "MESA_VK_DEVICE_SELECT", "__NV_PRIME_RENDER_OFFLOAD",
    "__VK_LAYER_NV_optimus", "HTTP_PROXY", "HTTPS_PROXY", "NO_PROXY",
    "ALL_PROXY", "http_proxy", "https_proxy", "no_proxy", "all_proxy",
    "SSL_CERT_FILE", "SSL_CERT_DIR", "NIX_SSL_CERT_FILE", "SystemRoot",
    "SystemDrive", "windir", "ComSpec", "PATHEXT", "USERPROFILE", "USERNAME",
    "HOMEDRIVE", "HOMEPATH", "APPDATA", "LOCALAPPDATA", "ProgramData",
    "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "CommonProgramFiles",
    "NUMBER_OF_PROCESSORS", "PROCESSOR_ARCHITECTURE", "OS",
    "__CF_USER_TEXT_ENCODING",
]

# Linux's seals, by number where this Python's fcntl doesn't name them.
if not WINDOWS:
    F_ADD_SEALS = getattr(fcntl, "F_ADD_SEALS", 1033)
    F_SEAL_SEAL = getattr(fcntl, "F_SEAL_SEAL", 0x1)
    F_SEAL_SHRINK = getattr(fcntl, "F_SEAL_SHRINK", 0x2)
    F_SEAL_GROW = getattr(fcntl, "F_SEAL_GROW", 0x4)
    F_SEAL_FUTURE_WRITE = getattr(fcntl, "F_SEAL_FUTURE_WRITE", 0x10)

# Windows' access bits, which are the same as rox's (CHILD_ACCESS in rox-frames/src/map.rs).
FILE_MAP_WRITE = 2
FILE_MAP_READ = 4
WRITER_LINES = 16  # WRITER_LINES in target.rs: lines waiting before the pipe counts as full

READY_WAIT = 30  # seconds --ready waits for the renderer's `ready`
SIGNALS_RATE = 60  # lines a second: one a paint, at a 60 Hz display
DISPLAY_RATE = 60  # how often a newest announce is taken and copied

# The pool every run sends: one signal of each kind, worded the way rox
# words a pool line (`pool_line` and `wire_name` in target.rs).
POOL = [
    {"id": 1, "name": "Kick", "kind": "band", "low": 30, "high": 120},
    {"id": 2, "name": "onset 30-120 Hz", "kind": "onset", "low": 30, "high": 120},
    {"id": 3, "name": "beat 30-120 Hz", "kind": "beat", "low": 30, "high": 120},
    {"id": 4, "name": "trigger 2000-8000 Hz", "kind": "trigger", "low": 2000, "high": 8000},
    {"id": 5, "name": "level", "kind": "level"},
    {"id": 6, "name": "total of 1", "kind": "aggregate"},
]

PALETTE = {
    "background": "#121212", "surface": "#181818", "text": "#c0c0c0",
    "muted": "#808080", "accent": "#ffb300", "highlight": "#facc15",
    "dark": True, "stage": "#121212",
}

# A backdrop's stage is the window's floor, the stock look's bg_elevated.
BACKDROP_STAGE = "#1c1c1c"

# The keys a tags line can hold, and the made-up track --tags sends unless
# it's given one.
TAG_TEXTS = ["title", "artist", "album", "album_artist", "genre", "date"]
TAG_NUMBERS = ["year", "disc_no", "track_no", "duration_ms"]
TEST_TAGS = {
    "title": "Lanterns Over Kettle Bay", "artist": "Marrow Vale",
    "album": "Low Tide Almanac", "album_artist": "Marrow Vale", "genre": "Ambient",
    "date": "2019-04", "year": 2019, "disc_no": 1, "track_no": 3, "duration_ms": 241500,
}


def page_up(n):
    return (n + PAGE - 1) // PAGE * PAGE


def now_ns():
    """The clock a `stamp_ns` is in (`clock_ns` in rox-frames/src/lib.rs)."""
    if WINDOWS:
        return time.time_ns()
    return time.clock_gettime_ns(time.CLOCK_MONOTONIC)


# ── Shared memory ──────────────────────────────────────────────────────────


class Block:
    """One block of shared memory: an fd to lend and this end's view of it.

    On Linux it's a memfd, sealed the way rox seals it (`seal` and
    `seal_cover` in rox-frames/src/map/unix.rs). macOS has no memfd, so it's
    a POSIX shared memory object under a random name, unlinked once it's
    open, and a block the renderer only reads is lent as a second read-only
    open of it (`open` and `open_cover` there). A renderer has to be handed
    the same kind of fd rox hands it: `lseek` answers on a file and fails on
    a shared memory object. On Windows it's a section with no name, which the
    renderer is given a handle to once it runs, with map read alone for a
    block it only reads.
    """

    def __init__(self, name, size, readonly_for_renderer):
        self.size = size
        self.lent = None
        self.access = FILE_MAP_READ if readonly_for_renderer else FILE_MAP_READ | FILE_MAP_WRITE

        if WINDOWS:
            self.lent, self.view = section(size)
            return

        if hasattr(os, "memfd_create"):
            flags = os.MFD_CLOEXEC | getattr(os, "MFD_ALLOW_SEALING", 2)
            self.fd = os.memfd_create(name, flags)
        else:
            self.fd, self.lent = self.shared(name, readonly_for_renderer)

        os.ftruncate(self.fd, size)
        self.view = mmap.mmap(self.fd, size)

        if self.lent is None:
            self.lent = self.fd
            self.seal(readonly_for_renderer)

    @staticmethod
    def shared(name, readonly):
        """A shared memory object's fd, and the one to lend."""
        import _posixshmem

        # 31 bytes is macOS's limit on the name.
        path = f"/{name[:12]}-{os.urandom(8).hex()}"
        fd = _posixshmem.shm_open(path, os.O_CREAT | os.O_EXCL | os.O_RDWR, 0o600)

        lent = fd
        if readonly:
            lent = _posixshmem.shm_open(path, os.O_RDONLY, 0)
        _posixshmem.shm_unlink(path)

        return fd, lent

    def seal(self, readonly):
        seals = F_SEAL_SHRINK | F_SEAL_GROW | F_SEAL_SEAL
        if readonly:
            try:
                fcntl.fcntl(self.fd, F_ADD_SEALS, seals | F_SEAL_FUTURE_WRITE)
                return
            except OSError:
                pass  # before Linux 5.1: the renderer could write, as with rox
        fcntl.fcntl(self.fd, F_ADD_SEALS, seals)

    def u32(self, at, value=None):
        if value is None:
            return struct.unpack_from("<I", self.view, at)[0]
        struct.pack_into("<I", self.view, at, value)

    def u64(self, at, value=None):
        if value is None:
            return struct.unpack_from("<Q", self.view, at)[0]
        struct.pack_into("<Q", self.view, at, value)

    def f32(self, at, value):
        struct.pack_into("<f", self.view, at, value)


def kernel32():
    """kernel32 with the calls used here typed. Left to ctypes' default of
    int, a 64-bit handle or address would come back cut in half."""
    lib = ctypes.WinDLL("kernel32", use_last_error=True)
    handle, dword, size = ctypes.c_void_p, ctypes.c_uint32, ctypes.c_size_t

    lib.CreateFileMappingW.argtypes = [handle, handle, dword, dword, dword, ctypes.c_wchar_p]
    lib.CreateFileMappingW.restype = handle
    lib.MapViewOfFile.argtypes = [handle, dword, dword, dword, size]
    lib.MapViewOfFile.restype = handle
    lib.GetCurrentProcess.restype = handle
    lib.DuplicateHandle.argtypes = [handle, handle, handle, ctypes.POINTER(handle), dword, ctypes.c_int, dword]
    lib.PeekNamedPipe.argtypes = [handle, handle, dword, handle, ctypes.POINTER(dword), handle]
    return lib


def failed(call):
    sys.exit(f"standin: {call} failed: {ctypes.WinError(ctypes.get_last_error())}")


def section(size):
    """A section backed by the page file and this end's view of it
    (rox-frames/src/map/windows.rs)."""
    lib = kernel32()
    page_readwrite, no_file = 4, ctypes.c_void_p(-1)
    handle = lib.CreateFileMappingW(no_file, None, page_readwrite, size >> 32, size & 0xFFFFFFFF, None)
    if not handle:
        failed("CreateFileMappingW")

    address = lib.MapViewOfFile(handle, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, size)
    if not address:
        failed("MapViewOfFile")
    return handle, memoryview((ctypes.c_ubyte * size).from_address(address)).cast("B")


def lend(process, block):
    """The block's handle in the renderer, with only the rights rox gives it
    (`lend` in rox-plugins/src/process.rs). A program the renderer starts
    inherits it at the same value."""
    lib = kernel32()
    copy = ctypes.c_void_p()
    if not lib.DuplicateHandle(lib.GetCurrentProcess(), block.lent, int(process._handle), ctypes.byref(copy), block.access, 1, 0):
        failed("DuplicateHandle")
    return copy.value


class Frames:
    """The frame mapping (`Spec` and `write_header` in layout.rs)."""

    def __init__(self, width, height):
        self.width, self.height = width, height
        # The sizes a frame may be drawn at: the one told now, and the one
        # before while the renderer catches up (`Told::takes` in target.rs).
        self.now, self.before = (width, height), None
        self.stride = width * PIXEL
        self.pixel_bytes = self.stride * height
        self.slot_bytes = page_up(S_PIXELS + self.pixel_bytes)
        self.block = Block("rox-frames", HEADER_BYTES + SLOTS * self.slot_bytes, False)

        view = self.block.view
        view[H_MAGIC:H_MAGIC + 4] = FRAME_MAGIC
        self.block.u32(H_VERSION, FRAME_VERSION)
        self.block.u32(H_WIDTH, width)
        self.block.u32(H_HEIGHT, height)
        self.block.u32(H_STRIDE, self.stride)
        self.block.u32(H_SLOTS, SLOTS)
        self.block.u64(H_SLOT_BYTES, self.slot_bytes)

    def copy(self, slot):
        """rox's copy of a slot (`copy_slot` in read.rs): ("whole", seq,
        pixels), or the reason it isn't one. Every length is this end's own;
        the header the renderer may have rewritten is never read back."""
        at = HEADER_BYTES + slot * self.slot_bytes
        before = self.block.u64(at + S_SEQ)
        if before == 0:
            return ("unwritten",)
        if before & 1:
            return ("torn",)

        size = (self.block.u32(at + S_WIDTH), self.block.u32(at + S_HEIGHT))
        fits = 1 <= size[0] <= self.width and 1 <= size[1] <= self.height
        if not fits or size not in (self.now, self.before):
            return ("wrong size", size)

        # Packed at the frame's own width, from the slot's start.
        start = at + S_PIXELS
        pixels = bytes(self.block.view[start:start + size[0] * size[1] * PIXEL])
        if self.block.u64(at + S_SEQ) != before:
            return ("torn",)
        return ("whole", before, pixels, size)

    def tell(self, size):
        """A size line went: frames at it count from now, and frames at the
        one before still do until the next."""
        self.before, self.now = self.now, size


class CoverBlock:
    """The cover mapping, which this end writes and the renderer only reads
    (`Cover::write` in cover.rs)."""

    def __init__(self):
        self.block = Block("rox-cover", COVER_BYTES, True)
        self.block.view[0:4] = COVER_MAGIC
        self.block.u32(4, COVER_VERSION)
        self.block.u32(COVER_WIDTH, COVER_SIZE)
        self.block.u32(COVER_HEIGHT, COVER_SIZE)
        self.seq = 0

    def write(self, pixels):
        """Odd counter, the pixels, the even counter. Answers the even one.
        None is the transparent square rox writes with no cover."""
        pixels = pixels or bytes(COVER_SIZE * COVER_SIZE * 4)
        self.block.u64(COVER_SEQ, self.seq + 1)
        self.block.view[COVER_PIXELS:COVER_PIXELS + len(pixels)] = pixels
        self.seq += 2
        self.block.u64(COVER_SEQ, self.seq)
        return self.seq


def test_cover():
    """A 2:1 picture letterboxed into the square the way rox fits one
    (`fit` and `letterbox`): transparent bands, then a gradient with a
    white frame, rows 64 to 191."""
    side = COVER_SIZE
    top, bottom = side // 4, side - side // 4
    rows = []
    for y in range(side):
        if y < top or y >= bottom:
            rows.append(bytes(4 * side))
            continue
        row = bytearray()
        for x in range(side):
            edge = x in (0, side - 1) or y in (top, bottom - 1)
            if edge:
                row += b"\xff\xff\xff\xff"
            else:
                row += bytes((x, (y - top) * 2 % 256, 255 - x, 255))
        rows.append(bytes(row))
    return b"".join(rows)


class SpectrumBlock:
    """The spectrum mapping, which this end writes and every granted
    renderer reads (`Spectrum::write` in spectrum.rs, `Writer::step` in
    rox/src/canvas/spectrum.rs). Like rox it writes zeros once when it's
    made, then rows while the music plays, then zeros once when it stops,
    and leaves the counter alone between."""

    def __init__(self):
        self.block = Block("rox-spectrum", SPECTRUM_BYTES, True)

        # Everything from the stamp to the rows' end, built here and copied
        # in with one slice assignment between the two counter stores.
        self.page = bytearray(ROW_LINEAR_BYTES + LINEAR_BINS - SP_STAMP_NS)
        put = lambda fmt, at, *values: struct.pack_into(fmt, self.page, at - SP_STAMP_NS, *values)
        put("<f", SP_RATE, SPECTRUM_RATE)
        put("<I", SP_LOG_BINS, LOG_BINS)
        put("<f", SP_LOG_LOW_HZ, LOG_LOW_HZ)
        put("<f", SP_LOG_HIGH_HZ, LOG_HIGH_HZ)
        put("<I", SP_LINEAR_BINS, LINEAR_BINS)
        put("<f", SP_LINEAR_BIN_HZ, LINEAR_BIN_HZ)
        put("<f", SP_FLOOR_DB, FLOOR_DB)
        put("<f", SP_MAX_DB, MAX_DB)
        put("<I", SP_LOG_AT, ROW_LOG)
        put("<I", SP_LINEAR_AT, ROW_LINEAR)
        put("<I", SP_LOG_BYTES_AT, ROW_LOG_BYTES)
        put("<I", SP_LINEAR_BYTES_AT, ROW_LINEAR_BYTES)
        self.put = put

        self.block.view[0:4] = SPECTRUM_MAGIC
        self.block.u32(4, SPECTRUM_VERSION)
        self.seq = 0
        self.write(None, None, 0)

    def write(self, log_row, linear_row, sample_rate):
        """Rows while music plays, or None for zeros with the playing bit
        clear."""
        playing = log_row is not None
        if not playing:
            log_row, linear_row, sample_rate = [0.0] * LOG_BINS, [0.0] * LINEAR_BINS, 0

        put = self.put
        put(f"<{LOG_BINS}f", ROW_LOG, *log_row)
        put(f"<{LINEAR_BINS}f", ROW_LINEAR, *linear_row)
        start = ROW_LOG_BYTES - SP_STAMP_NS
        self.page[start:start + LOG_BINS] = bytes(round(v * 255) for v in log_row)
        start = ROW_LINEAR_BYTES - SP_STAMP_NS
        self.page[start:start + LINEAR_BINS] = bytes(round(v * 255) for v in linear_row)
        put("<I", SP_FLAGS, PLAYING if playing else 0)
        put("<I", SP_SAMPLE_RATE, sample_rate)
        put("<Q", SP_STAMP_NS, now_ns())

        # Python has no fence. Three stores in program order, which x86-64
        # keeps, are as near atomic as it gets.
        view = self.block.view
        struct.pack_into("<Q", view, SP_SEQ, self.seq + 1)
        view[SP_STAMP_NS:SP_STAMP_NS + len(self.page)] = self.page
        struct.pack_into("<Q", view, SP_SEQ, self.seq + 2)

        self.seq += 2
        self.playing = playing

    def quiet(self):
        """Zeros once, as rox writes them when the music stops."""
        if self.playing:
            self.write(None, None, 0)


# ── The drive ──────────────────────────────────────────────────────────────


class Drive:
    """What the music does over the run, as fractions of it: a rest, a bass
    swell, beats at 120 a minute with hi-hats between them, then a stop. The
    values are made up, shaped like the hub's: a band and the level ease, a
    pulse jumps to 1 and decays, the total wraps at 1."""

    def __init__(self, seconds):
        self.seconds = seconds
        self.start = 0.12 * seconds
        self.beats = 0.45 * seconds
        self.stop = 0.9 * seconds
        self.values = [0.0] * len(POOL)
        self.position = 0.0
        self.last_beat = -1
        self.last_hat = -1

    def playing(self, t):
        return self.start <= t < self.stop

    def step(self, t, dt):
        """The pool's values at `t`, in pool order."""
        band, onset, beat, trigger, level, total = self.values
        decay = math.exp(-16 * dt)

        if self.playing(t):
            self.position += dt
            if t < self.beats:
                swell = (t - self.start) / (self.beats - self.start)
                band = math.sin(math.pi * swell) ** 2
            else:
                beat_at = (t - self.beats) * 2
                n = int(beat_at)
                band = 0.9 * math.exp(-(beat_at - n) / 0.25)
                hit = n != self.last_beat
                hat = int(beat_at + 0.5) != self.last_hat
                self.last_beat, self.last_hat = n, int(beat_at + 0.5)
                onset = 1.0 if hit else onset * decay
                beat = 1.0 if hit else beat * decay
                trigger = 1.0 if hat and not hit else trigger * decay
            level = 0.4 + 0.5 * band
        else:
            # Stopped: everything falls to rest at the bands' own pace.
            band *= math.exp(-6 * dt)
            level *= math.exp(-6 * dt)
            onset, beat, trigger = onset * decay, beat * decay, trigger * decay

        total = (total + band * dt) % 1.0
        self.values = [band, onset, beat, trigger, level, total]
        return [round(v, 4) for v in self.values]

    def spectrum(self):
        """Rows shaped like music: a slope falling toward the top, the bass
        bins following the band, the highs following the trigger."""
        band, _, _, trigger, level, _ = self.values
        log_row = []
        for i in range(LOG_BINS):
            slope = 0.55 - 0.25 * i / LOG_BINS
            bass = band * max(0.0, 1.0 - abs(i - 26) / 12)
            highs = trigger * max(0.0, 1.0 - abs(i - 105) / 15)
            log_row.append(min(1.0, slope * level + 0.45 * bass + 0.4 * highs))
        linear_row = []
        for j in range(LINEAR_BINS):
            hz = j * LINEAR_BIN_HZ
            at = 0 if hz < LOG_LOW_HZ else min(LOG_BINS - 1, int(LOG_BINS * math.log(hz / LOG_LOW_HZ) / math.log(1000)))
            linear_row.append(log_row[at] if j else 0.0)
        return log_row, linear_row


def pointer_events(seconds):
    """(time, event) pairs: moves across the surface, a press and release, a
    scroll, then a leave."""
    events = []
    t0, t1 = 0.2 * seconds, 0.4 * seconds
    t = t0
    while t < t1:
        f = (t - t0) / (t1 - t0)
        events.append((t, {"kind": "move", "x": round(f, 4), "y": round(0.5 + 0.3 * math.sin(6 * f), 4)}))
        t += MOVE_GAP_MS / 1000 * 2
    middle = (t0 + t1) / 2
    events.append((middle, {"kind": "down", "x": 0.5, "y": 0.5, "button": "left"}))
    events.append((middle + 0.1, {"kind": "up", "x": 0.5, "y": 0.5, "button": "left"}))
    events.append((middle + 0.2, {"kind": "scroll", "x": 0.5, "y": 0.5, "dx": 0.0, "dy": -1.0}))
    events.append((t1, {"kind": "leave"}))
    return sorted(events, key=lambda e: e[0])


# ── Starting it ────────────────────────────────────────────────────────────


def platform_key():
    """`<os>-<arch>` as rox's `platform` names it."""
    system = {"linux": "linux", "darwin": "macos", "win32": "windows"}.get(sys.platform, sys.platform)
    machine = platform.machine().lower()
    arch = {"amd64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
    return f"{system}-{arch}"


def on_path(name, path):
    """The first folder on `path` holding a file `name`, or on Windows `name`
    with one of PATHEXT's endings. Like rox, this checks the file exists, not
    that it can run (`on_path`)."""
    endings = [""]
    if WINDOWS:
        # With an ending first: a file without one can't run there.
        endings = [ext for ext in os.environ.get("PATHEXT", ".EXE;.CMD;.BAT;.COM").split(";") if ext] + [""]

    for folder in path.split(os.pathsep):
        for ending in endings:
            candidate = os.path.join(folder, name + ending)
            if folder and os.path.isfile(candidate):
                return candidate
    return None


def launched_python(launcher):
    """The Python the `py` launcher would run (`launched_python`), which rox
    starts in its place."""
    asked = [launcher, "-3", "-c", "import sys; sys.stdout.write(sys.executable)"]
    try:
        said = subprocess.run(asked, capture_output=True, timeout=5, text=True).stdout.strip()
    except (OSError, subprocess.TimeoutExpired):
        return None
    return said if os.path.isabs(said) and os.path.isfile(said) else None


def speaks_python3(program):
    """rox's probe (`speaks_python3`): a clean exit and "Python 3" first on
    stdout or stderr, within 5 seconds."""
    try:
        done = subprocess.run([program, "--version"], capture_output=True, timeout=5, text=True)
    except (OSError, subprocess.TimeoutExpired):
        return False
    says = lambda text: text.lstrip().startswith("Python 3")
    return done.returncode == 0 and (says(done.stdout) or says(done.stderr))


# Rust's `trim` drops Unicode White_Space, which isn't quite str.strip's set.
WHITE_SPACE = "\t\n\x0b\x0c\r \x85\xa0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007\u2008\u2009\u200a\u2028\u2029\u202f\u205f\u3000"
BIDI = {0x061C, 0x200E, 0x200F, *range(0x202A, 0x202F), *range(0x2066, 0x206A)}


def misleads(c):
    """A control character, or a bidi mark, embedding, override or isolate
    (`misleads` in rox-plugins/src/manifest.rs)."""
    return unicodedata.category(c) == "Cc" or ord(c) in BIDI


def single_line(text, max_bytes):
    """Each control character and line break as a space, runs of spaces
    closed up, cut at `max_bytes` on a character boundary."""
    spaced = "".join(" " if unicodedata.category(c) == "Cc" or c in "\u2028\u2029" else c for c in text)
    line = " ".join(word for word in spaced.split(" ") if word)
    if len(line.encode()) <= max_bytes:
        return line

    dots = "..."[:min(max_bytes, 3)]
    head = line.encode()[:max_bytes - len(dots)].decode("utf-8", "ignore")
    return head.rstrip() + dots


def held_tags(given):
    """A tags line's object as rox would send it: text held to one line of
    TAG_BYTES, and a key left out when it's empty or 0. Raises ValueError for
    a key or a value rox never sends."""
    held = {}
    for key, value in given.items():
        if key in TAG_TEXTS and isinstance(value, str):
            value = single_line(value, TAG_BYTES)
        elif key in TAG_NUMBERS and type(value) is int and 0 <= value < 2**32:
            pass
        else:
            raise ValueError(f"rox never sends {key!r} as {value!r}")
        if value:
            held[key] = value
    return held


def rust_round(x):
    """Rust's `f64::round`: halves away from zero, where Python's goes to even."""
    return math.copysign(math.floor(abs(x) + 0.5), x)


def is_number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def decimals_of(n):
    for places in range(DECIMALS_MAX):
        scaled = n * 10 ** places
        if abs(scaled - rust_round(scaled)) < 1e-6:
            return places
    return DECIMALS_MAX


def accept(setting, value):
    """`value` as the renderer is sent it, or None when the setting doesn't
    take it (`accept` in renderer_settings.rs). A stepped number lands on
    its step, rounded to the step's decimals, and goes out whole when its
    min, max and step all are."""
    kind = setting.get("type")
    if kind == "enum":
        ok = isinstance(value, str) and any(c["value"] == value for c in setting.get("choices", []))
        return value if ok else None
    if kind == "bool":
        return value if isinstance(value, bool) else None
    if kind != "number":
        return None

    low, high, step = setting.get("min"), setting.get("max"), setting.get("step")
    if not is_number(low) or not is_number(high) or not is_number(value) or not math.isfinite(value):
        return None
    if not low <= value <= high:
        return None
    if step is None:
        return float(value)

    places = max(decimals_of(low), decimals_of(step))
    snapped = low + rust_round((value - low) / step) * step
    snapped = min(max(rust_round(snapped * 10 ** places) / 10 ** places, low), high)
    whole = all(float(n).is_integer() and abs(n) < 2 ** 53 for n in (low, high, step))
    return int(snapped) if whole else float(snapped)


def default_of(setting):
    """What a target holds until the user picks (`default_value`)."""
    given = setting.get("default")
    if given is not None and accept(setting, given) is not None:
        return accept(setting, given)
    kind = setting.get("type")
    if kind == "enum":
        return setting["choices"][0]["value"]
    if kind == "bool":
        return False
    return accept(setting, setting["min"])


def check_settings(declared):
    """None when rox takes this `settings` list, or the one reason it
    refuses the manifest with, in its words (`check` in
    renderer_settings.rs)."""
    if not isinstance(declared, list):
        return "renderer.json: the renderer's settings aren't a list"
    if len(declared) > MAX_SETTINGS:
        return f"renderer.json: a renderer declares more than {MAX_SETTINGS} settings"

    def plain(text):
        if not isinstance(text, str):
            return "isn't text"
        if text.strip(WHITE_SPACE) == "":
            return "is empty"
        if len(text.strip(WHITE_SPACE)) > TEXT_MAX:
            return f"is over {TEXT_MAX} characters"
        if any(misleads(c) for c in text):
            return "has a control or direction character"
        return None

    for at, setting in enumerate(declared):
        def refuse(why):
            return f"renderer.json: setting {at} {why}"

        # What serde would refuse before rox's own rules see it.
        if not isinstance(setting, dict) or not all(isinstance(setting.get(f), str) for f in ("key", "type", "title")):
            return refuse("needs a key, a type and a title, each text")
        if not all(setting.get(f) is None or is_number(setting.get(f)) for f in ("min", "max", "step")):
            return refuse("has a min, max or step that isn't a number")
        choices = setting.get("choices", [])
        if not isinstance(choices, list) or not all(
            isinstance(c, dict) and isinstance(c.get("value"), str) and isinstance(c.get("label"), str) for c in choices
        ):
            return refuse("has choices that aren't each a value and a label, as text")

        key = setting["key"]
        key_ok = (
            0 < len(key.encode()) <= KEY_MAX
            and "a" <= key[0] <= "z"
            and all(c.isascii() and (c.islower() or c.isdigit() or c == "_") for c in key)
        )
        if not key_ok:
            return refuse(f"has a key that isn't a lowercase name of at most {KEY_MAX} letters, digits and underscores")
        if any(earlier.get("key") == key for earlier in declared[:at]):
            return refuse("has the same key as one before it")
        why = plain(setting["title"])
        if why:
            return refuse(f"has a title that {why}")

        kind = setting["type"]
        if kind not in ("enum", "bool", "number"):
            continue
        if setting.get("apply", "line") not in ("line", "restart"):
            return refuse("has an apply that isn't line or restart")

        ranged = any(setting.get(f) is not None for f in ("min", "max", "step"))
        if kind == "enum":
            if ranged:
                return refuse("is an enum with a min, max or step")
            if not 1 <= len(choices) <= MAX_CHOICES:
                return refuse(f"needs 1 to {MAX_CHOICES} choices")
            for ix, choice in enumerate(choices):
                value = choice["value"]
                if value == "" or len(value.encode()) > VALUE_MAX or any(misleads(c) for c in value):
                    return refuse(f"has a choice value that's empty, over {VALUE_MAX} bytes or holds a control character")
                if any(c["value"] == value for c in choices[:ix]):
                    return refuse("offers the same choice twice")
                why = plain(choice["label"])
                if why:
                    return refuse(f"has a choice label that {why}")
        elif kind == "bool":
            if ranged or choices:
                return refuse("is a bool with choices or a range")
        else:
            if choices:
                return refuse("is a number with choices")
            low, high, step = setting.get("min"), setting.get("max"), setting.get("step")
            if low is None or high is None:
                return refuse("is a number without a min and a max")
            if not (math.isfinite(low) and math.isfinite(high) and low < high):
                return refuse("has a range that isn't min below max")
            if step is not None and not (math.isfinite(step) and step > 0):
                return refuse("has a step that isn't above 0")

        if setting.get("default") is not None and accept(setting, setting["default"]) is None:
            return refuse("has a default it doesn't take")

    return None


def restarts(declared, old, new):
    """Whether going from `old` to `new` moves a setting the renderer reads
    only at its start (`restarts`)."""
    return [s["key"] for s in declared if s.get("apply") == "restart" and old.get(s["key"]) != new.get(s["key"])]


def settings_for(declared, stored):
    """The settings a session is sent (`values` in
    rox-plugins/src/renderer_settings.rs): every declared key of a type this
    knows, the stored value where the declaration takes it, the default
    where it doesn't. Answers them and the stored keys set aside."""
    known = [s for s in declared if s.get("type") in ("enum", "bool", "number")]
    out, dropped = {}, []
    for setting in known:
        key = setting["key"]
        if key in stored and accept(setting, stored[key]) is not None:
            out[key] = accept(setting, stored[key])
        else:
            if key in stored:
                dropped.append(key)
            out[key] = default_of(setting)
    dropped += [key for key in stored if key not in {s["key"] for s in known}]
    return out, dropped


def entry(folder, path):
    """The command rox would start for the renderer in `folder`
    (`entry_for` in rox-plugins/src/manifest.rs)."""
    with open(os.path.join(folder, "renderer.json"), encoding="utf-8") as f:
        manifest = json.load(f)

    if "script" in manifest["entry"]:
        script = manifest["entry"]["script"]
        names = ["python3", "python"] if script["interpreter"] == "python3" else [script["interpreter"]]
        if WINDOWS and script["interpreter"] == "python3":
            names.insert(0, "py")
        for name in names:
            found = on_path(name, path)
            if found and name == "py":
                found = launched_python(found)
            if found and (script["interpreter"] != "python3" or speaks_python3(found)):
                return [found, *script.get("args", []), os.path.join(folder, script["path"])], manifest
        sys.exit(f"standin: interpreter {script['interpreter']} not found")

    builds = manifest["entry"]["native"]
    key = platform_key()
    if key not in builds:
        sys.exit(f"standin: no build for {key}")
    return [os.path.join(folder, builds[key])], manifest


def environment(folder, program_folders, extra):
    """The environment rox builds from an empty one (`prepare` in
    rox-plugins/src/env.rs), then the renderer's own variables."""
    passes = set(ALLOWED) | {n.strip() for n in os.environ.get("ROX_PLUGIN_ENV", "").split(",") if n.strip()}
    if WINDOWS:
        # Python upper-cases these names, and Windows doesn't tell the cases apart.
        passes = {name.upper() for name in passes}
    env = {k: v for k, v in os.environ.items() if k in passes or k.startswith("LC_")}

    search = ([os.path.join(folder, "bin")] if folder else []) + program_folders
    search.append(os.environ.get("PATH", ""))
    env["PATH"] = os.pathsep.join(p for p in search if p)
    env.update(PYTHONDONTWRITEBYTECODE="1", PYTHONUNBUFFERED="1", PYTHONUTF8="1")
    env.update(extra)
    return env


PLACE_FDS = """\
import os, sys
first, count = int(sys.argv[1]), int(sys.argv[2])
high = [int(fd) for fd in sys.argv[3:3 + count]]
for i, fd in enumerate(high):
    os.dup2(fd, first + i)
    os.close(fd)
os.execvp(sys.argv[3 + count], sys.argv[3 + count:])
"""


def spawn(command, cwd, env, lent):
    """Starts `command` leading its own process group with `lent` at fd 3
    and up, in order. Each is moved past fd 20 first and placed by a Python
    that then execs the renderer, so no fd this process holds can land on one.

    On Windows the renderer starts with no console window and none of the
    blocks, which `lend` puts in it once it runs."""
    if WINDOWS:
        return subprocess.Popen(
            command,
            cwd=cwd,
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )

    # Python places them, not /bin/sh: dash, Debian's and Ubuntu's sh, refuses a
    # redirection from an fd above 9.
    high = [fcntl.fcntl(fd, getattr(fcntl, "F_DUPFD_CLOEXEC", fcntl.F_DUPFD), 20) for fd in lent]
    process = subprocess.Popen(
        [sys.executable, "-I", "-c", PLACE_FDS, str(FIRST_FD), str(len(high)), *map(str, high), *command],
        cwd=cwd,
        env=env,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        pass_fds=high,
        start_new_session=True,
    )
    for fd in high:
        os.close(fd)
    return process


def kill(process):
    """Ends the renderer and everything it started, as its process group or
    rox's job object does."""
    if WINDOWS:
        subprocess.run(["taskkill", "/T", "/F", "/PID", str(process.pid)], capture_output=True)
        return
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass


def bytes_waiting(pipe):
    """How much sits unread in a pipe."""
    if WINDOWS:
        waiting = ctypes.c_uint32()
        kernel32().PeekNamedPipe(msvcrt.get_osfhandle(pipe.fileno()), None, 0, None, ctypes.byref(waiting), None)
        return waiting.value
    return struct.unpack("i", fcntl.ioctl(pipe.fileno(), termios.FIONREAD, b"\0" * 4))[0]


def foreign_texture(system):
    """Another system's `texture`, out of the samples in hello/ beside this."""
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "hello", f"{system}.jsonl")
    with open(path, encoding="utf-8") as f:
        return json.loads(f.read().splitlines()[-1])["texture"]


# ── The session ────────────────────────────────────────────────────────────


class Report:
    def __init__(self):
        self.copied = 0
        self.torn = 0
        self.unwritten = 0
        self.wrong_size = 0
        self.texture = 0
        self.old = 0
        self.lines = 0
        self.announces = 0
        self.other_lines = 0
        self.refused_run = 0
        self.longest_refused_run = 0
        self.last_seq = 0
        self.protocol = []
        self.hashes = set()
        self.waiting_at_resume = 0
        self.flooded = False
        self.exit = None
        self.exited_in_grace = None
        self.size_lines = 0
        self.sizes = set()
        self.fps_held = None
        self.fps_lifted = None
        self.files_asked = 0
        self.files_refused = 0

    def refused(self):
        return self.unwritten + self.wrong_size + self.texture

    def as_dict(self, seconds, seconds_running):
        """`seconds_running` leaves the pause out: nothing is copied in it."""
        return {
            "frames": self.copied,
            "distinct": len(self.hashes),
            "torn": self.torn,
            "refused": self.refused(),
            "unwritten": self.unwritten,
            "wrong_size": self.wrong_size,
            "texture_without_texture": self.texture,
            "old": self.old,
            "lines": self.lines,
            "announces": self.announces,
            "other_lines": self.other_lines,
            "announces_per_second": round(self.announces / seconds, 1) if seconds else 0,
            "fps": round(self.copied / seconds_running, 1) if seconds_running else 0,
            "fps_under_max": self.fps_held,
            "fps_after_max": self.fps_lifted,
            "longest_refused_run": self.longest_refused_run,
            "size_lines": self.size_lines,
            "sizes": sorted(f"{w}x{h}" for w, h in self.sizes),
            "flooded": self.flooded,
            "protocol": self.protocol[:20],
            "bytes_waiting_at_resume": self.waiting_at_resume,
            "files_asked": self.files_asked,
            "files_refused": self.files_refused,
            "exit": self.exit,
            "exited_within_grace": self.exited_in_grace,
        }


FILES_REFUSED = "not a file or folder rox hands over"  # files::REFUSED
FILES_LIST_DEFAULT = 200  # files::LIST_DEFAULT
FILES_LIST_MAX = 1000  # files::LIST_MAX


def files_answer(line, folders):
    """The answer to a `files` request, as rox makes it (`files.rs` in
    rox-plugins and target/files.rs): the folder roots, a page of a folder, or a
    file's path. Paths are resolved and held to the folders, and every refusal
    reads the same. None when the line isn't a request."""
    if not line.startswith(b'{"files"'):
        return None
    try:
        body = json.loads(line)["files"]
        rid = body["id"]
    except (ValueError, KeyError, TypeError):
        return None
    if not isinstance(rid, int) or isinstance(rid, bool) or rid < 0:
        return None

    roots = [os.path.realpath(folder) for folder in folders]

    def inside(path):
        if not isinstance(path, str) or not os.path.isabs(path):
            return None
        real = os.path.realpath(path)
        for root in roots:
            try:
                if os.path.commonpath([real, root]) == root:
                    return real
            except ValueError:
                continue
        return None

    def answer(result=None, error=None):
        if error is not None:
            return {"files": {"id": rid, "error": error}}
        return {"files": {"id": rid, "result": result}}

    ask = body.get("ask")
    if ask == "roots":
        return answer({"folders": [{"name": "folder", "path": root} for root in roots]})

    if ask == "list":
        limit = body.get("limit", FILES_LIST_DEFAULT)
        if limit is None:
            limit = FILES_LIST_DEFAULT
        if not isinstance(limit, int) or not 1 <= limit <= FILES_LIST_MAX:
            return answer(error=f"files.list takes a limit from 1 to {FILES_LIST_MAX}")
        folder = inside(body.get("path"))
        if folder is None or not os.path.isdir(folder):
            return answer(error=FILES_REFUSED)
        after = body.get("after")
        names = sorted(n for n in os.listdir(folder) if after is None or n > after)
        entries, next_name = [], None
        for name in names:
            if len(entries) == limit:
                next_name = entries[-1]["name"]
                break
            at = inside(os.path.join(folder, name))
            if at is None:
                continue
            if os.path.isfile(at):
                entries.append({"name": name, "kind": "file", "size": os.path.getsize(at)})
            elif os.path.isdir(at):
                entries.append({"name": name, "kind": "folder"})
        return answer({"path": folder, "entries": entries, "next": next_name})

    if ask == "open":
        at = inside(body.get("path"))
        if at is None or not os.path.isfile(at):
            return answer(error=FILES_REFUSED)
        return answer({"how": "path", "path": at, "size": os.path.getsize(at)})

    if ask == "close":
        return answer(None)

    return answer(error="a files request names its ask: roots, list, open or close")


def parse_announce(line):
    """`f <n> <slot>`, `t <n>` or `t <n> <w> <h>` as rox reads them
    (`parse_announce`, `parse_texture_announce` and
    `parse_sized_texture_announce` in lib.rs): at most ANNOUNCE_MAX bytes with
    the ending, digits and nothing else. The ending is `\\n`, or the `\\r\\n` a
    text-mode stdout writes on Windows (`body`)."""
    if len(line) > ANNOUNCE_MAX:
        return None
    body = line[:-1] if line.endswith(b"\n") else line
    body = body[:-1] if body.endswith(b"\r") else body
    parts = body.split(b" ")
    digits = lambda b: b != b"" and all(48 <= c <= 57 for c in b)
    if len(parts) == 3 and parts[0] == b"f" and digits(parts[1]) and parts[2] in (b"0", b"1"):
        return ("f", int(parts[1]), int(parts[2]))
    if len(parts) == 2 and parts[0] == b"t" and digits(parts[1]):
        return ("t", int(parts[1]), None)
    if len(parts) == 4 and parts[0] == b"t" and all(digits(part) for part in parts[1:]):
        return ("t", int(parts[1]), None)
    return None


def cache_dir(chosen):
    path = chosen or os.path.join(tempfile.gettempdir(), "rox-standin-cache")
    os.makedirs(path, exist_ok=True)
    return os.path.abspath(path)


def run(args):
    width, height = args.size
    manifest = {}
    if not args.command:
        with open(os.path.join(args.target[0], "renderer.json"), encoding="utf-8") as f:
            manifest = json.load(f).get("capabilities", {}).get("renderer", {})
    resizes = manifest.get("resizes") is True or args.resizes
    declared = manifest.get("settings", [])
    refused = check_settings(declared)
    if refused:
        sys.exit(f"standin: rox refuses this manifest: {refused}")

    # A renderer that resizes gets the mapping at --frames and draws at
    # --size first. One that doesn't gets one size for the whole session.
    mapped = args.frames or args.size if resizes else args.size
    if resizes and (width > mapped[0] or height > mapped[1]):
        sys.exit("standin: --size has to fit inside --frames")
    frames = Frames(*mapped)
    frames.now = (width, height)
    cover = CoverBlock() if args.cover else None
    spectrum = SpectrumBlock() if args.spectrum else None

    # The handles in rox's order (`places` in rox-services/src/renderers.rs).
    lent = [frames.block]
    named = [None]
    extra = {
        "ROX_RENDER_API": str(API),
        "ROX_FRAMES_WIDTH": str(frames.width),
        "ROX_FRAMES_HEIGHT": str(frames.height),
        # rox makes one per renderer under its data folder. This one is kept
        # between runs, as rox's is, and nothing confines the renderer to it.
        "ROX_CACHE_DIR": cache_dir(args.cache),
    }
    if not WINDOWS:
        extra["ROX_FRAMES_FD"] = str(FIRST_FD)
    hello = {"hello": API, "width": width, "height": height, "handle": 0, "host": args.host, "locale": args.locale}
    if resizes:
        hello["frames"] = {"width": frames.width, "height": frames.height}
    settings = None
    if declared or args.settings is not None:
        stored = args.settings or {}
        settings, dropped = settings_for(declared, stored) if declared else (stored, [])
        if dropped:
            print(f"standin: set aside settings the manifest doesn't take: {', '.join(dropped)}", file=sys.stderr)
        hello["settings"] = settings
    if args.max_fps:
        hello["max_fps"] = args.max_fps
    if cover:
        hello["cover"] = {"width": COVER_SIZE, "height": COVER_SIZE}
        lent.append(cover.block)
        named.append("cover")
    if args.foreign_texture:
        hello["texture"] = foreign_texture(args.foreign_texture)
    if spectrum:
        hello["spectrum"] = {
            "bytes": SPECTRUM_BYTES, "log_bins": LOG_BINS,
            "linear_bins": LINEAR_BINS, "rate": SPECTRUM_RATE,
        }
        lent.append(spectrum.block)
        named.append("spectrum")

    # On Linux and macOS a block is at a known fd before the renderer runs. On
    # Windows its handle's value is known only once it does.
    if not WINDOWS:
        for at, name in enumerate(named[1:], FIRST_FD + 1):
            extra[f"ROX_{name.upper()}_FD"] = str(at)
            hello[name]["fd"] = at

    folder = os.path.abspath(args.target[0]) if not args.command else None
    env = environment(folder, args.program_folders, extra)
    if folder:
        command, _ = entry(folder, env["PATH"])
    else:
        command = args.target
    process = spawn(command, folder or os.getcwd(), env, [] if WINDOWS else [block.lent for block in lent])
    if WINDOWS:
        for block, name in zip(lent, named):
            (hello[name] if name else hello)["handle"] = lend(process, block)

    report = Report()
    announced = queue.Queue()
    answers = queue.Queue()
    reading = threading.Event()
    reading.set()
    ready = threading.Event()
    flood = {"since": None, "lines": 0, "over": 0}
    # What the reader took off the pipe before it saw the pause.
    held = [0]

    def note_line(at):
        # The flood rule, counted the way `Rate::note` counts it.
        span = FLOOD_SPAN_MS / 1000
        since = flood["since"] if flood["since"] is not None else at
        spans = int((at - since) / span)
        if spans > 0:
            over = flood["lines"] > FLOOD_LINES
            flood["over"] = flood["over"] + 1 if over and spans == 1 else 0
            flood["lines"] = 0
            since += span * spans
        flood["since"] = since
        flood["lines"] += 1
        if flood["over"] + (flood["lines"] > FLOOD_LINES) >= FLOOD_SPANS:
            report.flooded = True

    def read_stdout():
        # While paused rox reads nothing, so a renderer that keeps announcing
        # fills its own pipe.
        while True:
            reading.wait()
            line = process.stdout.readline()
            if not line:
                return
            if not reading.is_set():
                held[0] = len(line)
                reading.wait()
            report.lines += 1
            note_line(time.monotonic())
            parsed = parse_announce(line)
            if parsed:
                report.announces += 1
                announced.put(parsed)
            elif args.folder and (asked := files_answer(line.rstrip(b"\r\n"), args.folder)):
                report.files_asked += 1
                report.files_refused += "error" in asked["files"]
                answers.put(asked)
            else:
                report.other_lines += 1
                if line in (b"ready\n", b"ready\r\n"):
                    ready.set()

    def read_stderr():
        for line in process.stderr:
            text = line[:STDERR_LINE].decode("utf-8", "replace").rstrip("\n")
            print(f"renderer: {text}", file=sys.stderr)

    readers = [threading.Thread(target=read, daemon=True) for read in (read_stdout, read_stderr)]
    for reader in readers:
        reader.start()

    stdin = process.stdin.fileno()
    outgoing = queue.Queue(maxsize=WRITER_LINES)

    def write_stdin():
        # A pipe to a child blocks on Windows, so a thread writes the lines,
        # as rox's does there. None ends it.
        for line in iter(outgoing.get, None):
            try:
                process.stdin.write(line)
                process.stdin.flush()
            except OSError:
                break
        try:
            process.stdin.close()
        except OSError:
            pass

    if WINDOWS:
        threading.Thread(target=write_stdin, daemon=True).start()
    else:
        os.set_blocking(stdin, False)
    # Whole lines with their messages. The first may be partly written.
    pending = []
    partly = [0]

    def send(message):
        pending.append((message, json.dumps(message, separators=(",", ":")).encode() + b"\n"))

    def flush():
        # rox never waits on a renderer's stdin: what doesn't fit waits.
        while WINDOWS and pending:
            try:
                outgoing.put_nowait(pending[0][1])
            except queue.Full:
                return
            pending.pop(0)

        while pending:
            try:
                n = os.write(stdin, pending[0][1][partly[0]:])
            except BlockingIOError:
                return
            except BrokenPipeError:
                pending.clear()
                partly[0] = 0
                return
            partly[0] += n
            if partly[0] == len(pending[0][1]):
                pending.pop(0)
                partly[0] = 0

    def stale_for_pause():
        # What rox drops at a pause (`Outbox::pause` in target.rs): waiting
        # pointer events and signals, but for a line saying playback stopped,
        # and never a line it began writing.
        newest = next((m for m, _ in reversed(pending) if "signals" in m), None)
        keep = pending[:1] if partly[0] else []
        for message, line in pending[len(keep):]:
            stale = "pointer" in message or ("signals" in message and (message is not newest or message["playing"]))
            if not stale:
                keep.append((message, line))
        pending[:] = keep

    drive = Drive(args.seconds)
    # A backdrop sits under the panels, and rox sends it no pointer.
    pointer = pointer_events(args.seconds) if args.host != "backdrop" else []

    # The sizes to tell, spread across the run, and the settings changes at
    # their times.
    sizes = [] if not resizes else [
        ((i + 1) * args.seconds / (len(args.resize) + 1), size) for i, size in enumerate(args.resize)
    ]
    changes = sorted(args.set, key=lambda change: change[2])
    stored = dict(args.settings or {})
    pause_at, resume_at = 0.6 * args.seconds, 0.6 * args.seconds + 0.5
    # The limit holds from hello and goes a third of the way in, so a renderer that reads it
    # only at its start shows.
    lift_at = 0.3 * args.seconds if args.max_fps else None
    first_at = lifted = None
    paused = False
    settle_until = drive.stop + min(1.0, 0.1 * args.seconds)
    dumped = set()

    # The first paint's lines in rox's order: the cover, transparent with
    # nothing playing yet, goes ahead of the pool (`drive` in target.rs).
    send(hello)
    if cover:
        cover.write(None)
        send({"cover": None})
    send({"pool": [] if args.empty_pool else POOL})
    if args.palette:
        stage = BACKDROP_STAGE if args.host == "backdrop" else PALETTE["stage"]
        send({"palette": {**PALETTE, "stage": stage}})
    # The tempo rides the spectrum grant. Nothing plays yet, so rox has none.
    tempo = args.tempo if args.spectrum else False
    if tempo is not False:
        send({"tempo": None})
    if args.tags is not None:
        send({"tags": {}})
    flush()

    # The drive's clock starts once the renderer prints `ready`, for a test
    # that has to see the rest before the music.
    if args.ready and not ready.wait(READY_WAIT):
        kill(process)
        sys.exit(f"standin: the renderer didn't print ready within {READY_WAIT} seconds")

    started = time.monotonic()
    next_signals = next_frame = next_spectrum = started
    covered = False
    tempo_told = False
    tags_told = False
    last_step = started
    running_time = 0.0

    while True:
        now = time.monotonic()
        t = now - started
        if t >= args.seconds or process.poll() is not None:
            break

        # A pause, as when nothing shows the target: told, then nothing goes
        # and nothing is read until the resume.
        if not paused and pause_at <= t < resume_at:
            paused = True
            stale_for_pause()
            send({"pause": True})
            flush()
            time.sleep(0.01)
            reading.clear()
        elif paused and t >= resume_at:
            paused = False
            # A reader still in its read has nothing to count, and on Windows
            # looking into the pipe would wait for it.
            if held[0] or not WINDOWS:
                report.waiting_at_resume = held[0] + bytes_waiting(process.stdout)
            held[0] = 0
            reading.set()
            send({"pause": False})

        playing = drive.playing(t)
        if not paused:
            running_time += now - last_step
        dt, last_step = now - last_step, now
        values = drive.step(t, dt)

        # The cover follows the track, and waits out a pause as rox's does.
        if cover and playing != covered and not paused:
            covered = playing
            square = cover.write(test_cover() if playing else None)
            send({"cover": square if playing else None})

        # The tempo follows the track the same way: told when it starts and
        # when the music stops.
        if tempo is not False and playing != tempo_told and not paused:
            tempo_told = playing
            send({"tempo": tempo if playing else None})

        if args.tags is not None and playing != tags_told and not paused:
            tags_told = playing
            send({"tags": args.tags if playing else {}})

        # A target's pause doesn't stop it: rox writes for every session.
        if spectrum and not playing:
            spectrum.quiet()
        elif spectrum and now >= next_spectrum:
            next_spectrum = now + 1 / SPECTRUM_RATE
            log_row, linear_row = drive.spectrum()
            spectrum.write(log_row, linear_row, 48000)

        # Signals go with each paint while music plays, then for a moment
        # while they settle, saying playback stopped, then none.
        if not paused and now >= next_signals:
            next_signals = now + 1 / SIGNALS_RATE
            if playing or drive.stop <= t < settle_until:
                send({
                    "signals": [] if args.empty_pool else values,
                    "time": round(drive.position, 3),
                    "playing": playing,
                })

        while not paused and pointer and pointer[0][0] <= t:
            send({"pointer": pointer.pop(0)[1]})

        # A size and a setting wait out a pause, as rox's do.
        while not paused and sizes and sizes[0][0] <= t:
            size = held_to(sizes.pop(0)[1], (frames.width, frames.height))
            frames.tell(size)
            report.size_lines += 1
            send({"size": {"width": size[0], "height": size[1]}})
        while not paused and changes and changes[0][2] <= t:
            key, value, _ = changes.pop(0)
            stored[key] = value
            changed, _ = settings_for(declared, stored) if declared else (dict(stored), [])
            if changed == settings:
                continue
            moved = restarts(declared, settings or {}, changed)
            settings = changed
            if moved:
                # rox starts the session again with these in hello, which a
                # stand-in with one session can't.
                print(f"standin: changed a setting read at the start ({', '.join(moved)}): rox would start the renderer again", file=sys.stderr)
                continue
            send({"settings": settings})

        if first_at is None and report.copied:
            first_at = t
        if lift_at is not None and t >= lift_at:
            lift_at = None
            lifted = (t, report.copied)
            if first_at is not None and t > first_at:
                report.fps_held = round(report.copied / (t - first_at), 1)
            send({"max_fps": None})
        elif lifted and report.fps_lifted is None and t >= pause_at - 0.05:
            report.fps_lifted = round((report.copied - lifted[1]) / (t - lifted[0]), 1)

        # The display: the newest announce waiting, copied once a frame.
        if not paused and now >= next_frame:
            next_frame = now + 1 / DISPLAY_RATE
            newest = None
            while True:
                try:
                    newest = announced.get_nowait()
                except queue.Empty:
                    break
            if newest:
                take(newest, frames, report, args, dumped)

        while not paused:
            try:
                send(answers.get_nowait())
            except queue.Empty:
                break

        flush()
        time.sleep(0.002)

    # Closing stdin asks it to go. After the grace it's killed, with its group.
    if WINDOWS:
        try:
            outgoing.put(None, timeout=GRACE_MS / 1000)
        except queue.Full:
            pass
    else:
        os.set_blocking(stdin, True)
        try:
            process.stdin.close()
        except BrokenPipeError:
            pass
    try:
        process.wait(timeout=GRACE_MS / 1000)
        report.exited_in_grace = True
    except subprocess.TimeoutExpired:
        report.exited_in_grace = False
        # With --ready a slow renderer still gets to finish, so a test reads
        # what it wrote whatever the machine's load.
        try:
            process.wait(timeout=READY_WAIT if args.ready else 0)
        except subprocess.TimeoutExpired:
            pass
        kill(process)
        process.wait()
    report.exit = process.returncode

    # Each reader ends at its pipe's end, and only then is the pipe closed: one
    # still reading, under a child that outlived the renderer, keeps it.
    for reader, pipe in zip(readers, (process.stdout, process.stderr)):
        reader.join(timeout=1)
        if not reader.is_alive():
            pipe.close()
    return report, time.monotonic() - started, running_time


def held_to(size, extent):
    """A size inside the mapping with its shape kept (`held_to` in target.rs)."""
    if size[0] <= extent[0] and size[1] <= extent[1]:
        return size
    k = min(extent[0] / size[0], extent[1] / size[1])
    return (max(1, min(int(size[0] * k), extent[0])), max(1, min(int(size[1] * k), extent[1])))


def take(announce, frames, report, args, dumped):
    """One announce as rox's supervisor handles it (`copy` and
    `show_texture` in target.rs)."""
    kind, n, slot = announce
    if kind == "t":
        # No texture is lent here, so a `t` is refused as rox refuses it.
        report.texture += 1
        note_refused(report, True)
        return

    read = frames.copy(slot)
    if read[0] == "torn":
        report.torn += 1
        return
    if read[0] != "whole":
        if read[0] == "unwritten":
            report.unwritten += 1
        else:
            report.wrong_size += 1
            told = f"{frames.now[0]}x{frames.now[1]}"
            report.protocol.append(f"frame {n}: size words {read[1]}, it was told {told}")
        note_refused(report, True)
        return

    _, seq, pixels, size = read
    note_refused(report, False)
    if seq <= report.last_seq:
        report.old += 1
        return
    report.last_seq = seq

    # rox goes by the counter alone. The guide's protocol says more, and a
    # renderer that breaks it works by luck.
    if seq != 2 * n + 2 or slot != n % 2:
        report.protocol.append(f"frame {n} in slot {slot}: counter {seq}, the guide's is {2 * n + 2} in slot {n % 2}")

    report.copied += 1
    report.hashes.add(hashlib.blake2b(pixels, digest_size=16).digest())
    report.sizes.add(size)

    if n in args.dump and n not in dumped:
        dumped.add(n)
        path = os.path.join(args.dump_dir, f"frame-{n}.ppm")
        rgb = bytearray()
        for i in range(0, len(pixels), 4):
            rgb += pixels[i:i + 3]
        with open(path, "wb") as f:
            f.write(f"P6\n{size[0]} {size[1]}\n255\n".encode() + bytes(rgb))


def note_refused(report, refused):
    report.refused_run = report.refused_run + 1 if refused else 0
    report.longest_refused_run = max(report.longest_refused_run, report.refused_run)


def timed_setting(text):
    """`KEY=VALUE@SECONDS`: VALUE as JSON where it parses, as a string where
    it doesn't, so `look=ice@2` and `rate=30@4.5` both read."""
    change, at, seconds = text.rpartition("@")
    key, eq, value = change.partition("=")
    if not at or not eq or not key:
        raise argparse.ArgumentTypeError("KEY=VALUE@SECONDS")
    try:
        value = json.loads(value)
    except ValueError:
        pass
    try:
        return key, value, float(seconds)
    except ValueError:
        raise argparse.ArgumentTypeError("SECONDS is a number") from None


def tempo_arg(text):
    if text == "none":
        return None
    try:
        bpm = float(text)
    except ValueError:
        raise argparse.ArgumentTypeError("a number of beats a minute, or none") from None
    if not math.isfinite(bpm) or not TEMPO_SLOWEST <= bpm <= TEMPO_FASTEST:
        raise argparse.ArgumentTypeError(f"from {TEMPO_SLOWEST:g} to {TEMPO_FASTEST:g} beats a minute, or none")
    return bpm


def size(text):
    width, _, height = text.partition("x")
    width, height = int(width), int(height)
    if not (WIDTH_MIN <= width <= WIDTH_MAX and HEIGHT_MIN <= height <= HEIGHT_MAX):
        raise argparse.ArgumentTypeError(f"from {WIDTH_MIN}x{HEIGHT_MIN} to {WIDTH_MAX}x{HEIGHT_MAX}")
    return width, height


def main():
    argv = sys.argv[1:]
    command = "--" in argv
    if command:
        at = argv.index("--")
        argv, target = argv[:at], argv[at + 1:]

    parser = argparse.ArgumentParser(
        description="Run a rox renderer against a stand-in for rox. A development tool: it grants everything the flags ask for, with no approval.",
    )
    parser.add_argument("target", nargs="?" if command else 1, help="a renderer folder holding renderer.json")
    parser.add_argument("--size", type=size, default=(1280, 720), help="the size to draw at first, WxH (1280x720)")
    parser.add_argument("--frames", type=size, help="the mapping's size for a renderer that resizes, WxH (--size)")
    parser.add_argument("--resize", type=lambda s: [size(part) for part in s.split(",")], default=[], help="sizes to send on size lines across the run, WxH,WxH")
    parser.add_argument("--resizes", action="store_true", help="after --, treat the command as a renderer that resizes")
    parser.add_argument("--settings", type=json.loads, help="the target's stored settings as a JSON object, held to the manifest")
    parser.add_argument("--set", type=timed_setting, action="append", default=[], help="a setting to change at a time into the run, KEY=VALUE@SECONDS, repeatable")
    parser.add_argument("--seconds", type=float, default=8.0, help="how long the session runs (8)")
    parser.add_argument("--cover", action="store_true", help="lend the cover mapping with a test picture")
    parser.add_argument("--spectrum", action="store_true", help="lend the spectrum mapping")
    parser.add_argument("--foreign-texture", nargs="?", const="linux" if WINDOWS else "windows", choices=["linux", "windows", "later"], help="add a GPU texture of another system's shape to hello, which the renderer has to pass over and draw into the slots")
    parser.add_argument("--max-fps", type=int, help="the most frames a second hello tells the renderer to draw, lifted by a line a third of the way in")
    parser.add_argument("--palette", action="store_true", help="send palette lines")
    parser.add_argument("--tempo", type=tempo_arg, default=False, help="send tempo lines with --spectrum, the playing track's beats a minute or `none` for a track rox has no tempo for")
    parser.add_argument("--tags", nargs="?", const=json.dumps(TEST_TAGS), help="send tags lines: the playing track's while the music plays, a made-up one or this JSON object, and {} before and after")
    parser.add_argument("--host", choices=HOSTS, default="panel", help="where hello says the picture is shown: panel, target or backdrop (panel)")
    parser.add_argument("--locale", default="en-CA", help="the language hello says rox is shown in, a BCP 47 tag (en-CA)")
    parser.add_argument("--empty-pool", action="store_true", help="send an empty pool")
    parser.add_argument("--program-folder", dest="program_folders", action="append", default=[], help="a Program Folder, searched after the package's bin")
    parser.add_argument("--dump", type=lambda s: {int(n) for n in s.split(",")}, default=set(), help="frame numbers to save as PPM, comma-separated")
    parser.add_argument("--dump-dir", default=".", help="where --dump writes")
    parser.add_argument("--cache", help="the renderer's ROX_CACHE_DIR (rox-standin-cache in the temp folder)")
    parser.add_argument("--ready", action="store_true", help=f"start the drive once the renderer prints a line `ready`, and wait for it to exit at the end, each up to {READY_WAIT} seconds")
    parser.add_argument("--folder", action="append", default=[], help="a folder the renderer may list and open through `files` requests, repeatable")
    parser.add_argument("--json", action="store_true", help="print the report as one JSON line")
    args = parser.parse_args(argv)
    if args.tempo is not False and not args.spectrum:
        parser.error("--tempo rides the spectrum grant, so it needs --spectrum too")
    if args.tags is not None:
        try:
            given = json.loads(args.tags)
            if not isinstance(given, dict):
                raise ValueError("it isn't a JSON object")
            args.tags = held_tags(given)
        except ValueError as e:
            parser.error(f"--tags: {e}")
    args.command = command
    if command:
        if not target:
            parser.error("nothing after --")
        args.target = target

    report, seconds, running = run(args)
    summary = report.as_dict(seconds, running)

    if args.json:
        print(json.dumps(summary))
    else:
        for key, value in summary.items():
            print(f"{key.replace('_', ' ')}: {value}")

    stopped = summary["flooded"] or summary["longest_refused_run"] >= REFUSED_RUN
    if stopped:
        print("standin: rox would have stopped this renderer", file=sys.stderr)
    return 1 if stopped or summary["frames"] == 0 else 0


if __name__ == "__main__":
    sys.exit(main())
