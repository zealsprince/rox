"""Tones: an example rox source plugin, written to be copied.

rox starts this file as a subprocess and speaks newline-delimited JSON-RPC 2.0
with it: one request per line on stdin, one answer per line on stdout. stderr
is free text that lands in rox's log. The protocol is written down in
README_PLUGINS.md in the rox repository.

The source makes its own audio, so it needs no network and no service. Every
track is a sine tone or a chord, generated as a 16-bit mono WAV the first time
it's opened, with a length known up front. Two habits here are worth keeping
in any plugin:

- Every request but shutdown runs on a thread pool, so a slow search never
  holds up the reads that keep a track playing.
- The plugin exits when stdin closes. That's the one signal that reaches it
  on every OS when rox goes away without saying goodbye.

It also offers one action, Export WAV, which writes tones to files as a job
rox polls for progress and can stop. Its Note field lists the notes in what
the user picked, so one note of a chord can be written on its own. A chord
names its notes twice: as chapters on the seek strip, and as a timed lyrics
sheet.

Beside the two collections sits a folder, By Note, that files every track
under its octave and then its root note. The manifest declares a Source Tree
panel on it.

Both collections show each track's pitch in a Hertz column and can be sorted
by rox. Tones applies the whole order rox asks for. Chords applies only the
first level and says so, and rox sorts by the rest itself. Every track also
carries its sample rate, bit depth and a comment saying what it's made of.

Only the standard library is used, so there's nothing to install.
"""

import base64
import concurrent.futures
import functools
import hashlib
import json
import math
import os
import struct
import sys
import threading

API = 1
RATE = 44100

# Pages are kept short on purpose, so browsing and syncing show their cursors.
PAGE = 4

# Whole hertz and whole seconds: every track ends on a whole cycle, so two
# tracks played back to back join without a click. A gap between them is
# silence you can hear.
TONES = [
    ("A3", [220]),
    ("C4", [262]),
    ("E4", [330]),
    ("A4", [440]),
    ("C5", [523]),
    ("E5", [659]),
]
TONE_SECS = 10

CHORDS = [
    ("C major", [262, 330, 392]),
    ("A minor", [220, 262, 330]),
    ("F major", [175, 220, 262]),
    ("G major", [196, 247, 294]),
]
CHORD_SECS = 15

# Each note gets a third of the chord, as a chapter and as a lyrics line.
CHORD_NOTES = {
    "C major": ["C4", "E4", "G4"],
    "A minor": ["A3", "C4", "E4"],
    "F major": ["F3", "A3", "C4"],
    "G major": ["G3", "B3", "D4"],
}
NOTE_SECS = CHORD_SECS // 3


def track(key, title, album, number, secs):
    # Only key is required, but sending every field keeps rows complete.
    # Unknown text is "", an unknown number is 0, and null is refused.
    return {
        "key": key,
        "title": title,
        "artist": "rox",
        "album_artist": "rox",
        "album": album,
        "genre": "Test Tone",
        "year": 0,
        "disc_no": 1,
        "track_no": number,
        "duration_ms": secs * 1000,
        "codec": "PCM",
        "bitrate_kbps": RATE * 16 // 1000,
        "live": False,
    }


# Keys become the rows' paths in rox's library, so they never change.
CATALOG = {
    "tones": {
        "title": "Tones",
        "subtitle": f"{len(TONES)} sine tones",
        "tracks": [
            (track(f"tone:{name}", f"{name}, {freqs[0]} Hz", "Tones", i + 1, TONE_SECS), freqs, TONE_SECS)
            for i, (name, freqs) in enumerate(TONES)
        ],
    },
    "chords": {
        "title": "Chords",
        "subtitle": f"{len(CHORDS)} triads",
        "tracks": [
            (track(f"chord:{name}", name, "Chords", i + 1, CHORD_SECS), freqs, CHORD_SECS)
            for i, (name, freqs) in enumerate(CHORDS)
        ],
    },
}

BY_KEY = {t["key"]: (t, freqs, secs) for node in CATALOG.values() for t, freqs, secs in node["tracks"]}

# A column of the collections' own, which a place's first page declares.
HERTZ = {"id": "hertz", "label": "Hertz", "kind": "count"}

