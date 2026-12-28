# The control socket

rox's machine interface: newline-delimited JSON-RPC 2.0 over a Unix domain socket on
Linux and macOS, a named pipe on Windows. Anything running as your user can read the
library, watch the player, and drive playback through it. Media keys and desktop
now-playing use MPRIS as usual; this is the surface for front ends and scripts.

The socket binds when rox launches and stays up until it quits, including while rox
is windowless in the tray. Each data directory gets its own socket, so a
`--portable` or `--fresh` run has its own control surface instead of steering the
daily driver.

## Where to find it

| Platform     | Path                                                                                        |
| ------------ | ------------------------------------------------------------------------------------------- |
| Linux, macOS | `$XDG_RUNTIME_DIR/rox-ipc-<hash>.sock`, or the same name in the data directory when no runtime dir exists |
| Windows      | `\\.\pipe\rox-ipc-<hash>`                                                                    |

The hash is derived from the data directory. Settings > Application > Control Socket
shows the exact path, with buttons to copy it or reveal it in the file manager.

## Wire format

One JSON object per line, LF-terminated, UTF-8, frames capped at 1 MiB. A request
has `id`, `method`, and optional `params`; every request gets exactly one response
frame echoing the id, with either `result` or `error`.

A connection opens with a handshake naming the protocol generation it speaks. Every
other method is refused until then:

```
→ {"id": 1, "method": "hello", "params": {"protocol": 1}}
← {"jsonrpc": "2.0", "id": 1, "result": {"name": "rox", "version": "1.19.0", "protocol": 1}}
```

The protocol number moves only on breaking changes. New methods and new response
fields arrive without a bump, so clients should ignore fields they don't know.

## Methods

Transport verbs return the full player status, so a caller sees what its command
did without a second round trip.

