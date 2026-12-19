"""Tone Lists: an example rox source plugin with playlists, written to be copied.

rox starts this file as a subprocess and speaks newline-delimited JSON-RPC 2.0
with it: one request per line on stdin, one answer per line on stdout. stderr
is free text that lands in rox's log. The protocol is written down in
README_PLUGINS.md in the rox repository.

It's the tones example cut down to six sine tones, with playlists on a
pretend service. The service is a JSON file in the plugin's data folder, so
the playlists and every edit rox sends outlive a restart. rox shows them in
its Playlists panel, and the user can make, rename, fill and delete them
there.

A playlist is read with source.sync, its id standing in for a collection's.
rox sends the whole list back after an edit, built from its last read, so a
read that can't hold the whole playlist answers with an error instead of a
shorter list. An edit's answer carries the playlist's token, and a set built
on a list the file no longer holds is refused.

Only the standard library is used, so there's nothing to install.
"""

import base64
import concurrent.futures
import copy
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
VOLUME = 30

# Pages are kept short on purpose, so reading a playlist shows its cursor.
PAGE = 4

# Whole hertz and whole seconds, so each tone ends on a whole cycle.
TONES = [
    ("A3", 220),
    ("C4", 262),
    ("E4", 330),
    ("A4", 440),
    ("C5", 523),
    ("E5", 659),
]
SECS = 10

# Keys become the rows' paths in rox's library, so they never change.
BY_KEY = {
    f"tone:{name}": {
        "key": f"tone:{name}",
        "title": f"{name}, {hz} Hz",
        "artist": "rox",
        "album_artist": "rox",
        "album": "Tones",
        "genre": "Test Tone",
        "disc_no": 1,
        "track_no": i + 1,
        "duration_ms": SECS * 1000,
        "codec": "PCM",
        "bitrate_kbps": RATE * 16 // 1000,
    }
    for i, (name, hz) in enumerate(TONES)
}
HERTZ = {f"tone:{name}": hz for name, hz in TONES}

# What the service holds before anyone edits it.
SEED = {
    "next": 3,
    "lists": {
        "p1": {"name": "Warm Up", "items": ["tone:A3", "tone:C4", "tone:E4"]},
        "p2": {"name": "High Notes", "items": ["tone:C5", "tone:E5", "tone:C5"]},
    },
}


class Failure(Exception):
    """An error answer: a JSON-RPC code and a message rox shows or logs."""

    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


state = {"data_dir": None}
out_lock = threading.Lock()
streams = {}
streams_lock = threading.Lock()
stream_ids = iter(range(1, 1 << 62))

# Calls run side by side on the pool, so the file is read and rewritten
# under one lock and an edit never starts from a copy another is replacing.
lists_lock = threading.Lock()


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


def hello(params):
    state["data_dir"] = params.get("data_dir")

    log(f"hello from rox, api {params.get('api')}, on {params.get('platform')}")
    return {"name": "Tone Lists", "version": "1.0.0", "api": API}


def lists_path():
    # Never the plugin's own folder: a write there changes its hash and
    # switches it off. hello hands over a folder that's ours to write.
    if not state["data_dir"]:
        raise Failure(-32000, "rox didn't say where this plugin may write")

    return os.path.join(state["data_dir"], "playlists.json")


def load():
    # A missing file is a service nobody has edited yet. A file that's there
    # and won't read is an error: answering with the seed instead would have
    # the next edit write over what the user had.
    try:
        with open(lists_path(), encoding="utf-8") as f:
            return json.load(f)
    except FileNotFoundError:
        return copy.deepcopy(SEED)
    except (OSError, ValueError) as e:
        raise Failure(-32000, f"can't read the playlists: {e}")


