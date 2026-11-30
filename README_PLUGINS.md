# Plugins

A plugin adds a music source to rox, or answers lyrics, tags or artist info for any track. It's a `plugin.json` manifest and a program, shipped as one `.roxp` file or kept as a folder while you write it. rox starts the program and speaks newline-delimited JSON-RPC 2.0 with it over stdin and stdout. This guide covers plugin API 1, the only version the host supports. The long form is [docs/03-implementation/10-plugins.md](docs/03-implementation/10-plugins.md), and renderers have [their own guide](README_RENDERERS.md).

## A plugin in two files

`<data>/plugins/hello-tone/plugin.json`:

```json
{
  "id": "hello-tone",
  "name": "Hello Tone",
  "version": "0.1.0",
  "api": 1,
  "entry": { "script": { "path": "main.py", "interpreter": "python3" } },
  "capabilities": { "source": { "label": "Hello Tone" } }
}
```

`<data>/plugins/hello-tone/main.py`, one track that plays a five-second 440 Hz tone:

```python
import base64, io, json, math, struct, sys, wave

def tone():
    out = io.BytesIO()
    with wave.open(out, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(44100)
        w.writeframes(b"".join(
            struct.pack("<h", int(8000 * math.sin(2 * math.pi * 440 * i / 44100)))
            for i in range(44100 * 5)))
    return out.getvalue()

WAV = tone()
TRACK = {"key": "a440", "title": "A440", "artist": "Hello Tone", "duration_ms": 5000}

def answer(method, params):
    if method == "hello":
        return {"name": "Hello Tone", "version": "0.1.0", "api": 1}
    if method in ("source.browse", "source.search"):
        return {"entries": [{"track": TRACK}], "cursor": None}
    if method == "source.open":
        return {"stream": "s1", "hint": "wav", "length": len(WAV), "seekable": True, "live": False}
    if method == "source.read":
        chunk = WAV[params["offset"]:params["offset"] + params["len"]]
        return {"data": base64.b64encode(chunk).decode()}
    if method in ("source.close", "source.cover", "shutdown"):
        return None
    raise KeyError(method)

for line in sys.stdin:
    request = json.loads(line)
    try:
        reply = {"jsonrpc": "2.0", "id": request["id"], "result": answer(request["method"], request.get("params"))}
    except KeyError:
        reply = {"jsonrpc": "2.0", "id": request["id"], "error": {"code": -32601, "message": "unknown method"}}
    print(json.dumps(reply), flush=True)
    if request["method"] == "shutdown":
        break
```

Turn on Enable Plugins at the top of Settings > Plugins, switch Hello Tone on, confirm its card, and pick Add Panel > Plugins > Hello Tone. It answers one request at a time, so its playback waits behind its searches. The fuller examples run on Python 3's standard library alone:

| Example | Shows |
|---|---|
| [`tones`](examples/plugins/tones/) | A source with sync, chapters, lyrics, actions and a thread pool. Start here. |
| [`internet-archive`](examples/plugins/internet-archive/) | Every optional part of the protocol, and a host list. |
| [`lyrics-folder`](examples/plugins/lyrics-folder/) | A lyrics provider with no source, reading a folder the user picks. |

## Installing

1. Turn on Enable Plugins at the top of Settings > Plugins.
2. Press Install and pick the `.roxp`, or drop it into the folder Reveal Folder opens. It lists switched off.
3. Switch it on and confirm its card.

A new `.roxp` with the same id replaces the old one and switches the plugin off until it's confirmed again. Remove drops the plugin's tracks, collections, settings and approval, and deletes an installed `.roxp`. A plugin folder and its data folder stay.

## The plugins folder

```
<data>/plugins/<id>.roxp            an installed package
<data>/plugins/<id>/                a plugin as a folder
    plugin.json
    <entry and anything else it ships>
<data>/plugin-cache/<id>/<hash>/    a package unpacked, safe to delete
<data>/plugin-data/<id>/            where the plugin writes, created on its first start
<data>/plugin-home/<id>/            a sandboxed plugin's home folder
```

`<data>` is rox's data directory, or `rox-data` beside the executable in portable mode. A folder whose manifest `id` doesn't match its name is refused. Each id lists once: a folder holds it ahead of any package, and of two packages the file name that sorts first wins. Install refuses a package whose id is taken. A renderer in `plugins` is refused with a line saying where it goes.

### Making a package

A `.roxp` is a zip with `plugin.json` at its top. Turn on Developer mode for the plugin folder and press Pack, or run `roxctl plugin pack <id> <file>`. Either packs only a folder that loads, and the package hashes the same as the folder. A hand-made zip works too: zip the folder's contents and rename it `<id>.roxp`. A zip whose manifest is one folder down is refused.

rox takes the executable bit only from a zip's unix permissions. A zip made on Windows usually has none.

### Checking a package

```sh
rox --check my-plugin.roxp
rox --check my-plugin-2.roxp --since my-plugin-1.roxp
rox --check my-plugin.roxp --previews ./previews-out
```