| Method                                                     | Params                                        | Answers                                                                |
| ---------------------------------------------------------- | --------------------------------------------- | ---------------------------------------------------------------------- |
| `transport.status`                                         |                                               | playing, position, duration, volume, mute, speed, Keep Pitch, pitch, A-B section, queue revision, and the current track as a [track row](#track-rows) |
| `transport.toggle` `.play` `.pause` `.next` `.prev` `.stop` |                                               | status                                                                 |
| `transport.seek`                                           | `{"to": secs}` or `{"by": secs}`              | status                                                                 |
| `transport.set_volume`                                     | `{"volume": 0..1}`, 0..2 with Volume Boost    | status                                                                 |
| `transport.set_speed`                                      | `{"speed": 0.5..2}`                           | status                                                                 |
| `transport.set_pitch`                                      | `{"pitch": -12..12}`, in semitones            | status                                                                 |
| `transport.ab`                                             | `{"action": "mark"/"clear"}` or `{"a": secs, "b": secs}` | status                                                      |
| `queue.list`                                               |                                               | every entry with its stable id, path, explicit flag, current marker, and its track row under `track` |
| `queue.add`                                                | `{"paths": [..], "mode": "end"/"next"/"now"}` | `{"queued": n}`                                                        |
| `queue.remove`                                             | `{"ids": [..]}` or `{"id": n}`                | null                                                                   |
| `queue.move`                                               | `{"id": n, "after": n?}`                      | null                                                                   |
| `queue.jump`                                               | `{"id": n}`                                   | null                                                                   |
| `library.search`                                           | `{"query": "..", "limit": 1..500}`            | total hit count plus a track row per hit                                |
| `library.now_playing`                                      |                                               | the playing track's row with its clock, null while nothing plays        |
| `library.track`                                            | `{"key": "..", "include": [..]?, "limit": 1..50?, "timing": bool?}` | the track's row under `track`, plus each [section](#librarytrack) asked for |
| `library.look_up_lyrics`                                   | `{"key": ".."?, "timing": bool?}`             | one track's lyrics, looked up online when rox has none; see [looking up lyrics](#librarylook_up_lyrics) |
| `library.history`                                          | `{"key": ".."?, "limit": 1..500?, "before": cursor?}` | listens newest first and a `next` cursor; see [history](#libraryhistory) |
| `library.artwork`                                          | `{"path": ".."}`                              | `{"mime": "..", "data_base64": ".."}`                                   |
| `library.rescan`                                           |                                               | `{"started": true}`; an error while busy or without library folders     |
| `library.folders`                                          |                                               | each library folder with its `path`, `reachable`, `tracks`, `albums`, and `bytes`, plus `busy` and `watching` |
| `library.add_folder`                                       | `{"path": ".."}`                              | `{"path", "added", "covered_by", "absorbed", "scanning"}`; see [library folders](#library-folders) |
| `library.remove_folder`                                    | `{"path": ".."}`                              | `{"removed": ".."}`; the folder's tracks leave the library, the files stay |
| `settings.list`                                            |                                               | every setting these verbs reach: `key`, `type`, `values` or `min` and `max`, and the saved `value` |
| `settings.get`                                             | `{"key": ".."}`                               | `{"key", "value"}`                                                     |
| `settings.set`                                             | `{"key": "..", "value": ..}`                  | `{"key", "value"}`, once the file is written and the app follows       |
| `tasks.status`                                             |                                               | the analysis passes: switch state, tracks to do, progress while running |
| `tasks.start`                                              | `{"pass": "acoustic"/"replaygain"/"tempo"/"sortnames"/"romanize"/"recordings"/"lyrics"}` | what the pass took on: count, workers, estimate, save mode              |
| `tasks.stop`                                               | `{"pass": ..}`                                | `{"stopping": true}`; the pass drops out at the next file               |
| `workspace.import`                                         | `{"path": ".."}`                              | `{"name": ".."}`, the name it was stored under                          |
| `workspace.save`                                           | `{"name": ".."}`                              | `{"name": ".."}`; the live look saved under a name no workspace holds yet |
| `workspace.export`                                         | `{"name": "..", "path": "..", "capture"?: "current"/"both"}` | `{"path", "bytes", "previews"}`, a saved or shipped workspace written as a `.roxw`, with a screenshot of the front window in this theme or in both |
| `stats.export`                                             | `{"path": "..", "range"?: "all"/"year"/"month"/"week"/"2025"}` | `{"path", "range", "format", "rows"}`, every listen in the range written as CSV, or JSON for a `.json` path; see [listening export](#listening-export) |
| `assets.import`                                            | `{"path": ".."}`                              | `{"id", "file", "kind", "bytes"}`, the asset the live workspace now holds |
| `plugins.list`                                             |                                               | `{"enabled": bool, "plugins": [..]}`, each plugin that answers searches with its `source`, `label`, and `actions` (`id`, `label`, `on`, `params`, `when`) |
| `plugins.browse`                                           | `{"source": "..", "node"?, "view"?, "cursor"?, "sort"?}` | one page: `entries` (nodes, tracks and sections), `cursor`, `notice`, `fields` (each with `sorts`), `views`, `view`, `sorts`, `sorted` |
| `plugins.search`                                           | `{"source": "..", "query": "..", "view"?, "cursor"?, "sort"?}` | one page, as `plugins.browse` answers |
| `plugins.action`                                           | `{"source": "..", "action": "..", "items": [..]?, "params": {..}?}` | `{"done": true, "message", "link", "reveal"}`, or `{"done": false, "job", "message"}` for an action that runs on as a job |
| `plugins.install`                                          | `{"path": ".."}`                              | `{"id": ".."}`, the plugin it listed                                    |
| `plugins.pack`                                             | `{"id": "..", "path": ".."}`                  | `{"path", "previews"}`, an installed plugin folder written as a `.roxp`, with each screenshot's `file`, `bytes`, `width` and `height` |
| `renderers.install`                                        | `{"path": ".."}`                              | `{"id": ".."}`, the renderer it listed |
| `renderers.pack`                                           | `{"id": "..", "path": ".."}`                  | `{"path", "previews"}`, an installed renderer folder written as a `.roxr`, as `plugins.pack` answers |
| `objects.install`                                          | `{"path": ".."}`                              | `{"name": ".."}`, the name it was stored under, placed nowhere          |
| `objects.export`                                           | `{"item": "..", "path": "..", "name"?, "author"?, "description"?, "license"?, "window"?}` | `{"path", "name"}`, a canvas item written as a `.roxo` |
| `ai.status`                                                |                                               | `{"enabled": bool, "mcp": bool, "plugins": bool}`, the toggles rox-mcp checks |
| `ctl.status`                                               |                                               | `{"enabled": bool}`, the switch `rox ctl` checks before every command   |
| `subscribe`                                                |                                               | the pushed frames start: `{"subscribed": true}`                          |
| `debug.settings`                                           |                                               | the settings as saved, credentials redacted                            |
| `debug.panels`                                             |                                               | the frontmost workspace's panel tree, as the layout persist writes it   |
| `debug.thumbs`                                             |                                               | the artwork service's counters: requests, starts, lands, refused, pending, entries |
| `debug.workspace`                                          | `{"name": ".."}`                              | debug builds only: null; applies that workspace to the front window      |
| `debug.canvas_clock`                                       | `{"seconds": n}` or `{"seconds": null}`       | debug builds only: null; holds every canvas's clock at that many seconds, its time routes and the time its shader items see, or lets it run; a Shader panel keeps its own clock |
| `debug.entities`                                           |                                               | `{"total": n, "by_type": [[name, count], ..]}`, live gpui entity counts  |
| `debug.frames`                                             | `{"ms": 100..20000?, "window": id?}`          | after the span: `{"window", "frames", "span_ms", "mean_ms", "worst_ms"}`, what that workspace window drew |
| `debug.addons`                                             | `{"refresh": true}`, `{"install": ".."}`, `{"updates": true}`, `{"chip": true}` or `{"cancel": true}` | debug builds only: `{"packages": [..], "dropped": [..], "missed": [..]}`, `{"id", "kind", "sha256", "file"}`, `{"updates": [{"id", "sha256"}]}`, `{"chip": n}` or `{"cancelled": id}` |
| `debug.device_lost`                                        |                                               | debug builds only: `{"faulted": true}`; raises the output's device-lost flag, as an unplug does |
| `debug.milkdrop`                                           | `{"op"?: "status"/"load"/"lock"/"rescan"/"next"/"prev"/"frame", "path"?, "on"?, "window": id?}` | debug builds only: the front workspace's Milkdrop panel state; `frame` answers `{"width", "height", "seq", "mime", "data_base64"}` |
| `debug.reload_plays`                                       |                                               | debug builds only: null; the library rereads its play counts from the listens |
| `debug.windows`                                            |                                               | every open window: id, title, logical size, scale, and which is active   |
| `debug.actions`                                            | `{"filter": ".."}`, optional                  | `{"actions": [..]}`, the dispatchable action names                       |
| `debug.action`                                             | `{"name": "..", "data": any?, "window": id?}` | debug builds only: null; dispatched down that window's focus chain       |
| `debug.key`                                                | `{"keys": "ctrl-comma escape", "window": id?}` | debug builds only: `{"handled": [bool, ..]}`, one per keystroke          |
| `debug.type`                                               | `{"text": "..", "window": id?}`               | debug builds only: `{"typed": n}`, characters typed into the focused element |
| `debug.click`                                              | `{"x": .., "y": .., "button": ..?, "count": 1..3?, "modifiers": {..}?, "window": id?}` | debug builds only: null                                                  |
| `debug.hover`                                              | `{"x": .., "y": .., "leave": bool?, "window": id?}` | debug builds only: null; with `leave`, the pointer leaves the window from there |
| `debug.scroll`                                             | `{"x": .., "y": .., "dy": .., "dx": ..?, "window": id?}` | debug builds only: null                                                  |

Queue entry ids are stable handles: `queue.list` returns them, and remove, move,
and jump name entries by them, so an edit can't hit the wrong row when the queue
shifts underneath it. `queue.add` takes files and folders, filters to decodable
audio, and accepts `path#N` for a cue sheet's Nth track, the same spelling the m3u
export uses. `mode` places the batch: `end` behind what's queued, `next` right after
the playing track, `now` splices and plays.

`transport.set_volume`, `transport.set_speed` and `transport.set_pitch` bring a number
outside their range to the nearer end. Status carries the speed as `speed`, 1 being normal. A station plays at
1 whatever `speed` says. `keep_pitch` is true when another speed leaves the pitch as
recorded, and false when the pitch follows the speed. `settings.set` switches it, under
the key `speed_keep_pitch`. `pitch` is a shift in semitones, to a tenth, 0 being none. With
`keep_pitch` it's the whole change in pitch, and without it the shift adds to the one the
speed makes. It never changes how long a track takes. A change to any of them shows up as an `event.playback`
frame.

`transport.ab` drives the A-B repeat the transport button runs. `mark` steps the
same three-press cycle: the first marks A at the current position, the second marks
B and starts the section repeating, the third clears it. `clear` drops the section
wherever the cycle stands, and `a` with `b` sets one outright, both in track
seconds and at least a quarter second apart. Status carries the section as `ab`:
null with nothing marked, `{"a": secs}` while the cycle waits for B, and both ends
once it repeats. A skip or a seek outside the section clears it, and the change
shows up as an `event.playback` frame.

`workspace.import`, `plugins.install` and `renderers.install` take an absolute path to
a `.roxw`, a `.roxp` or a `.roxr` and do what a double-click on the file does. An
imported workspace joins the saved list under a name no other workspace holds, and the
front window offers it in the apply confirm. Nothing changes until someone answers
that. An installed plugin lists on the Plugins page and an installed renderer on the
Renderers page, switched off. Each install verb takes only its own kind, and a package
of the other kind answers `this is a renderer: renderers.install and renderers.pack take
it`, or the plugin's line. A file rox refuses comes back as `-32000` with the reason, so
a renderer packed as a `.roxp` answers `This is a renderer. A renderer ships as a .roxr
file with a renderer.json manifest.`

The rest of the file verbs stand in for a file picker or a save prompt, and each ends
in the function the window runs once its picker has a path. `assets.import` takes an
image or a font through the same kind and size checks the Workspace page's Add runs.
`workspace.export`, `stats.export`, `objects.export`, `plugins.pack` and `renderers.pack` write the file the window's
Export or Pack would: the path is absolute, its folder has to exist, and a path that's
already there, folder or file, is refused rather than written over, since the save
prompt asks before it replaces a file and a socket call has no one to ask.
`workspace.save` refuses a name already saved for the same reason. `objects.export`
names the item by its id in the canvas config `debug.panels` dumps, and finds the
canvas in the front workspace window, or the one `window` names, that holds it. None of
these applies, places, approves or switches anything on. `workspace.export` with
`capture` writes a picture of rox's own front window into the file it names, as the
export confirm's Export with a Screenshot does; where rox can't read a window back the
call fails with the reason.

## Library folders

`library.add_folder` gives the folder to the same add a picked folder goes through on
the Library panel, the launcher and Settings > Library, so it's scanned, watched and
saved the same way. The path has to be absolute, spelled without `.` or `..`, and a
folder that exists. The list never nests: a folder that is a library folder, or sits
inside one, is rescanned instead of added, and the reply names that folder as
`covered_by` with `added` false. A folder holding listed folders takes their place,
and they come back under `absorbed`. `library.remove_folder` takes a folder exactly as
`library.folders` lists it, drops it from the list and its tracks from the library,
and leaves the files where they are. Both are refused while the library is busy, where
the window's buttons would do nothing.

Right after launch the library's file is still opening, and an upgrade to a new version
can keep it opening for a while. Until it's open, `library.search`, `library.track`,
`library.history`, `library.folders`, `queue.list`, `tasks.start`, and a `queue.add` of
a library key or a station answer with the error "the library is still opening; try
again in a moment". Adding files and the transport methods work throughout.

## Settings

`settings.set` reaches a fixed list of settings, by the names `settings.list` gives.
A set writes the setting and runs what its switch on the Settings window or the menu
runs, so a new language rewords the open windows at once and a theme repaints them.
A value has to be the setting's type: `true` or `false`, a choice by the name the
settings file saves it under (`dark`, `de`, `system`), or a number inside the range
`settings.list` states. Anything else, and any key not on the list, is an
invalid-params error.

Accounts, tokens and passwords,
the folders rox reads and the programs it runs, the audio device and exclusive mode,
and the update channel stay with the Settings window. So does every approval gate: the
AI and MCP switches, the `rox ctl` switch, the plugin switch and a plugin's enable, and a
shader's approval.

Search uses the panels' query language: free terms match title, artist, album artist,
album, and genre, while a pin like `artist:name` or `year:1990` narrows one field. The
fields that take a pin are title, artist, albumartist, album, genre, year,
originalyear, folder, codec, source, comment, composer, rating, plays, lastplayed,
added, modified, intake, track, disc, length, bpm, bitrate, samplerate, bitdepth, filename,
releasetype, label, media, releasecountry, work, grouping, conductor, lyricist, arranger, remixer,
discsubtitle, movement, catalognumber, barcode, releasestatus, asin, composersort,
releaseid, releasegroupid, artistid, albumartistid, and discid. Any other tag of a file goes
by its own name: `tag:mood:calm`, or `tag:"album mood":calm` where the name has a space.
`rating`, `plays`, `lastplayed`, `added`, `modified`, `intake` and the file's numbers compare a number:
`rating:>=4`, `lastplayed:<30d` in days, `length:>5:00` in minutes and seconds,
`samplerate:>=96` in kilohertz. A hyphen excludes, so
`-lastplayed:<200d` finds what hasn't been played in 200 days, tracks never played
included. `folder:` matches any part of a path, and an equals sign with a full path takes
one folder and what's inside it: `folder:="/Music/Jazz"`. `has:lyrics` finds the tracks with
lyrics and `-lyrics` the ones without. `limit` defaults to 50 and caps at 500.

## Track rows

Every payload that describes a track carries the same row: `transport.status` and
`library.now_playing` for the playing track, each `queue.list` entry under `track`,
each `library.search` hit, the `event.track` push, `library.track`, and each
`library.history` entry. Every key is always present. A value the track doesn't have
is null, never a zero or an empty string, so an unrated track has a null `rating` and
an untagged one a null `artist`. A track that isn't in the library (a file opened
from the command line) keeps its `path`, `sub`, `source`, `key`, and a `title` taken
from the file name, with everything else null.

| Field                                                       | Holds                                                                    |
| ----------------------------------------------------------- | ------------------------------------------------------------------------ |
| `id`                                                        | the library's row id                                                     |
| `path` `sub` `source`                                       | where the track lives: the file or remote id, the cue track number (0 for a whole file), and `local`, `radio`, or a server's source |
| `key`                                                       | the one string that names the track, what `queue.add` and `library.track` take |
| `title` `artist` `album_artist` `album` `genre` `comment`   | the tags as stored                                                       |
| `year` `disc_no` `track_no`                                 | numbers off the tags                                                     |
| `date`                                                      | the date tag as `YYYY-MM-DD`, `YYYY-MM` when it stops at the month, null when it stops at the year |
| `duration_ms` `codec` `bitrate_kbps` `sample_rate_hz` `bit_depth` | the stream format                                                  |
| `rating`                                                    | 1 to 100, rox's own scale                                                |
| `plays`                                                     | listens on record; 0 is a real count                                     |
| `added` `size`                                              | when the track joined the library (unix seconds) and the file's size in bytes |
| `modified`                                                  | when a local file was last modified (unix seconds), as the last scan read it  |
| `intake`                                                    | the day the track came in (unix seconds), set once and kept when its file changes |
| `title_sort` `artist_sort` `album_artist_sort` `album_sort` | the sort names the file carries                                          |
| `remote_url` `remote_live`                                  | a radio station's stream URL, and whether it's a live broadcast; `remote_live` is null off a station |
| `track_gain_db` `track_peak` `album_gain_db` `album_peak`   | ReplayGain                                                               |
| `replaygain_source`                                         | `tag` when the numbers came off the file, `analyzed` when rox measured them |
| `bpm` `bpm_source`                                          | the tempo, and `tag` or `analyzed` the same way                           |
| `start_ms` `end_ms`                                         | a cue track's span inside its image; `end_ms` is null for the last track |

On a station that's announcing a song, the playing track's row carries the song's
title and artist, the station's name as `album`, and a null `duration_ms`.

## library.track

`key` takes the same strings as `queue.add`: a path, `path#N` for a cue track, a
station's stream URL, or a `source|path` key off any track row. A key with no row in
the library is refused. `include` adds sections next to the row, and nothing in any of
them is fetched from the network:

| Include      | Holds                                                                                   |
| ------------ | --------------------------------------------------------------------------------------- |
| `tags`       | every tag in the file, read on demand: `[{"key": "title", "value": ".."}, {"key": "TBPM", "value": "128"}, ..]`. Named fields use the row's names; everything else keeps the key its format writes. A binary frame has a null `value` and a `binary_bytes` size |
| `lyrics`     | the sheet the Lyrics panel would show: `source` (`sidecar`, `store`, or `embedded`), `file`, `synced` (`none`, `line`, or `word`), the raw `text`, and for a synced sheet `lines` with `at`, `end`, `text`, and per-word `words`. With `"timing": false`, `text` is the plain words and `lines` is left out |
| `acoustic`   | the live model, whether the track has an acoustic description, and its nearest `neighbours` as keys with a `distance`, one minus the cosine similarity, so 0 is identical. `limit` sets how many, 10 by default |
| `enrichment` | what rox has stored about the `artist`, `album_artist`, `album`, and each of the `genres`: sort names and who gave them, the cached biography with its tags, country, years, and which pictures are on disk, the cached release facts, and genre aliases. `plugin_text` marks a biography a plugin supplied |
| `stats`      | `plays` and `last_played` (unix seconds, null if never)                                  |

An unknown include name is an invalid-params error that lists the valid ones. A
section that can't be answered is null, and `reasons` says why: a remote track or a
cue track has no file of its own to read tags from, and a track with no stored sheet
has no lyrics.

`timing` is true unless it's sent as false, which gives the lyrics to read: one line per
row in the order they're sung, a blank row between verses, and no stamps, headers, voice
marks, readings or translations. Background vocals are a row under the line they back.
`synced` still says what timing the sheet has.

```
→ {"id": 4, "method": "library.track", "params": {"key": "/music/Homogenic/02 Joga.flac", "include": ["stats", "acoustic"], "limit": 2}}
← {"jsonrpc": "2.0", "id": 4, "result": {"track": {"id": 812, "key": "/music/Homogenic/02 Joga.flac", "title": "Joga", "artist": "Björk", "bpm": 92.4, "bpm_source": "analyzed", ..}, "stats": {"plays": 14, "last_played": 1761000000}, "acoustic": {"model": "builtin-v1", "embedded": true, "neighbours": [{"key": "/music/Post/05 Hyperballad.flac", "title": "Hyperballad", "artist": "Björk", "distance": 0.0821}, ..]}, "reasons": {}}}
```

## library.look_up_lyrics

Answers one track's lyrics, and looks them up when rox has none. `key` is any key
`library.track` takes, and without one it's the playing track. `timing` works as it does
there. A sheet rox already has is answered as it is and nobody is asked. Otherwise the
track's own source is asked first when it's a plugin or a Subsonic server, and then the
providers switched on under Settings > Providers. Only a match rox is sure of is saved, by the
rule the lyrics pass uses and in the place Settings > Providers names, never over lyrics
that are there.

```
→ {"id": 6, "method": "library.look_up_lyrics", "params": {"key": "/music/Homogenic/02 Joga.flac", "timing": false}}
← {"jsonrpc": "2.0", "id": 6, "result": {"key": "/music/Homogenic/02 Joga.flac", "artist": "Björk", "title": "Joga", "found": true, "saved": true, "lyrics": {"source": "store", "file": "..", "synced": "line", "text": ".."}, "reason": null, "note": null}}
```

`found` is false with a null `lyrics` when nobody had a match, when no match was sure
enough, and when the track is marked as having no lyrics, and `reason` says which. A sure
match that couldn't be written comes back with `saved` false, a null `source`, and the
error in `reason`. `note` is set on a cue track that has lyrics, since one sheet covers its
whole file. A cue track without any isn't looked up, for the same reason.

A lookup that can't be made is a `-32000` error with the reason: no provider is switched
on, the provider can't be reached or asked rox to wait, the station hasn't named a song,
the track has no artist or title, its file isn't there, nothing is playing, or another
lookup is still running. One lookup runs at a time. It can go out during the lyrics pass, and
the two share one request a second. After 25 seconds the answer is an error too, and the
lookup goes on and saves what it finds.

## library.history

Listens come newest first, `limit` at a time (50 by default, 500 at most). Each entry
has `played_at` in unix seconds, the track's `key`, `heard` (the title, artist, and
album as they were when it played, which on a station is the song that was on), and
the track row, null once the track has left the library. `key` narrows the list to
one track.

A page ends with `next`, a cursor to pass back as `before` for the page after it, or
null when the record ran out. The cursor is `played_at:id`, so two listens in the same
second still page apart. `before` also takes a bare unix timestamp, which starts at
the listens strictly earlier than that second.

```
→ {"id": 5, "method": "library.history", "params": {"limit": 2}}
← {"jsonrpc": "2.0", "id": 5, "result": {"entries": [{"played_at": 1761000400, "key": "/music/Homogenic/02 Joga.flac", "heard": {"title": "Joga", "artist": "Björk", "album": "Homogenic"}, "track": {..}}, ..], "next": "1761000300:5521"}}
```

The tasks methods drive the long passes the tasks window runs. The UI puts an
estimate and a worker slider in front of every start because a pass can cost an
afternoon and, in tags save mode, rewrites audio files; over the socket that
context comes back in the start reply instead, so the caller sees what it just
set going.

The debug methods let a script or an agent verify player and layout state against a
live instance without eyes on the screen. The drive half goes further and works the
UI, in debug builds only: `debug.action` dispatches an action as its keybinding would, and key, type,
click, hover, and scroll land synthetic input in gpui's own event pipeline, so no OS
input tools are involved. Coordinates are window-local logical pixels, and every
drive method takes an optional `window` id from `debug.windows`, defaulting to the
active window.

`debug.frames` times a workspace window's frames for a span, 2 seconds unless `ms`
says otherwise, then answers. Without `window` it takes the first workspace window.
A frame's cost runs from the top of the workspace's render to the end of the update
that drew it, after gpui presents: main-thread time for layout, paint and the
renderer's acquire and submit, plus its wait on the previous frame's GPU work. GPU
time the main thread never waits on doesn't show. A window with nothing moving
draws no frames, so give it something to animate first. One timing runs at a time.

`debug.addons` drives the Add-ons client, and exists in debug builds only: a release
build has neither the method nor the origin override below. `refresh` fetches each
listing's index and answers the packages of every listing that answered, each with its
`listing` host, a reason for every entry it refused under `dropped`, and the hosts that
didn't answer under `missed`. When none answers, it fails with the first one's reason.
`install` takes a package id from the cached index of the first listing in Settings
that has it, downloads and verifies
the file, then hands it to the same import or install that file takes from disk, and
answers the record it kept once the file is stored. It applies and switches on
nothing: the apply confirm or the Plugins page follows in the front window, as it
would for a double-click. An update of a workspace goes over the file the record names
and keeps its name. A record naming anything but a plain file in the workspaces folder,
or one whose file is gone, keeps both instead, and the log says why. An id of a kind
Add-ons doesn't list, `object/<id>` included, is refused. `updates` lists the id and
index hash of each package on record whose hash has moved, including one whose file
was deleted by hand. `chip` answers how many of those the
menubar's updates chip shows (the ones not dismissed), and `cancel` stops the install
in flight. A `refresh` lands the way the launch check's does: an open Add-ons window
reloads and the chip follows the new index. A debug build started with
`ROX_ADDONS_ORIGIN=http://127.0.0.1:<port>` reads Add-ons from that local static
server alone, in place of every listing in Settings.

`subscribe` enrols the connection in pushed frames. They arrive on the same
connection as `event.track`, `event.playback`, and `event.queue` objects with a
`method` but no `id`, which is what tells a push apart from a response. A subscriber
that stops reading is dropped rather than allowed to block the sender.

## Listening export

`stats.export` writes what the stats window's Export button writes, for the range the
window shows unless `range` names one. Ranges are cut the way the window cuts them, so
`year` is the last 365 days and `2025` is the local calendar year.

Listening time is kept per track per hour, not per listen, so a file holds two kinds of
row, oldest first. Each has `kind`, `when` (ISO 8601 with the local offset), `track`,
`artist`, `album`, `source`, `seconds` and `time`.

- `kind` `hour`: the seconds one track played inside one hour, `when` being the hour's
  start. It holds every second played, whether or not the play went on to count as a
  listen. `time` is `measured`.
- `kind` `listen`: one listen, `when` being when it started. One rox timed has `time`
  `in-hour-rows` and no `seconds`: its time is in that hour's row. One with no timing
  (imported, estimated, or from before rox measured time) has `time` `track-length` and
  the track's length as `seconds`, an estimate. If its track has left the library no
  length is known: `time` `unknown`, no `seconds`.

Summing `seconds` over a file gives the window's time for the range. CSV is UTF-8 with
a header row and RFC 4180 quoting. JSON is
`{"export": {"app", "version", "exported", "range": {"name", "since", "until"}}, "rows": [..]}`,
an open end of the range being null. Titles go out as they are stored.

## Sorting a plugin's listing

`plugins.browse` and `plugins.search` take `sort`, an order of up to 8 levels, each
`{"key": .., "descending": bool}` or `{"field": .., "descending": bool}`, with `descending`
false when left out. The keys are `album_artist`, `artist`, `title`, `album`, `year`,
`added`, `last_played`, `plays`, `rating`, `duration` and `track_number` (disc, then
track). A level that doesn't parse, an
unknown key, a key or field named twice, or more than 8 levels is `invalid_params`.

The plugin gets the order only for a place whose first page said it can sort, so list a
place once without `sort` first. The answer's `sorts` names the keys the place takes, and
each field's `sorts` says whether it takes that field. rox sends the levels from the start
of the order that the place takes and stops at the first one it doesn't. `sorted` is what
the plugin says it applied, the start of what was sent. Levels past it come back
unapplied, since the socket hands the page over as the plugin sent it.

## Errors

Failures come back as JSON-RPC error objects with the standard codes where they
apply and the `-32000` range for rox's own:

| Code   | Meaning                                                            |
| ------ | ------------------------------------------------------------------ |
| -32700 | parse error                                                        |
| -32600 | invalid request (including a frame past the 1 MiB cap)             |
| -32601 | method not found                                                   |
| -32602 | invalid params                                                     |
| -32000 | the app looked and couldn't answer (no library, no art, bad path)  |
| -32001 | handshake required: call `hello` first                             |
| -32002 | unsupported protocol generation                                    |
| -32003 | no answer from the app in 30 seconds; retry rather than assume     |
| -32004 | client-side only: the connection itself failed                     |

## rox ctl

An internal developer tool for working against the socket and testing it, not a
feature rox offers. It runs from the rox binary as `rox ctl`, starts nothing of the
app, and is off by default: it answers only while the running rox has "Enable rox
ctl" on, under Control Socket in Settings > Application. A debug build starts with
the switch on. While the switch is off, every command exits 1 with this on stderr:

```
rox ctl is off in this rox. Turn on "Enable rox ctl" under Control Socket in Settings > Application.
```

`--help` prints the usage either way. One call per invocation; `--json` prints raw
results for scripts, the default output is lines for people.

```
rox ctl [options] <command> [args]

options:
  --socket <path>    talk to this socket instead of deriving it
  --data-dir <path>  derive the socket for this data dir (a --portable rox)
  --window <id>      aim drive commands at this window (see `windows`)
  --json             print raw JSON results

commands:
  status                     what's playing and where its clock sits
  toggle | play | pause      the deck
  next | prev | stop
  seek <secs|+secs|-secs>    absolute, or relative when signed. On a
                             station the number is seconds behind the live
                             edge, since a broadcast has no position
  seek live [secs]           a station only: jump to the live edge, or that
                             many seconds behind it
  volume <0..1>               up to 2 with Volume Boost on
  speed <0.5..2>             1 is normal speed. A station always plays at 1
  pitch <-12..12>            semitones up or down, 0 for none
  ab [mark|clear|<a> <b>]    A-B repeat: step the cycle (default), clear
                             it, or set a section in seconds outright
  queue                      the play order with entry ids
  add [--next|--now] <what>  queue tracks (default: end of the queue): file
                             or folder paths, a stream URL of a station in
                             the library, or a source|path key off `search
                             --json`
  remove <id...>             drop queued entries by id
  jump <id>                  play a queued entry now
  search [--limit N] <terms> search the library
  now                        the playing track's full tags
  track [--include a,b] [--plain] <key>
                             everything stored about one track, by path or
                             a key off `search --json`; sections: tags,
                             lyrics, acoustic, enrichment, stats. --plain
                             takes the timing and marks out of the lyrics
  lyrics-lookup [--plain] [key]
                             the lyrics of one track, or of the playing one.
                             With none in rox it asks the providers that are
                             switched on and saves a match it's sure of
  history [--limit N] [--before C] [key]
                             what was played, newest first; --before takes
                             the cursor a page ends with
  rescan                     scan the library folders again
  tasks                      the long analysis passes and their progress
  task-start <pass>          start a pass: acoustic, replaygain, tempo,
                             sortnames, romanize, recordings, lyrics
  task-stop <pass>           stop a running pass at the next file
  watch                      follow playback, track, and queue events
  art <path> <out-file>      save a track's cover art
  library folders            the library folders with their track counts
  library add <dir>          add a folder, scanned and watched as a picked
                             one is
  library remove <dir>       drop a folder and its tracks; files stay
  settings list              the settings these verbs reach, with values
  settings get <key>
  settings set <key> <value> through the setting's own switch; bools are
                             true or false, choices by their saved name
  workspace import <file>    store a .roxw in the workspace list and offer
                             it for applying in the front window
  workspace save <name>      save the live look under a new name
  workspace export <name> <file> [--capture | --capture-both]
                             write a saved or shipped workspace as a .roxw,
                             with a screenshot of the front window in this
                             theme or in both
  stats export [range] <file>
                             every listen in a stats range: JSON for a
                             .json name, CSV for any other; range is all,
                             year, month, week or a calendar year, the
                             stats window's own when left out
  asset import <file>        add an image or font to the live workspace
  plugin install <file>      list a .roxp on the Plugins page, switched off
  plugin pack <id> <file>    pack an installed plugin folder as a .roxp
  renderer install <file>    list a .roxr on the Renderers page, switched off
  renderer pack <id> <file>  pack an installed renderer folder as a .roxr
  object install <file>      store a .roxo in the objects a canvas's Add
                             menu lists, placed nowhere
  object export [--name N] [--author A] [--description D] [--license L]
                <item> <file>
                             write a canvas item as a .roxo; exports never
                             write over a file
  raw <method> [json]        any method, params as one JSON argument

drive commands (the debug scope: work the UI without OS input tools):
  windows                    open windows with the ids drive commands take
  actions [filter]           dispatchable action names
  action <name> [json]       dispatch an action by name, data as JSON
  key <keystrokes...>        send keystrokes, e.g. ctrl-comma escape
  type <text...>             type into the focused element
  click <x> <y>              click at window-local logical pixels
                             (--right, --middle, --back, --forward,
                             --double)
  hover <x> <y>              move the mouse to a point
  scroll <x> <y> <dy> [dx]   scroll at a point, wheel lines, signed
  panels                     the frontmost workspace's dock tree
  frames [ms] [--redraw]     time a window's frames over a span (default
                             2000 ms): count, mean and worst cost. A
                             workspace window unless --window names another;
                             --redraw keeps an idle window drawing
  milkdrop [op] [arg]        the Milkdrop panel by verb: status (default),
                             load <file>, lock on|off, rescan, next, prev,
                             frame <out.png> (the engine's own frame)
```

No rox listening exits 2 with a sentence on stderr; a refused method exits 1 with
the server's error. `raw` covers anything the verbs don't:

```
rox ctl raw queue.move '{"id": 3, "after": 7}'
```

## Automated runs

A file picker is raised by the desktop portal, so it lands on the desktop even when
rox itself runs on a headless compositor. Started with `ROX_NO_NATIVE_DIALOGS=1`,
rox opens no native file or folder picker. Every picker answers the way a cancelled
one does, and opening a link in the browser, revealing a file in the file manager and
opening a file with its default program do nothing. Each refusal writes one log
line, `native dialog refused: <caller>` (or `link`, `reveal`, `open`), so a test can
see what it reached. The verbs above cover what those pickers were for.

The switch is read once at start. It doesn't reach what the UI toolkit opens on its
own, such as a link inside a biography's formatted text, nor what rox puts on the
session bus: media controls, the tray icon and taskbar progress.

## Security

The surface is local, never a network port. Auth is filesystem permissions: the
Unix socket is created user-only (0600), and the Windows pipe uses the platform's
default per-session access control. Remote access means proxying the socket
yourself.

`debug.settings` never prints a credential. The Icecast source user and password
read as `<redacted>` when they're set and stay empty when they aren't, so a dump
still tells the two apart. The file on disk and every other reader keep the real
values. Accounts, tokens and sessions live in a separate settings file the dump
never includes.