def save(data):
    # Written whole to a side file and moved into place, so a crash mid-write
    # leaves the last good file rather than half of one.
    path = lists_path()
    os.makedirs(os.path.dirname(path), exist_ok=True)

    with open(path + ".part", "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2)
    os.replace(path + ".part", path)


def edit(change):
    with lists_lock:
        data = load()
        answer = change(data)
        save(data)

    return answer


def playlist(data, pid):
    if pid not in data["lists"]:
        raise Failure(-32602, f"no playlist {pid!r}")

    return data["lists"][pid]


def known(items):
    # The service holds only its own tracks. rox never sends another source's,
    # but a key it doesn't know is refused rather than dropped.
    for key in items:
        if key not in BY_KEY:
            raise Failure(-32602, f"no track {key!r}")

    return list(items)


def playlists(params):
    with lists_lock:
        data = load()

    return {"playlists": [{"id": pid, "name": p["name"]} for pid, p in data["lists"].items()]}


def playlist_create(params):
    def change(data):
        pid = f"p{data['next']}"
        items = known(params.get("items") or [])
        data["next"] += 1
        data["lists"][pid] = {"name": params["name"], "items": items}

        # The token a read would answer with, so rox needn't read it back to learn it.
        return {"id": pid, "token": token_of(items)}

    return edit(change)


def playlist_rename(params):
    def change(data):
        playlist(data, params["id"])["name"] = params["name"]

    return edit(change)


def playlist_set(params):
    # The whole list in order, after whatever add, removal or move the user
    # made in rox, built on the list `token` names. Another app may have
    # written since rox looked, and writing over that would lose its edit.
    def change(data):
        held = playlist(data, params["id"])
        token = params.get("token")
        if token is not None and token != token_of(held["items"]):
            raise Failure(-32000, f"{params['id']} changed since rox read it")

        held["items"] = known(params["items"])
        return {"token": token_of(held["items"])}

    return edit(change)


def playlist_delete(params):
    def change(data):
        playlist(data, params["id"])
        del data["lists"][params["id"]]

    return edit(change)


def token_of(keys):
    # Changes whenever the list would, so rox can skip a read that would
    # change nothing.
    return hashlib.sha256("\n".join(keys).encode()).hexdigest()[:16]


def page_of(keys, start):
    if start < 0 or start > len(keys):
        raise Failure(-32602, f"bad cursor offset {start}")

    end = start + PAGE
    return keys[start:end], (end if end < len(keys) else None)


def sync(params):
    collection = params["collection"]
    if collection == "tones":
        keys = list(BY_KEY)
    else:
        with lists_lock:
            keys = playlist(load(), collection)["items"]

    # A key the service holds and this plugin can't list would drop out of
    # the read, and rox's next edit would send the list back without it.
    missing = [key for key in keys if key not in BY_KEY]
    if missing:
        raise Failure(-32000, f"{collection} holds {missing[0]!r}, which this plugin can't list")

    token = token_of(keys)
    cursor = params.get("cursor")

    # Only the first page carries the token rox kept from the last read.
    if cursor is None and params.get("token") == token:
        return {"unchanged": True, "tracks": [], "cursor": None, "token": None}

    # The cursor names the version it started on. A list that changed between
    # pages can't be read whole, so that's an error too.
    start = 0
    if cursor is not None:
        began, _, offset = cursor.partition(":")
        if began != token:
            raise Failure(-32000, f"{collection} changed while it was being read")
        start = int(offset)

    listed, end = page_of(keys, start)
    return {
        "unchanged": False,
        "tracks": [BY_KEY[key] for key in listed],
        "cursor": f"{token}:{end}" if end is not None else None,
        # Sent on the last page only: rox stores it once every page is in.
        "token": token if end is None else None,
    }


def browse(params):
    if params.get("node") is None:
        root = {"id": "tones", "title": "Tones", "subtitle": f"{len(TONES)} sine tones", "collection": True}
        return {"entries": [{"node": root}], "cursor": None}

    if params["node"] != "tones":
        raise Failure(-32602, f"no node {params['node']!r}")

    return {"entries": [{"track": t} for t in BY_KEY.values()], "cursor": None}


def search(params):
    query = str(params.get("query", "")).strip().lower()
    found = [t for t in BY_KEY.values() if query in t["title"].lower()]

    return {"entries": [{"track": t} for t in found], "cursor": None}


# A pre-open and the open that follows it ask for the same tone; it's made once.
@functools.lru_cache(maxsize=4)
def wav(hz):
    frames = RATE * SECS
    peak = 32767 * VOLUME / 100
    step = 2 * math.pi * hz / RATE

    samples = bytearray(frames * 2)
    for i in range(frames):
        struct.pack_into("<h", samples, i * 2, int(math.sin(step * i) * peak))

    header = struct.pack(
        "<4sI4s4sIHHIIHH4sI",
        b"RIFF", 36 + len(samples), b"WAVE",
        b"fmt ", 16, 1, 1, RATE, RATE * 2, 2, 16,
        b"data", len(samples),
    )
    return header + bytes(samples)


def open_stream(params):
    key = params["key"]
    if key not in BY_KEY:
        raise Failure(-32000, f"no track {key!r}")

    data = wav(HERTZ[key])
    with streams_lock:
        stream = f"s{next(stream_ids)}"
        streams[stream] = data

    return {"stream": stream, "hint": "wav", "length": len(data), "seekable": True, "live": False}


def read(params):
    with streams_lock:
        data = streams.get(params["stream"])
    if data is None:
        raise Failure(-32000, f"no open stream {params['stream']!r}")

    offset, count = int(params["offset"]), int(params["len"])

    # An empty answer is the end of the stream.
    return {"data": base64.b64encode(data[offset:offset + count]).decode("ascii")}


def close(params):
    with streams_lock:
        streams.pop(params["stream"], None)
    return None


def cover(params):
    # No artwork: a null answer, not an error.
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
    "source.playlists": playlists,
    "source.playlist_create": playlist_create,
    "source.playlist_rename": playlist_rename,
    "source.playlist_set": playlist_set,
    "source.playlist_delete": playlist_delete,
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