# The track keys each collection can be ordered by, named as rox names them.
SORTS = ["title", "duration", "track_number"]

# Chords sorts by the first level of an order only, to show a service that
# takes less than it's asked for.
FIRST_LEVEL_ONLY = {"chords"}


class Failure(Exception):
    """An error answer: a JSON-RPC code and a message rox shows or logs."""

    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


state = {"volume": 30, "data_dir": None, "features": []}
out_lock = threading.Lock()
streams = {}
streams_lock = threading.Lock()
stream_ids = iter(range(1, 1 << 62))


def send(frame):
    # Writes come from several threads, so each whole line goes out under a
    # lock. Bytes, so Windows doesn't turn "\n" into "\r\n".
    line = (json.dumps(frame, separators=(",", ":")) + "\n").encode("utf-8")
    with out_lock:
        sys.stdout.buffer.write(line)
        sys.stdout.buffer.flush()


def log(text):
    sys.stderr.write(text + "\n")
    sys.stderr.flush()


# A pre-open and the open that follows it, or a reopen after a failed read,
# ask for the same track; it's made once.
@functools.lru_cache(maxsize=4)
def wav(freqs, secs, volume):
    frames = RATE * secs
    peak = 32767 * volume / 100 / len(freqs)
    steps = [2 * math.pi * f / RATE for f in freqs]

    samples = bytearray(frames * 2)
    for i in range(frames):
        value = sum(math.sin(step * i) for step in steps)
        struct.pack_into("<h", samples, i * 2, int(value * peak))

    header = struct.pack(
        "<4sI4s4sIHHIIHH4sI",
        b"RIFF", 36 + len(samples), b"WAVE",
        b"fmt ", 16, 1, 1, RATE, RATE * 2, 2, 16,
        b"data", len(samples),
    )
    return header + bytes(samples)


def page_of(items, cursor):
    # A cursor is whatever the plugin likes; here it's an offset. rox only
    # hands it back.
    start = int(cursor or 0)
    if start < 0 or start > len(items):
        raise Failure(-32602, f"bad cursor {cursor!r}")

    end = start + PAGE
    return items[start:end], (str(end) if end < len(items) else None)


def node(node_id):
    place = CATALOG.get(node_id) or FOLDERS[node_id]
    return {"node": {
        "id": node_id,
        "title": place["title"],
        "subtitle": place["subtitle"],
        "collection": node_id in CATALOG,
    }}


def tracks_of(node_id):
    if node_id in CATALOG:
        return [t for t, _, _ in CATALOG[node_id]["tracks"]]

    if "keys" in FOLDERS.get(node_id, {}):
        return [BY_KEY[key][0] for key in FOLDERS[node_id]["keys"]]

    raise Failure(-32602, f"no node {node_id!r}")


def keys_under(item):
    # A track's key, or every track under a node however deep, so an action
    # picked on a folder reaches what's in it.
    if item in BY_KEY:
        return [item]

    if item in FOLDERS and "children" in FOLDERS[item]:
        return [key for child in FOLDERS[item]["children"] for key in keys_under(child)]

    if item in CATALOG or item in FOLDERS:
        return [t["key"] for t in tracks_of(item)]

    return []


def detailed(t):
    # Details are newer than the protocol's first version, so they wait for
    # hello to list them. Only what's true of a generated tone is sent.
    if "track-details" not in state["features"]:
        return t

    hertz = [str(f) for _, f in voices_of(t["key"])]
    if len(hertz) == 1:
        comment = f"A sine wave at {hertz[0]} Hz"
    else:
        comment = f"Sine waves at {', '.join(hertz[:-1])} and {hertz[-1]} Hz together"

    return dict(t, sample_rate_hz=RATE, bit_depth=16, comment=comment)


def token_of(tracks):
    # Changes whenever the collection's contents would, so rox can skip a
    # sync that would write nothing.
    return hashlib.sha256("\n".join(t["key"] for t in tracks).encode()).hexdigest()[:16]


