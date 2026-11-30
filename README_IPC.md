# The control socket

rox's machine interface: newline-delimited JSON-RPC 2.0 over a Unix domain socket on Linux and macOS, and a named pipe on Windows. Anything running as your user can read the library, watch the player and drive playback through it. The socket is up from launch until rox quits, tray included, and each data directory gets its own.

```sh
roxctl status
roxctl raw library.search '{"query": "artist:Björk", "limit": 5}'
```

## Where to find it

| Platform | Path |
|---|---|
| Linux, macOS | `$XDG_RUNTIME_DIR/rox-ipc-<hash>.sock`. Without a runtime dir, the same name in the data directory, or in `<cache>/rox/` when the data directory's path is too long for a socket. |
| Windows | `\\.\pipe\rox-ipc-<hash>` |

The hash comes from the data directory. Settings > Application > Control Socket shows the exact path.

## Wire format

One JSON object per line, LF-terminated, UTF-8, at most 1 MiB. A request has `id`, `method` and optional `params`. Every request gets one response echoing the id, with `result` or `error`. A connection opens with a handshake, and every other method is refused until then:

```
→ {"id": 1, "method": "hello", "params": {"protocol": 1}}
← {"jsonrpc": "2.0", "id": 1, "result": {"name": "rox", "version": "1.19.0", "protocol": 1}}
```

The protocol number moves only on breaking changes. New methods and fields arrive without a bump, so ignore fields you don't know.

## Events

`subscribe` answers `{"subscribed": true}`, then the connection also receives notifications, frames with a `method` and no `id`, between responses:

| Event | Params | When |
|---|---|---|
| `event.track` | the playing track's row, or null | the track changes or playback stops |
| `event.playback` | the transport status | play state, volume, mute or the A-B section changes |
| `event.queue` | `{"queue_rev": n}` | the queue changes; fetch `queue.list` |

A subscriber that stops reading is dropped. Reconnect and subscribe again.

## Methods

Transport verbs answer with the full status.

