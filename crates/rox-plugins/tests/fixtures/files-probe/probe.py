"""A fixture for the sandbox tests: what a confined plugin gets from rox's file
requests, and what it can open on its own.

`probe.run` takes three lists of paths and answers one entry for each:

  list    files.list through rox: the path rox answered with and the names, or
          {"refused": message}
  open    files.open through rox, then the answered path opened and read:
          {"path", "text"}, {"refused": message} when rox says no, or
          {"path", "blocked": error} when rox answered and the open failed
  direct  the path opened with no word to rox: {"text"} or {"blocked": error}
"""

import json
import sys
import threading

out_lock = threading.Lock()
calls = {"next": 0, "waiting": {}}
calls_lock = threading.Lock()


def send(frame):
    line = (json.dumps(frame, separators=(",", ":")) + "\n").encode("utf-8")
    with out_lock:
        sys.stdout.buffer.write(line)
        sys.stdout.buffer.flush()


def rox(method, params):
    slot = {"done": threading.Event(), "frame": None}
    with calls_lock:
        calls["next"] += 1
        rid = f"fp-{calls['next']}"
        calls["waiting"][rid] = slot
    send({"jsonrpc": "2.0", "id": rid, "method": method, "params": params})

    if not slot["done"].wait(10):
        return {"error": {"message": "rox didn't answer"}}
    return slot["frame"]


def read(path):
    try:
        with open(path, encoding="utf-8") as f:
            return {"text": f.read()}
    except OSError as e:
        return {"blocked": type(e).__name__}


def listed(path):
    frame = rox("files.list", {"path": path, "limit": 100})
    if "error" in frame:
        return {"refused": frame["error"].get("message")}

    result = frame["result"]
    return {"path": result["path"], "names": [e["name"] for e in result["entries"]]}


def opened(path):
    frame = rox("files.open", {"path": path})
    if "error" in frame:
        return {"refused": frame["error"].get("message")}

    given = frame["result"]["path"]
    return {"path": given, **read(given)}


def run(params):
    return {
        "list": {path: listed(path) for path in params.get("list", [])},
        "open": {path: opened(path) for path in params.get("open", [])},
        "direct": {path: read(path) for path in params.get("direct", [])},
    }


def answer(rid, method, params):
    if method == "hello":
        result = {"name": "Files Probe", "version": "0.1.0", "api": 1}
    elif method == "probe.run":
        result = run(params)
    else:
        send({"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": "method not found"}})
        return

    send({"jsonrpc": "2.0", "id": rid, "result": result})


def main():
    for raw in sys.stdin.buffer:
        if not raw.strip():
            continue

        frame = json.loads(raw)
        rid, method, params = frame.get("id"), frame.get("method"), frame.get("params") or {}

        # An answer to one of the probe's own calls into rox.
        if method is None:
            with calls_lock:
                slot = calls["waiting"].pop(rid, None)
            if slot is not None:
                slot["frame"] = frame
                slot["done"].set()
            continue

        if method == "shutdown":
            send({"jsonrpc": "2.0", "id": rid, "result": None})
            break

        # A worker, so the loop keeps reading rox's answers while the probe waits on one.
        threading.Thread(target=answer, args=(rid, method, params), daemon=True).start()


if __name__ == "__main__":
    main()