def hello(params):
    config = params.get("config") or {}
    state["data_dir"] = params.get("data_dir")
    # An older rox refuses a field it doesn't know, so optional parts of the
    # protocol are only used when hello lists them.
    state["features"] = params.get("features") or []
    volume = config.get("volume")
    if isinstance(volume, int) and 1 <= volume <= 100:
        state["volume"] = volume

    log(f"hello from rox, api {params.get('api')}, on {params.get('platform')}")
    return {"name": "Tones", "version": "1.0.0", "api": API}


def hertz_of(t):
    return min(BY_KEY[t["key"]][1])


def sort_value(t, level):
    if level.get("field") == "hertz":
        return hertz_of(t)

    if level.get("key") == "duration":
        return t["duration_ms"]

    if level.get("key") == "track_number":
        # Disc, then track. A track with no number goes last whichever way
        # the level runs, as it does in rox.
        unnumbered = t["track_no"] == 0
        return (unnumbered != bool(level.get("descending")), t["disc_no"], t["track_no"])

    return t["title"].lower()


def takes(level):
    return level.get("field") == HERTZ["id"] or level.get("key") in SORTS


def applied_of(node_id, asked):
    # rox only sends what the place offered, but a plugin answers for what
    # it applied: the levels from the start of the order it can sort by.
    applied = []
    for level in asked:
        if not takes(level):
            break
        applied.append(level)

    return applied[:1] if node_id in FIRST_LEVEL_ONLY else applied


def sorted_by(tracks, order):
    # Python's sort keeps ties in place, so sorting by the last level first
    # leaves the first one leading.
    for level in reversed(order):
        tracks = sorted(tracks, key=lambda t: sort_value(t, level), reverse=bool(level.get("descending")))
    return tracks


def browse(params):
    if params.get("node") is None:
        roots = [node(node_id) for node_id in [*CATALOG, "notes"]]
        return {"entries": roots, "cursor": None}

    node_id = params["node"]

    # A folder that holds folders lists them, a page at a time like tracks.
    if "children" in FOLDERS.get(node_id, {}):
        listed, cursor = page_of(FOLDERS[node_id]["children"], params.get("cursor"))
        return {"entries": [node(child) for child in listed], "cursor": cursor}

    tracks = [detailed(t) for t in tracks_of(node_id)]
    answer = {}

    # Fields and sorting are newer than the protocol's first version, so they
    # wait for hello to list them.
    if "sort" in state["features"]:
        applied = applied_of(node_id, params.get("sort") or [])
        tracks = sorted_by(tracks, applied)
        answer["sorts"] = SORTS
        answer["sorted"] = applied

    if "fields" in state["features"]:
        field = dict(HERTZ, sorts=True) if "sort" in state["features"] else HERTZ
        answer["fields"] = [field]
        tracks = [dict(t, values={"hertz": hertz_of(t)}) for t in tracks]

    listed, cursor = page_of(tracks, params.get("cursor"))
    answer.update({"entries": [{"track": t} for t in listed], "cursor": cursor})
    return answer


def search(params):
    query = str(params.get("query", "")).strip().lower()
    found = [detailed(t) for t, _, _ in BY_KEY.values() if query in t["title"].lower()]

    listed, cursor = page_of(found, params.get("cursor"))
    return {"entries": [{"track": t} for t in listed], "cursor": cursor}


def sync(params):
    tracks = tracks_of(params["collection"])
    token = token_of(tracks)

    # Only the first page carries the token rox kept from the last sync.
    if params.get("cursor") is None and params.get("token") == token:
        return {"unchanged": True, "tracks": [], "cursor": None, "token": None}

    listed, cursor = page_of(tracks, params.get("cursor"))
    return {
        "unchanged": False,
        "tracks": [detailed(t) for t in listed],
        "cursor": cursor,
        # Sent on the last page only: rox stores it once every page is in.
        "token": token if cursor is None else None,
    }


def open_stream(params):
    key = params["key"]
    if key not in BY_KEY:
        raise Failure(-32000, f"no track {key!r}")

    _, freqs, secs = BY_KEY[key]
    data = wav(tuple(freqs), secs, state["volume"])

    with streams_lock:
        stream = f"s{next(stream_ids)}"
        streams[stream] = data

    opened = {
        "stream": stream,
        "hint": "wav",
        "length": len(data),
        "seekable": True,
        "live": False,
    }

    notes = notes_of(key)
    if notes and "chapters" in state["features"]:
        opened["chapters"] = [{"start_ms": i * NOTE_SECS * 1000, "title": note} for i, note in enumerate(notes)]

    return opened