| Method | Params | Answers |
|---|---|---|
| `transport.status` | | `playing`, `active`, `live`, `position_secs`, `duration_secs`, `volume`, `muted`, `queue_rev`, `ab`, `shift` (on a station) and `track`, a [track row](#track-rows) |
| `transport.toggle` `.play` `.pause` `.next` `.prev` `.stop` | | status |
| `transport.seek` | `{"to": secs}`, `{"by": secs}`, or on a station `{"behind": secs}` | status |
| `transport.set_volume` | `{"volume": 0..2}` | status |
| `transport.ab` | `{"action": "mark"/"clear"}` or `{"a": secs, "b": secs}` | status |
| `queue.list` | | each entry's stable `id`, path, explicit flag, current marker, and row under `track` |
| `queue.add` | `{"paths": [..], "mode": "end"/"next"/"now"}` | `{"queued": n}` |
| `queue.remove` | `{"ids": [..]}` or `{"id": n}` | null |
| `queue.move` | `{"id": n, "after": n?}` | null |
| `queue.jump` | `{"id": n}` | null |
| `library.search` | `{"query": "..", "limit": 1..500}` | the total hit count and a row per hit |
| `library.now_playing` | | the playing track's row with its clock, or null |
| `library.track` | `{"key": "..", "include": [..]?, "limit": 1..50?}` | the row under `track`, plus each [section](#librarytrack) asked for |
| `library.history` | `{"key": ".."?, "limit": 1..500?, "before": cursor?}` | listens newest first and a `next` cursor ([history](#libraryhistory)) |
| `library.artwork` | `{"path": ".."}` | `{"mime", "data_base64"}` |
| `library.rescan` | | `{"started": true}`, or an error while busy or with no folders |
| `library.folders` | | each folder's `path`, `reachable`, `tracks`, `albums` and `bytes`, plus `busy` and `watching` |
| `library.add_folder` | `{"path": ".."}` | `{"path", "added", "covered_by", "absorbed", "scanning"}` |
| `library.remove_folder` | `{"path": ".."}` | `{"removed": ".."}`. The files stay. |
| `settings.list` | | each setting: `key`, `type`, `values` or `min` and `max`, and `value` |
| `settings.get` | `{"key": ".."}` | `{"key", "value"}` |
| `settings.set` | `{"key": "..", "value": ..}` | `{"key", "value"}`, once written and applied |
| `tasks.status` | | each analysis pass's switch, tracks to do and progress, plus `plugin_jobs` |
| `tasks.start` | `{"pass": "acoustic"/"replaygain"/"tempo"/"sortnames"/"romanize"}` | count, workers, estimate and save mode |
| `tasks.stop` | `{"pass": ..}` or `{"job": n}` | `{"stopping": true}`. A pass stops at the next file. |
| `plugins.list` | | `enabled`, and each running plugin's `source`, `label` and `actions` |
| `plugins.browse` | `{"source", "node"?, "view"?, "cursor"?}` | one page of the plugin's catalogue, its roots without `node` |
| `plugins.search` | `{"source", "query", "view"?, "cursor"?}` | a page in the same shape |
| `plugins.action` | `{"source", "action", "items"?, "params"?}` | `{"done": true, "message", "link", "reveal"}`, or `{"done": false, "job", "message"}` |
| `plugins.install` | `{"path": ".."}` | `{"id": ".."}` |
| `plugins.pack` | `{"id": "..", "path": ".."}` | `{"path", "previews"}`, each preview's `file`, `bytes`, `width` and `height` |
| `renderers.install` | `{"path": ".."}` | `{"id": ".."}` |
| `renderers.pack` | `{"id": "..", "path": ".."}` | as `plugins.pack` |
| `workspace.import` | `{"path": ".."}` | `{"name": ".."}`, the name it was stored under |
| `workspace.save` | `{"name": ".."}` | `{"name": ".."}` |
| `workspace.export` | `{"name": "..", "path": "..", "capture"?: "current"/"both"}` | `{"path", "bytes", "previews"}` |
| `assets.import` | `{"path": ".."}` | `{"id", "file", "kind", "bytes"}` |
| `objects.install` | `{"path": ".."}` | `{"name": ".."}`, placed nowhere |
| `objects.export` | `{"item": "..", "path": "..", "name"?, "author"?, "description"?, "license"?, "window"?}` | `{"path", "name"}` |
| `ai.status` | | `{"enabled", "mcp", "plugins"}`, the switches `rox-mcp` checks |
| `subscribe` | | `{"subscribed": true}` |

### Debug methods

For checking a live instance from a script. Drive methods take an optional `window` id from `debug.windows`, default the active window, and coordinates in window-local logical pixels. Input goes through gpui's own event pipeline.

| Method | Params | Answers |
|---|---|---|
| `debug.settings` | | the settings as saved, credentials redacted |
| `debug.panels` | | the front workspace's panel tree |
| `debug.thumbs` | | the artwork service's cumulative counters |
| `debug.workspace` | `{"name": ".."}` | null; applies that workspace to the front window |
| `debug.canvas_clock` | `{"seconds": n}` or `{"seconds": null}` | null; holds every canvas's clock at that time, or releases it |
| `debug.entities` | | `{"total": n, "by_type": [[name, count], ..]}` |
| `debug.frames` | `{"ms": 100..20000?, "window": id?}` | `{"window", "frames", "span_ms", "mean_ms", "worst_ms"}` after the span (default 2 s) |
| `debug.milkdrop` | `{"op": "status"/"load"/"lock"/"rescan"/"next"/"prev"/"frame", "path"?, "on"?, "window"?}` | the Milkdrop panel's state, or for `frame` a PNG as `data_base64` |
| `debug.device_lost` | | `{"faulted": true}`; faults the output as an unplug does |
| `debug.reload_plays` | | null; republishes listens written straight into the database |
| `debug.catalog` | `{"refresh": true}`, `{"install": "..", "replace"?: bool}`, `{"updates": true}`, `{"chip": true}` or `{"cancel": true}` | debug builds only ([below](#debugcatalog)) |
| `debug.windows` | | each window's id, title, logical size, scale, and which is active |
| `debug.actions` | `{"filter": ".."}`? | `{"actions": [..]}` |
| `debug.action` | `{"name": "..", "data": any?, "window": id?}` | null; dispatched down the focus chain |
| `debug.key` | `{"keys": "ctrl-comma escape", "window": id?}` | `{"handled": [bool, ..]}` |
| `debug.type` | `{"text": "..", "window": id?}` | `{"typed": n}` |
| `debug.click` | `{"x", "y", "button"?, "count": 1..3?, "modifiers"?, "window"?}` | null |
| `debug.hover` | `{"x", "y", "leave": bool?, "window"?}` | null |
| `debug.scroll` | `{"x", "y", "dy", "dx"?, "window"?}` | null |

`debug.frames` times frames from the top of the workspace's render to the end of the update that drew it, including the wait on the previous frame's GPU work. A window with nothing moving draws no frames. One timing runs at a time.

## Queue

Queue entry ids are stable handles, so an edit can't hit the wrong row when the queue shifts. `queue.add` takes files and folders, filtered to decodable audio, `path#N` for a cue sheet's Nth track, a station's stream URL in the library, or the `source|path` key of a library row. `end` adds behind the queue, `next` after the playing track, and `now` splices and plays.

`transport.ab` with `mark` steps the button's cycle: mark A, mark B and repeat, clear. `clear` drops the section. `a` with `b` sets one, in track seconds, at least a quarter second apart. Status reports it as `ab`: null, `{"a": secs}` while waiting for B, or both ends. A skip or a seek outside the section clears it.

## Files

`workspace.import`, `plugins.install`, `renderers.install` and `objects.install` take an absolute path and do what opening the file does: a workspace joins the saved list and the front window offers to apply it, a plugin or renderer lists switched off, and an object is stored. Each install takes only its own kind. A file rox refuses answers `-32000` with the reason.

`workspace.export`, `objects.export`, `plugins.pack` and `renderers.pack` write what the window's Export or Pack would. The path is absolute, its folder has to exist, and an existing path is refused. `workspace.save` refuses a name already saved. `objects.export` names the item by its id in the canvas config `debug.panels` dumps. `workspace.export` with `capture` adds a screenshot of the front window, and fails with the reason where rox can't read a window back. `assets.import` runs the Workspace page's kind and size checks on an image or font. None of these applies, places, approves or switches anything on.

## Library folders

`library.add_folder` adds a folder as the Library panel does: scanned, watched and saved. The path has to be absolute, without `.` or `..`, and exist. A folder that is a library folder, or is inside one, is rescanned instead, with `added` false and that folder as `covered_by`. A folder holding listed folders replaces them and lists them under `absorbed`. `library.remove_folder` takes a folder exactly as `library.folders` lists it. Both are refused while the library is busy.

## Settings and search

`settings.set` reaches the fixed list `settings.list` gives, and runs what the setting's own switch runs. A value is `true` or `false`, a choice by its saved name (`dark`, `de`, `system`), or a number in the stated range. Anything else, and any other key, is invalid params. Accounts, tokens, the folders rox reads, the programs it runs, the audio device, exclusive mode, the update channel and every approval gate stay with the Settings window.

`library.search` uses the panels' query language. Free terms match title, artist, album artist, album and genre. A pin narrows one field, as in `artist:name` or `year:1990`: `title`, `artist`, `albumartist`, `album`, `genre`, `year`, `folder`, `codec`, `source`, `comment`, `rating`, `plays` and `added`. `limit` defaults to 50.

## Plugins

`plugins.browse`, `plugins.search` and `plugins.action` make the calls the External Sources panel and its menus make, and answer only while Enable Plugins is on. `source` is the plugin as `plugins.list` names it, or its bare id. An action's `params` are held to its declared schema, and its `items` to where it's offered. A job's number goes to `tasks.stop` as `job`. `plugins.install`, `plugins.pack` and the `renderers.*` methods work with plugins off.

## Track rows

Every payload that describes a track uses the same row, with every key present. A missing value is null, never a zero or empty string. A track outside the library has its `path`, `sub`, `source`, `key` and a `title` from its file name, and nulls elsewhere.

| Field | Holds |
|---|---|
| `id` | the library row id |
| `path` `sub` `source` | the file or remote id, the cue track number (0 for a whole file), and `local`, `radio` or a server's source |
| `key` | the string that names the track, as `queue.add` and `library.track` take it |
| `title` `artist` `album_artist` `album` `genre` `comment` | the tags |
| `year` `disc_no` `track_no` | numbers from the tags |
| `date` | `YYYY-MM-DD`, `YYYY-MM` when it stops at the month, null when it stops at the year |
| `duration_ms` `codec` `bitrate_kbps` `sample_rate_hz` `bit_depth` | the stream format |
| `rating` | 1 to 100 |
| `plays` | listens on record |
| `added` `size` | when it joined the library (unix seconds), and the file's bytes |
| `title_sort` `artist_sort` `album_artist_sort` `album_sort` | the file's sort names |
| `remote_url` `remote_live` | a station's stream URL, and whether it's live; `remote_live` is null off a station |
| `track_gain_db` `track_peak` `album_gain_db` `album_peak` | ReplayGain |
| `replaygain_source` | `tag` or `analyzed` |
| `bpm` `bpm_source` | the tempo, `tag` or `analyzed` |
| `start_ms` `end_ms` | a cue track's span; `end_ms` is null for the last track |

On a station announcing a song, the playing row has the song's title and artist, the station as `album`, and a null `duration_ms`.

## library.track

`key` is a path, `path#N`, a station's stream URL, or a `source|path` key from a row. A key with no library row is refused. `include` adds sections, none of them fetched from the network:

| Include | Holds |
|---|---|
| `tags` | every tag in the file: `[{"key": "title", "value": ".."}, {"key": "TBPM", "value": "128"}, ..]`. Named fields use the row's names, the rest the format's key. A binary frame has a null `value` and a `binary_bytes` size. |
| `lyrics` | `source` (`sidecar`, `store` or `embedded`), `file`, `synced` (`none`, `line` or `word`), the raw `text`, and for a synced sheet `lines` with `at`, `end`, `text` and `words` |
| `acoustic` | the model, whether the track has a description, and its nearest `neighbours` with a `distance` (one minus cosine similarity). `limit` sets how many, default 10. |
| `enrichment` | what rox stores about the `artist`, `album_artist`, `album` and `genres`: sort names and their source, the cached biography, release facts and genre aliases. `plugin_text` marks a biography from a plugin. |
| `stats` | `plays` and `last_played` (unix seconds, or null) |

An unknown name is invalid params listing the valid ones. A section that can't be answered is null, and `reasons` says why.

```
→ {"id": 4, "method": "library.track", "params": {"key": "/music/Homogenic/02 Joga.flac", "include": ["stats", "acoustic"], "limit": 2}}
← {"jsonrpc": "2.0", "id": 4, "result": {"track": {"id": 812, "key": "/music/Homogenic/02 Joga.flac", "title": "Joga", "artist": "Björk", "bpm": 92.4, "bpm_source": "analyzed", ..}, "stats": {"plays": 14, "last_played": 1761000000}, "acoustic": {"model": "builtin-v1", "embedded": true, "neighbours": [{"key": "/music/Post/05 Hyperballad.flac", "title": "Hyperballad", "artist": "Björk", "distance": 0.0821}, ..]}, "reasons": {}}}
```

## library.history

Listens newest first, `limit` at a time (50 by default, 500 at most). Each has `played_at` (unix seconds), the track's `key`, `heard` (title, artist and album as they were when it played), and the row, null once the track left the library. `key` narrows the list to one track. `next` is a cursor (`played_at:id`) to pass back as `before`, or null at the end. `before` also takes a bare unix timestamp.

```
→ {"id": 5, "method": "library.history", "params": {"limit": 2}}
← {"jsonrpc": "2.0", "id": 5, "result": {"entries": [{"played_at": 1761000400, "key": "/music/Homogenic/02 Joga.flac", "heard": {"title": "Joga", "artist": "Björk", "album": "Homogenic"}, "track": {..}}, ..], "next": "1761000300:5521"}}
```

## debug.catalog

Debug builds only. `refresh` fetches the index and answers `{"packages", "dropped"}`, with a reason for each refused entry. `install` downloads and verifies a package from the cached index, hands it to the import a file from disk takes, and answers `{"id", "kind", "sha256", "file"}`. With `"replace": true` an update of a workspace or object replaces the recorded file, and without it both are kept. `updates` lists packages whose index hash moved, with `asks` where the window offers Replace. `chip` answers the updates chip's count, and `cancel` stops the install in flight. `ROX_CATALOG_ORIGIN=http://127.0.0.1:<port>` points a debug build at a local server instead of `https://catalogue.rox.music`.

## Errors

| Code | Meaning |
|---|---|
| -32700 | parse error |
| -32600 | invalid request, including a frame past 1 MiB |
| -32601 | method not found |
| -32602 | invalid params |
| -32000 | rox couldn't answer (no library, no art, bad path) |
| -32001 | handshake required: call `hello` first |
| -32002 | unsupported protocol generation |
| -32003 | no answer from the app in 30 seconds |
| -32004 | client-side only: the connection failed |

## roxctl

The reference client. It doesn't ship with releases:

```sh
cargo build --release --package rox-cli
roxctl --help
```

One call per run. `--json` prints raw results, `--socket <path>` and `--data-dir <path>` pick a socket, and `--window <id>` aims drive commands. There's a command for most methods, `watch` follows the events, and `raw` sends anything:

```
roxctl raw queue.move '{"id": 3, "after": 7}'
```

It exits 2 when no rox is listening and 1 when a method is refused.

## Automated runs

Started with `ROX_NO_NATIVE_DIALOGS=1`, rox opens no native file or folder picker: each answers as cancelled. Opening a link, revealing a file and opening a file with its default program do nothing. Each refusal logs `native dialog refused: <caller>` (or `link`, `reveal`, `open`). The switch is read once at start, and doesn't reach links the UI toolkit opens itself or what rox puts on the session bus.

## Security

The surface is local, never a network port. The Unix socket is created user-only (0600), and the Windows pipe uses the platform's default per-session access control. Remote access means proxying the socket yourself. `debug.settings` shows the Icecast user and password as `<redacted>` when set and empty when not, and never includes the accounts file.