`rox --check` reads a `.roxp`, `.roxr`, `.roxw` or `.roxo` the way installing it does, without a window or your data folder, and prints JSON: the kind, id, author, version, licence and previews, plus a plugin's or renderer's sandbox tier, asks and enable card as text. It exits 0 when the file passes, 1 with the reason when rox would refuse it, and 2 on a usage error. `--since` words the card as an update from the older file. `--previews <folder>` writes the pictures that passed into a new folder. A plugin whose interpreter isn't on the checking machine's PATH doesn't load there.

## The manifest

`plugin.json`, at most 256 KiB:

```json
{
  "id": "tones",
  "name": "Tones",
  "version": "1.0.0",
  "api": 1,
  "entry": { "script": { "path": "tones.py", "interpreter": "python3" } },
  "meta": {
    "author": "rox",
    "description": "An example source plugin.",
    "website": "https://github.com/zealsprince/rox",
    "license": "AGPL-3.0-only"
  },
  "capabilities": { "source": { "label": "Tones", "scrobble": false } },
  "programs": [],
  "config_schema": {
    "type": "object",
    "properties": {
      "volume": { "type": "integer", "title": "Volume", "minimum": 1, "maximum": 100 }
    }
  }
}
```

| Key | Meaning |
|---|---|
| `id` | `^[a-z0-9][a-z0-9-]{1,63}$`. Library rows are filed under it, so it can't change once you have users. |
| `name`, `version` | Shown on the Plugins page and the card. |
| `api` | `1`. |
| `entry` | Exactly one of `script` or `native`. |
| `meta` | `author`, `description`, `website`, `license`, `version`, `previews`, all optional. |
| `capabilities.source` | `label` names the source. Optional: `scrobble` (default false), `icon`, `radio`, `links`, `lyrics`, `actions`, `favourites`, each below. |
| `capabilities.providers` | `lyrics`, `metadata`, `artist`, each default false. `true` answers that [provider](#providerlyrics) for any library track. Needs no source. |
| `capabilities.panels` | Panel presets. See [Panels](#panels). |
| `capabilities.sandbox` | Asks past the sandbox. See [The sandbox](#the-sandbox). |
| `capabilities.unconfined` | `true` runs it with the user's permissions. Never beside `sandbox`. |
| `programs` | Programs it runs, by name, reported as found or missing. |
| `config_schema` | JSON Schema for its settings. |

A plugin with neither a source nor a provider loads but never starts. Unknown keys inside `meta` and `capabilities` are ignored.

### Entry

A script entry runs `<interpreter> <path>` from the plugin folder, with `path` a plain relative path to a file in it. A native entry names a binary per platform, keyed with Rust's names:

```json
"entry": { "native": { "linux-x86_64": "bin/tones", "windows-x86_64": "bin/tones.exe", "macos-aarch64": "bin/tones-macos" } }
```

Every program name, the interpreter included, is looked up in the plugin's `bin/`, then Program Folders (Settings > Plugins), then PATH. `python3` tries `py -3`, `python3`, `python` on Windows and `python3`, `python` elsewhere, keeping a candidate only if `--version` prints a Python 3 line within a few seconds. `node` has no version check. Any other name is looked up as written, with Windows' executable extensions after the bare name.

### Environment

The plugin gets a short list of rox's variables (home, locale, time zone, temp and XDG folders, the desktop session, GPU selectors, proxy and certificate settings, and Windows' system ones), listed in full under [Process lifecycle](docs/03-implementation/10-plugins.md#process-lifecycle). rox adds `PATH`, `PYTHONDONTWRITEBYTECODE=1`, `PYTHONUNBUFFERED=1` and `PYTHONUTF8=1`. For testing, `ROX_PLUGIN_ENV=RUST_BACKTRACE,MY_API_KEY` in rox's environment passes those names too.

### Settings

The Plugins page draws `config_schema.properties` as rows: `string`, `string` with `"format": "password"` (masked) or `"format": "folder"`, `number`, `integer`, `boolean`, and any property with an `enum`. `title` labels a row and `description` shows under it. Anything else shows as raw JSON. Values are stored in plaintext, and a change restarts the plugin.

### The icon

`capabilities.source.icon` names a square SVG in the folder, at most 64 KiB. rox draws it as a mask in the theme's text colour, so only its shape counts. An icon holding `<image>`, `<feImage>` or `<foreignObject>` is refused.

### Screenshots

```json
"meta": { "previews": [
  { "file": "previews/dark.png", "caption": "Browsing an album", "theme": "dark" },
  { "file": "previews/light.png", "caption": "Browsing an album", "theme": "light" }
] }
```

Each is a PNG, JPEG or WebP in the folder, at most 2 MiB and 3840 by 2160 pixels. rox shows six, preferring the ones whose `theme` (`dark` or `light`) matches its own. A caption is at most 120 characters. Pack names any picture it refuses.

### Refusals

A manifest is refused, with the reason on the Plugins page, when:

- it isn't valid JSON, is over 256 KiB, or isn't a plain file
- it has an unknown top-level key, or an unknown key inside `entry` or `entry.script`
- the `id` doesn't match the pattern, or `api` isn't supported
- `entry` names both kinds or neither
- there's no native build for this platform, the interpreter isn't found, or the entry path leaves the folder or doesn't exist
- the icon isn't an `.svg`, leaves the folder, doesn't exist, is over 64 KiB, or embeds an image
- a panel has no name or shares one, has no `panel_name`, holds children, doesn't have `info` as `{ "panel": { ... } }`, or is a `source browser` whose `source` isn't `plugin:<id>`
- an action or `favourites` breaks its rules below
- `capabilities` holds both `sandbox` and `unconfined`, or a renderer's holds either
- `sandbox.network` lists a host the grammar refuses, or `sandbox.read` names a `config:` field that isn't a string with `"format": "folder"`

## The sandbox

On Linux a plugin runs sandboxed unless it asks for `unconfined`. It reads and runs its own folder, writes its `data_dir` and home folder, and uses the system's libraries and programs. It can't read the user's files or rox's data, signal rox, open a unix socket (so no session bus or display), or use the network. macOS and Windows have no sandbox yet, so a plugin there runs with the user's permissions.

It asks for more under `capabilities.sandbox`:

```json
"sandbox": { "network": ["api.example.org"], "read": ["library", "config:lyrics_dir"] }
```

| Ask | Grants |
|---|---|
| `"network": [hosts]` | Those hosts only, through rox's proxy. See [Reaching the network](#reaching-the-network). |
| `"network": true` | Any address and port, TCP and UDP, this machine's included. |
| `"read": [...]` | Read-only: `library` (every library folder when the plugin starts), `music`, `pictures`, `videos`, `documents`, `downloads`, and `config:<key>`. Unknown names are skipped. |

Either network ask also grants what name lookups and TLS read under `/etc`. The card lists what the plugin could send to the hosts it reaches, and each declared capability adds to that list.

Inside the sandbox:

| It can't | Instead |
|---|---|
| Use the real home | `HOME`, the XDG folders and `TMPDIR` point into `<data>/plugin-home/<id>/`, which persists. Its temp folder is emptied at every start. Keep what has to last in `data_dir`. |
| Open a browser to sign in | Send a `notice` or an action outcome with a `link`, or answer `source.link`. A device code or a pasted token works. A sign-in that waits on a local port doesn't. |
| Use the keyring | Store a token under `data_dir` or in a `"format": "password"` field. Neither is encrypted. |
| Read a folder the user names | Ask for `config:<key>`. |
| Run a program from outside the system's folders and its own | List it in `programs`. The card names its paths. |
| Reach the session bus or a device | Ask for `"unconfined": true`. |

On a system where name lookups go through a cache on a unix socket, as NixOS does, glibc asks the servers in `/etc/resolv.conf` instead.

### Reaching the network

```json
"sandbox": { "network": ["api.example.org", "*.cdn.example.org", "http://radio.example.net:8000"] }
```

| Entry | Reaches |
|---|---|
| `api.example.org` | That name, port 443. |
| `api.example.org:8443` | That name, that port. |
| `*.cdn.example.org` | Exactly one label under `cdn.example.org`, like `n12.cdn.example.org`. |
| `http://radio.example.net:8000` | Plain HTTP, port 80 unless written. The card says it's unencrypted. |
| `203.0.113.7:8000`, `[2001:db8::7]` | That address. |

Names are lowercase, two labels or more, an international name in its `xn--` form. A manifest is refused for an entry with `https://` or a path, a single label, `*.org`, a wildcard anywhere but the front, an IPv6 address outside brackets, a port outside 1 to 65535, a repeated host, more than 32 entries, or an empty list. Loopback, link-local addresses including `169.254.169.254`, multicast and the reserved ranges can't be listed.

The plugin runs in its own network namespace, where rox's proxy is the only way out. The proxy takes `CONNECT host:port`, and plain HTTP for `http://` entries. It checks each connection against the list, resolves the name itself and connects to the address it checked, so a listed name that resolves to the user's network is refused. It never decrypts TLS, and closes a tunnel idle for two minutes. A refusal answers `403 Forbidden` with the reason in the body, and rox logs `plugin <id>: proxy refused <host>:<port>: <reason>`.

| Variable | Value |
|---|---|
| `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY`, and each in lower case | `http://127.0.0.1:3128` |
| `ROX_PROXY` | The same |
| `NODE_USE_ENV_PROXY` | `1` |

`NO_PROXY` and `no_proxy` are removed. Python's `urllib`, `requests` and `httpx`, Go's `net/http`, Rust's `reqwest`, curl and Node 24's `fetch` read these. Python's `http.client` doesn't, and needs `set_tunnel`:

```python
def https_connection(host, port=443):
    proxy = urllib.request.getproxies().get("https")
    if not proxy:
        return http.client.HTTPSConnection(host, port)
    via = urllib.parse.urlsplit(proxy)
    conn = http.client.HTTPSConnection(via.hostname, via.port)
    conn.set_tunnel(host, port)
    return conn
```

UDP, QUIC, and clients that ignore the variables need `"network": true`.

### A folder the user picks

```json
"capabilities": { "providers": { "lyrics": true }, "sandbox": { "read": ["config:folder"] } },
"config_schema": { "type": "object", "properties": {
  "folder": { "type": "string", "format": "folder", "title": "Folder" }
} }
```

Setting the field needs no new approval: the plugin restarts with read access to that folder alone. A path that isn't absolute, isn't a folder, or is the user's home, a folder above it or inside rox's data isn't granted. Only the Plugins page writes a plugin's config.

### Unconfined

`"unconfined": true` under `capabilities` runs the plugin with the user's permissions, and the card says so. A catalogue lists such a plugin only behind a filter. A plugin approved as sandboxed never falls back: if the sandbox can't be applied, it doesn't start.

## Approval

Switching a plugin on approves exactly its files, by a SHA-256 hash over every file, stored per machine, along with the tier, every ask and what this kernel can enforce. A changed file, a new version, a manifest that asks for more or changes its hosts, or a system that enforces more or less switches the plugin off until it's confirmed again.

- Writing into its own folder changes the hash. Write only under `data_dir`.
- A symlink anywhere in the folder refuses the plugin, as does a folder or `.roxp` that is a symlink, or a file name that isn't UTF-8.
- A top-level `_rox/` folder is reserved: a folder holding one doesn't load, and Pack refuses it.
- `.DS_Store`, `Thumbs.db` and `desktop.ini` are left out of the hash. `__pycache__` and `bin/` are hashed.

Developer mode, the terminal button beside a plugin folder's switch, approves each save and restarts the plugin until rox quits or the plugin is switched off. A save that adds a capability, provider or program, changes the entry, or flips scrobbling still switches it off. A package has no Developer mode.

## Wire format

One JSON object per line, UTF-8, at most 1 MiB. Every request has an `id`, and the answer echoes it with `result` or `error: {"code": n, "message": ".."}`. `jsonrpc` is optional on answers and has to be `"2.0"` when present. `"result": null` is valid. Flush stdout after every line.

rox keeps many requests in flight and takes answers in any order. Results are parsed strictly: an unknown field fails the call with an error naming it. A line that doesn't parse, has an unknown frame key, or answers an unknown id is logged and dropped, and its call times out.

`code` has to be an integer, but rox reads only `message`: shown to the user when the call was theirs, logged otherwise. The examples use -32601 for an unknown method, -32602 for bad params and -32000 for the rest.

Each stderr line goes to rox's log as `plugin <id>: <line>`, in the Console window (F12) and `<data>/logs/rox.log`. A plugin never sends requests to rox.

## Methods

| Method | Params | Answers |
|---|---|---|
| `hello` | `api`, `config`, `data_dir`, `platform`, `features`, `locale` | `{name, version, api}` |
| `source.browse` | `node`, `cursor`, `view` | a page |
| `source.search` | `query`, `cursor`, `view` | a page |
| `source.sync` | `collection`, `token`, `cursor` | tracks and a token |
| `source.open` | `key` | a stream |
| `source.read` | `stream`, `offset`, `len` | `{data}`, base64 |
| `source.close` | `stream` | null |
| `source.cover` | `key` | `{mime, data}` with base64 data, or null |
| `source.radio` | `seed`, `cursor`, `count` | `{tracks, cursor}` |
| `source.link` | `item` | `{url}`, or null |
| `source.lyrics` | `key` | `{text, synced}`, or null |
| `source.action` | `action`, `items`, `params` | an outcome, or `{job}` |
| `source.job` | `job` | progress, then the outcome |
| `source.cancel` | `job` | null |
| `source.flags` | `items` | `{flags}` |
| `provider.lyrics` | `artist`, `title`, `album`, `duration_secs` | `{candidates}`, or null |
| `provider.metadata` | `artist`, `title`, `album`, `duration_secs` | `{candidates}`, or null |
| `provider.artist` | `name`, `lang` | an artist sheet, or null |
| `shutdown` | | null, then exit |

`source.close` is sent when rox drops a stream, and nothing waits on its answer. `source.cover` is asked for a track's `key` or a node's `art` when no cover is stored.

### hello

The first request. Nothing else is sent until it's answered.

```
→ {"jsonrpc":"2.0","id":1,"method":"hello","params":{"api":1,"config":{"volume":30},"data_dir":"/home/me/.local/share/rox/plugin-data/tones","platform":"linux-x86_64","locale":"en-CA","features":["notice"]}}
← {"jsonrpc":"2.0","id":1,"result":{"name":"Tones","version":"0.1.0","api":1}}
```

`config` is the stored settings, `{}` or null when there are none. An unsupported `api` in the answer makes rox hang up. `locale` is rox's interface language as a BCP 47 tag, taken at start, and may be missing.

`features` lists the optional parts of API 1 this host reads. A result that uses an unlisted feature is refused, so check first, and treat a missing list as empty. This host lists `notice`, `notice-link`, `node-kind`, `node-art`, `sections`, `views`, `fields`, `tiles`, `home`, `open-duration`, `go-to`, `flags` and `chapters`.

### source.browse and source.search

`node: null` asks for the roots:

```
→ {"jsonrpc":"2.0","id":2,"method":"source.browse","params":{"node":null,"cursor":null}}
← {"jsonrpc":"2.0","id":2,"result":{"entries":[{"node":{"id":"tones","title":"Tones","subtitle":"6 sine tones","collection":true}},{"track":{"key":"tone:A3","title":"A3, 220 Hz","duration_ms":10000}}],"cursor":"4"}}
```

Search takes `query` and answers the same shape. A non-null `cursor` means another page, fetched by sending it back. An entry is `{"node": ...}`, `{"track": ...}`, or with `sections`, `{"section": {"title": "Albums"}}`, a heading over the entries after it. With `tiles`, `"layout": "tiles"` on a section shows its entries as a row of covers, or a grid when it's the page's only section.

| Track field | |
|---|---|
| `key` | Required and non-empty. It's the track's library path, so it has to stay the same across sessions and plugin versions. |
| `title`, `artist`, `album_artist`, `album`, `genre`, `codec` | Strings. |
| `year`, `disc_no`, `track_no`, `duration_ms`, `bitrate_kbps` | Numbers. |
| `live` | A stream with no end. |
| `values` | Field values by id, with `fields`. |
| `go_to` | With `go-to`: `{"album": node, "artists": [nodes]}`, both optional, each a node `source.browse` answers for. Kept by sync. |
| `flags` | With `flags`. See [Flags](#flags). |

| Node field | |
|---|---|
| `id` | Required and non-empty. |
| `title`, `subtitle` | Strings. |
| `collection` | `true` lets the user keep it in the library. |
| `kind` | With `node-kind`: `album`, `playlist`, `artist` or `folder`. |
| `art` | With `node-art`: a key passed to `source.cover`. |
| `home` | With `home`, on a root: rox lists the node's page under the roots in its place. Only the first counts. |
| `values`, `flags` | As on a track. |

A missing field reads as empty. Null is refused, so write `""` or `0`.

#### Notices

With `notice`, a page can carry a line above its entries:

```
"notice": {"text": "Sign in at https://example.com/device with the code ABCDE.", "kind": "setup", "link": {"url": "https://example.com/device?code=ABCDE", "label": "Sign In"}}
```

`kind` is `info` (default) or `setup`, which adds a button to the plugin's settings. `link` needs `notice-link`: an `http` or `https` URL opened on click, with `label` defaulting to Open Link. rox reads a notice from a place's first page only. The user can hide an `info` notice above entries, so say what the user must do in a `setup` notice or on an empty page.

#### Views

With `views`, a first page can offer other listings:

```
← {"jsonrpc":"2.0","id":4,"result":{"entries":[ ... ],"cursor":"50","views":[{"id":"all","label":"All"},{"id":"albums","label":"Albums"}],"view":"all"}}
→ {"jsonrpc":"2.0","id":5,"method":"source.search","params":{"query":"minor","cursor":null,"view":"albums"}}
```

`view` names the current one and has to be listed. Its later pages carry the same `view`. Opening a node, searching again or going up starts over without one.

#### Fields

With `fields`, a page can declare columns the service knows:

```
← {"jsonrpc":"2.0","id":4,"result":{"entries":[{"track":{"key":"t1","title":"...","values":{"popularity":78}}}],"cursor":"50","fields":[{"id":"popularity","label":"Popularity","kind":"percent"}]}}
```

`kind` is `count`, `percent` (0 to 100), `date` (`YYYY-MM-DD` or a prefix) or `text`. A value is a number or string, and one for an undeclared field fails the page. rox reads fields from the first page. Values aren't kept with library tracks.

### source.sync

```
→ {"jsonrpc":"2.0","id":5,"method":"source.sync","params":{"collection":"tones","token":null,"cursor":null}}
← {"jsonrpc":"2.0","id":5,"result":{"unchanged":false,"tracks":[ ... ],"cursor":"4","token":null}}
→ {"jsonrpc":"2.0","id":6,"method":"source.sync","params":{"collection":"tones","token":null,"cursor":"4"}}
← {"jsonrpc":"2.0","id":6,"result":{"unchanged":false,"tracks":[ ... ],"cursor":null,"token":"bbeea25a853c2c83"}}
```

Only the first request carries the token from the last complete sync, and `"unchanged": true` there ends the sync with nothing written. The last page, with a null `cursor`, holds the new token. rox replaces the collection's tracks only after the last page, so a failed sync changes nothing. Kept collections sync when the plugin starts and on Sync Now.

### source.open

```
→ {"jsonrpc":"2.0","id":7,"method":"source.open","params":{"key":"tone:A4"}}
← {"jsonrpc":"2.0","id":7,"result":{"stream":"s1","hint":"wav","length":882044,"seekable":true,"live":false}}
```

| Field | Meaning |
|---|---|
| `stream` | An id the plugin picks. |
| `hint` | A container extension, or `""` to sniff. |
| `length` | Total bytes, or null. |
| `seekable` | A read at any offset works. |
| `live` | No end and no duration. |
| `buffer` | Optional. `"ahead"` reads one chunk ahead instead of downloading the whole track. |
| `duration_ms` | With `open-duration`, for a container that doesn't state its length. The container's own wins. |
| `chapters` | With `chapters`: `[{start_ms, title}]`. rox sorts them and skips blank titles. A missing or unknown key fails the open. Ignored on a live stream. |

### source.read

```
→ {"jsonrpc":"2.0","id":8,"method":"source.read","params":{"stream":"s1","offset":0,"len":262144}}
← {"jsonrpc":"2.0","id":8,"result":{"data":"UklGRnR1DQBXQVZFZm10IBAAAAABAAEARKwAAIhYAQAC..."}}
```

Up to `len` bytes from `offset`. Fewer is fine, empty `data` ends the stream, and more than `len` is refused. rox never overlaps reads on one stream, and reads a stream that can't seek in order. Reads on different streams can run at once. Recover a lost upstream inside the read, and answer an error only when that fails.

### source.radio

Sent with `"radio": true`, for Play Similar on a track's `key` or a node's `id`:

```
→ {"jsonrpc":"2.0","id":12,"method":"source.radio","params":{"seed":"t1","cursor":null,"count":20}}
← {"jsonrpc":"2.0","id":12,"result":{"tracks":[ ... ],"cursor":"20"}}
```

A node's own tracks play first. Leave a seed track out of its station. rox asks again with the last `cursor` as the queue runs down, while continuation is on, and a null `cursor` ends the station. Return at most `count` tracks.

### source.link

Sent with `"links": true`, when the user picks Open in Browser or Copy Link on an item:

```
→ {"jsonrpc":"2.0","id":13,"method":"source.link","params":{"item":"t1"}}
← {"jsonrpc":"2.0","id":13,"result":{"url":"https://example.com/track/t1"}}
```

`url` has to be `http` or `https`. rox asks on every click and never fetches the page.

### source.lyrics

Sent with `"lyrics": true` once the user switches Lyrics on for the plugin, for its own tracks, before the lyrics providers are asked:

```
→ {"jsonrpc":"2.0","id":14,"method":"source.lyrics","params":{"key":"chord:A minor"}}
← {"jsonrpc":"2.0","id":14,"result":{"text":"[00:00.00]A3\n[00:05.00]C4\n[00:10.00]E4","synced":true}}
```

`text` is LRC when `synced` is true and plain lines otherwise. Null hands the track to the providers.

### provider.lyrics

Sent with `"providers": {"lyrics": true}` once the user switches Lyrics on (the switch `source.lyrics` uses), for every lyrics lookup on any library track:

```
→ {"jsonrpc":"2.0","id":21,"method":"provider.lyrics","params":{"artist":"Some Artist","title":"Some Song","album":"","duration_secs":241.3}}
← {"jsonrpc":"2.0","id":21,"result":{"candidates":[{"artist":"Some Artist","title":"Some Song","album":"","duration_secs":241.0,"text":"[00:12.00]<00:12.00>Bring <00:12.40>me ...","synced":true,"confidence":0.95}]}}
```

`params` are the track's tags, with `duration_secs` null when unknown. A candidate's `artist`, `title`, `album` and `duration_secs` are optional. `text` can't be blank, and enhanced LRC word timings are used. `confidence` is optional, 0 to 1: rox scores each candidate by comparing tags and blends `confidence` in at 40 percent.

### provider.metadata

Sent with `"providers": {"metadata": true}` once the user switches Tag Lookup on, when the user looks up a track's tags. Same `params` as `provider.lyrics`:

```
← {"jsonrpc":"2.0","id":22,"result":{"candidates":[{"title":"Some Song","artist":"Some Artist","album":"Some Album","album_artist":"","artist_sort":"","album_artist_sort":"","year":"2003","track_no":"4","disc_no":"","duration_secs":241.0,"confidence":0.9}]}}
```

Every field is optional, and all but `duration_secs` and `confidence` are strings. An empty field leaves that tag alone. Nothing is written until the user applies a candidate.

### provider.artist

Sent with `"providers": {"artist": true}` once the user switches Artist Info on, for the Biography panel. `lang` is the interface language's primary subtag:

```
→ {"jsonrpc":"2.0","id":23,"method":"provider.artist","params":{"name":"Some Artist","lang":"en"}}
← {"jsonrpc":"2.0","id":23,"result":{"bio":"...","url":"https://example.com/artist/1","tags":["..."],"similar":["..."],"country":"US","formed":2001,"ended":null}}
```

`bio` is required: plain paragraphs separated by blank lines. Answer null rather than a sheet with no bio. `url` (`http` or `https`), `tags` and `similar` (names), `country` (ISO 3166 alpha-2, capitals), `formed` and `ended` (years) are optional. A sheet with an image fails. A plugin's sheet replaces the built-in providers' bio and the fields it fills. Of several plugins, the first by name with a sheet wins. rox keeps the answer for a month.

### Actions

```json
"actions": [
  {
    "id": "export",
    "label": "Export WAV",
    "on": ["track", "node"],
    "params": { "type": "object", "properties": {
      "seconds": { "type": "integer", "title": "Length", "minimum": 1, "maximum": 60, "default": 10 }
    } }
  }
]
```

| Key | Meaning |
|---|---|
| `id` | Unique among the plugin's actions. |
| `label` | Non-empty, shown as written. |
| `on` | Non-empty. `track` (the plugin's tracks, anywhere, one or a selection of only its tracks), `node` (its nodes in the panel), `source` (the panel's menu, no items). Unknown names are skipped. |
| `icon` | Optional SVG, under the source icon's rules. |
| `when` | Optional flag name, or `!name`, a row has to carry or lack. Lowercase letters, digits, `-` and `_`. |
| `params` | Optional JSON Schema in the `config_schema` subset, asked for in a dialog with `default` filled and `required` enforced. |

A repeated `id`, an empty `label` or an empty `on` refuses the plugin. A selection is one call, with `items` the tracks' keys or nodes' ids, empty on `source`:

```
→ {"jsonrpc":"2.0","id":14,"method":"source.action","params":{"action":"export","items":["tones"],"params":{"seconds":10}}}
← {"jsonrpc":"2.0","id":14,"result":{"job":"j1"}}
```

An action done within the call answers an outcome instead: `message`, and optionally `link` (`http` or `https`, an Open Link button) and `reveal` (an absolute path, a Show in Folder button). An outcome that's only a `reveal` opens the file manager at once. Without a `message` the toast reads "<label> finished". `null` is an empty outcome.

A job is polled with `source.job` about once a second:

```
→ {"jsonrpc":"2.0","id":15,"method":"source.job","params":{"job":"j1"}}
← {"jsonrpc":"2.0","id":15,"result":{"done":3,"total":6,"text":"C4, 262 Hz"}}
← {"jsonrpc":"2.0","id":19,"result":{"done":6,"total":6,"text":"","finished":true,"message":"Exported 6 tones","reveal":"/home/me/.local/share/rox/plugin-data/tones/exports"}}
```

`done` counts in any unit up to `total`, which is 0 when unknown. `text` says what it's doing. `finished` ends it well, with the outcome fields. `error` ends it failed, with the reason. A job has no time limit, but a failed or timed-out poll fails it, so keep a job's state while the plugin runs. Stop in the Tasks window sends `source.cancel`: answer the next poll with an `error`. rox stops polling ten seconds after a cancel.

#### Flags

With `flags`, a track or node can carry `flags`, names for its state now. Left out means unknown and `[]` means none. rox offers an action with a `when` if any picked row can take it, and a row with unknown flags takes any. Sync ignores `flags`.

For library rows, rox asks `source.flags` once the plugin is up and after each sync, up to 500 keys a call, and only when an action has a `when`. Items missing from the answer stay unknown:

```
→ {"jsonrpc":"2.0","id":20,"method":"source.flags","params":{"items":["t1","t2"]}}
← {"jsonrpc":"2.0","id":20,"result":{"flags":{"t1":["favourite"],"t2":[]}}}
```

An action's answer or a job's last state can carry `flags` for the items it changed, keyed like `items`: `{"message":"Added to favourites","flags":{"t1":["favourite"]}}`. rox uses the newest flags it saw.

### Favourites

```json
"actions": [
  { "id": "favourite", "label": "Add to Favourites", "on": ["track"], "when": "!favourite" },
  { "id": "unfavourite", "label": "Remove from Favourites", "on": ["track"], "when": "favourite" }
],
"favourites": { "add": "favourite", "remove": "unfavourite" }
```

Both have to be different actions on `track`. With Sync Favourites on, a heart given or taken on one of the plugin's tracks runs the matching action, at most 20 keys a call, one call at a time, with the message unshown. rox reads the service's side from the `favourite` flag, so answer `source.flags` and return `favourite` in the action's `flags`.

### shutdown

```
→ {"jsonrpc":"2.0","id":11,"method":"shutdown"}
← {"jsonrpc":"2.0","id":11,"result":null}
```

Then exit. Exit when stdin closes too: it's the only signal that reaches a plugin on every OS when rox goes away without a shutdown.

## Streams

rox decodes a plugin's bytes as it does files: CAF, MP4, Matroska, Ogg, AIFF, WAV, and raw ADTS AAC and MP3. There's no MPEG-TS reader, so join a segmented upstream into one continuous stream.

A seekable stream of known length up to 64 MB, without `buffer: "ahead"`, is downloaded whole as it plays. Anything else is read one 256 KiB chunk ahead. Near the end of a track, rox opens the next plugin tracks in the queue early, and closes one not played within 60 seconds. Live streams aren't opened early.

When a read fails, rox reopens the stream after 0, 1, 2 and 4 seconds. A seekable stream of known length resumes at the failed byte if the reopened stream has the same length, and any other stream ends. A live stream should answer each read with what it has ready, since filling 256 KiB at 128 kbps takes 16 seconds, past the read timeout. rox keeps reading a paused live stream and hangs up after 30 minutes. [Streams](docs/03-implementation/10-plugins.md#streams) in the long form has the details.

## Tracks in the library

A track joins the library when the user keeps a collection holding it, or adds it on its own. A sync makes a collection hold exactly what it returned. A track played from the panel without being kept stays out of the library, and is deleted at startup after 30 days unplayed, unless it's in the saved queue. A plugin's tracks show only while it's on and in the plugins folder, and are deleted only on Remove. Playlist entries and history reattach to a track that returns with the same key. Tracks scrobble only with `"scrobble": true` and Scrobble Plays on.

## Panels

A running plugin with a source is listed under Add Panel > Plugins, opening the External Sources panel on it. `capabilities.panels` adds presets of panels rox has:

```json
"panels": [
  { "name": "Library", "preset": { "panel_name": "library", "info": { "panel": { "query": "source:tones", "search": true } } } }
]
```

`panel_name` is the panel kind and `info.panel` its settings. To get one, set a panel up, Save As Preset from its menu, and copy its `panel` from `bundle.panel_presets` in `workspace.json` in rox's data folder. A `source browser` preset has to name `plugin:<id>`, and replaces the plugin's own External Sources entry. An unknown `panel_name` is skipped.

## Process lifecycle

One process per plugin, started by the first call that needs it, in the plugin's folder, with `PATH` set to its `bin/`, Program Folders, then rox's PATH. After an unexpected exit, in-flight calls fail and the next call restarts it after 0, 1, 2 or 4 seconds for the first through fourth crash in ten minutes. The fifth stops it with "Stopped after repeated crashes" until the user switches it off and on. Failing to start or failing `hello` counts as a crash.

Switching off sends `shutdown`, waits up to 2 seconds for calls in flight, then closes stdin and kills what's left. A config change restarts the plugin. On Linux and macOS the plugin leads a process group that's killed with it, and a child that leaves the group escapes. On Windows it runs without a console in a job object that's ended with it.

## Platforms

- The Flatpak build sees no host programs. Its runtime has Python 3. Anything else ships under the plugin's `bin/`, with its executable bit set.
- A macOS app started from Finder or the Dock has no shell PATH, so Homebrew's folders go in Program Folders.
- Windows and macOS usually have no Python.
- On Windows a running native plugin's files can't be replaced. Switch it off before updating its folder.

## Timeouts and caps

| What | Limit |
|---|---|
| `hello`, from the spawn | 30 s |
| `source.browse`, `.search`, `.radio`, `.link`, `.lyrics`, `.flags`, `.action`, `.job`, `.cancel`, later sync pages, `provider.*` | 15 s |
| A sync's first page | 60 s |
| `source.open` | 20 s |
| `source.read`, `source.cover` | 10 s |
| `shutdown` | 2 s, then killed |
| A line on stdout | 1 MiB |
| A string in a result | 4 KiB |
| Entries or tracks per page, radio batch | 500 |
| Actions a plugin declares | 16 |
| Flags on an item | 16 |
| Views a page offers | 12 |
| Fields a page declares | 4 |
| Chapters an open names | 500 |
| A lyrics sheet | 256 KiB |
| Candidates in a `provider.*` answer | 50 |
| An artist's bio | 64 KiB |
| Rows read to sort by a field | 1,000 |
| Tracks read from a node to play it or start a radio | 1,000 |
| A read's `len` | 256 KiB asked, 512 KiB at most |
| A stderr line | 4 KiB |
| Sync pages per collection | 2,000 |
| Entries in a `.roxp` | 20,000 |
| A `.roxp`, unpacked | 1 GiB |

A timed-out call fails alone. A longer stdout line is dropped. A result over a cap fails its call.

## What a plugin can't do

- Run code in rox's UI or draw anything.
- Process audio or hook the engine.
- Hand rox a URL to fetch. rox never fetches an address a plugin chose.
- Call rox or reach the [control socket](README_IPC.md).
- Write into its own folder without switching itself off.
- Scrobble without declaring it.

## Trying a plugin without rox

From the tones folder:

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"hello","params":{"api":1,"config":{},"data_dir":"/tmp/tones","platform":"linux-x86_64"}}' \
  '{"jsonrpc":"2.0","id":2,"method":"source.browse","params":{"node":null,"cursor":null}}' \
  | python3 -B -u tones.py
```

`-B` keeps Python from writing `__pycache__`, which would change the hash. `-u` flushes stdout after every line. rox sets both for a plugin it starts, and a shell doesn't.