def notes_of(key):
    return CHORD_NOTES.get(key[len("chord:"):]) if key.startswith("chord:") else None


def voices_of(key):
    # Each note sounding in a track, with its pitch.
    _, freqs, _ = BY_KEY[key]
    names = notes_of(key) or [key[len("tone:"):]]
    return list(zip(names, freqs))


def root_of(key):
    # The lowest note is the root of every chord here.
    return min(voices_of(key), key=lambda voice: voice[1])


# The By Note folder: an octave, then the notes in it, then the tracks rooted
# on each. Folders aren't collections, so there's nothing to keep, and their
# ids are as fixed as the keys are.
def folders():
    rooted = {}
    for key in BY_KEY:
        rooted.setdefault(root_of(key), []).append(key)

    notes = sorted(rooted, key=lambda voice: voice[1])
    octaves = sorted({name[-1] for name, _ in notes})

    found = {"notes": {
        "title": "By Note",
        "subtitle": "Tones and chords by root note",
        "children": [f"octave:{octave}" for octave in octaves],
    }}
    for octave in octaves:
        names = [name for name, _ in notes if name[-1] == octave]
        found[f"octave:{octave}"] = {
            "title": f"Octave {octave}",
            "subtitle": ", ".join(names),
            "children": [f"note:{name}" for name in names],
        }
    for voice in notes:
        keys = rooted[voice]
        noun = "track" if len(keys) == 1 else "tracks"
        found[f"note:{voice[0]}"] = {"title": voice[0], "subtitle": f"{len(keys)} {noun}", "keys": keys}

    return found


FOLDERS = folders()


def lyrics(params):
    # Null says this track has none. rox only asks once the user switched
    # lyrics on for the plugin.
    notes = notes_of(params["key"])
    if not notes:
        return None

    lines = [f"[{i * NOTE_SECS // 60:02d}:{i * NOTE_SECS % 60:02d}.00]{note}" for i, note in enumerate(notes)]
    return {"text": "\n".join(lines), "synced": True}


def read(params):
    with streams_lock:
        data = streams.get(params["stream"])
    if data is None:
        raise Failure(-32000, f"no open stream {params['stream']!r}")

    offset, count = int(params["offset"]), int(params["len"])
    chunk = data[offset:offset + count]

    # An empty answer is the end of the stream.
    return {"data": base64.b64encode(chunk).decode("ascii")}


def close(params):
    with streams_lock:
        streams.pop(params["stream"], None)
    return None


def cover(params):
    # No artwork: a null answer, not an error.
    return None


# Jobs by id. A job runs on its own thread; rox asks how far it got with
# source.job about once a second, and source.cancel asks it to stop.
jobs = {}
jobs_lock = threading.Lock()
job_ids = iter(range(1, 1 << 62))


def export_dir():
    # Never the plugin's own folder: a write there changes its hash and
    # switches it off. hello hands over a folder that's ours to write.
    if not state["data_dir"]:
        raise Failure(-32000, "rox didn't say where this plugin may write")

    folder = os.path.join(state["data_dir"], "exports")
    os.makedirs(folder, exist_ok=True)
    return os.path.abspath(folder)


def action(params):
    if params.get("action") != "export":
        raise Failure(-32602, f"no action {params.get('action')!r}")

    # Items are tracks' keys or nodes' ids, so a collection or a folder
    # exports every tone in it.
    keys = picked(params)
    if not keys:
        raise Failure(-32602, "nothing to export")

    given = params.get("params") or {}
    seconds = given.get("seconds", TONE_SECS)
    if not isinstance(seconds, int) or not 1 <= seconds <= 60:
        raise Failure(-32602, "the length has to be 1 to 60 seconds")

    # A host without action-options shows Note as a text box, so a typed
    # name lands here too and has to be checked.
    note = given.get("note") or ALL_NOTES
    if note != ALL_NOTES:
        keys = [key for key in keys if note in dict(voices_of(key))]
        if not keys:
            raise Failure(-32602, f"nothing picked has the note {note}")

    folder = export_dir()
    job = {"done": 0, "total": len(keys), "text": "", "stop": False, "end": None}
    with jobs_lock:
        job_id = f"j{next(job_ids)}"
        jobs[job_id] = job

    threading.Thread(target=export, args=(job, keys, seconds, note, folder), daemon=True).start()
    return {"job": job_id}


def picked(params):
    keys = []
    for item in params.get("items") or []:
        keys.extend(key for key in keys_under(item) if key not in keys)
    return keys


# The Note field's value for a whole tone or chord.
ALL_NOTES = "all"


def options(params):
    # The dialog asks for Export's Note choices when it opens, with the same
    # items the action will get. Only the plugin knows which notes they hold.
    if (params.get("action"), params.get("field")) != ("export", "note"):
        raise Failure(-32602, f"no options for {params.get('action')!r} {params.get('field')!r}")

    voices = {}
    for key in picked(params):
        voices.update(voices_of(key))

    notes = sorted(voices, key=voices.get)
    return {"options": [{"value": ALL_NOTES, "label": "Every note"}] + [{"value": note} for note in notes]}


def export(job, keys, seconds, note, folder):
    for key in keys:
        if job["stop"]:
            job["end"] = {"error": "stopped"}
            return

        t, freqs, _ = BY_KEY[key]
        job["text"] = t["title"]
        if note != ALL_NOTES:
            freqs = [dict(voices_of(key))[note]]
        data = wav(tuple(freqs), seconds, state["volume"])

        name = key.replace(":", " ") + ("" if note == ALL_NOTES else f" {note}") + ".wav"
        with open(os.path.join(folder, name), "wb") as f:
            f.write(data)

        job["done"] += 1

    noun = "tone" if len(keys) == 1 else "tones"
    job["end"] = {"finished": True, "message": f"Exported {len(keys)} {noun}", "reveal": folder}


def job_state(params):
    with jobs_lock:
        job = jobs.get(params["job"])
    if job is None:
        raise Failure(-32000, f"no job {params['job']!r}")

    answer = {"done": job["done"], "total": job["total"], "text": job["text"]}
    if job["end"]:
        answer.update(job["end"])
        with jobs_lock:
            jobs.pop(params["job"], None)

    return answer


def cancel(params):
    with jobs_lock:
        job = jobs.get(params["job"])
    if job is not None:
        job["stop"] = True
    return None


METHODS = {
    "hello": hello,
    "source.browse": browse,
    "source.search": search,
    "source.sync": sync,
    "source.open": open_stream,
    "source.read": read,
    "source.close": close,
    "source.cover": cover,
    "source.action": action,
    "source.job": job_state,
    "source.cancel": cancel,
    "source.options": options,
    "source.lyrics": lyrics,
}


def answer(rid, method, params):
    handler = METHODS.get(method)
    try:
        if handler is None:
            raise Failure(-32601, f"method not found: {method}")
        send({"jsonrpc": "2.0", "id": rid, "result": handler(params)})
    except Failure as e:
        send({"jsonrpc": "2.0", "id": rid, "error": {"code": e.code, "message": str(e)}})
    except Exception as e:
        send({"jsonrpc": "2.0", "id": rid, "error": {"code": -32000, "message": f"{type(e).__name__}: {e}"}})


def main():
    pool = concurrent.futures.ThreadPoolExecutor(max_workers=4)

    # Ends when stdin closes, whether rox shut down cleanly or not.
    for raw in sys.stdin.buffer:
        if not raw.strip():
            continue

        try:
            frame = json.loads(raw)
        except ValueError as e:
            log(f"a line that isn't JSON: {e}")
            continue

        rid, method, params = frame.get("id"), frame.get("method"), frame.get("params") or {}

        if method == "shutdown":
            send({"jsonrpc": "2.0", "id": rid, "result": None})
            break

        pool.submit(answer, rid, method, params)

    pool.shutdown(wait=False, cancel_futures=True)


if __name__ == "__main__":
    main()
