# Tone Lists

An example rox source plugin with playlists, written to be copied. It plays six sine
tones it makes itself, and keeps playlists of them on a pretend service: a JSON file in
its data folder. rox shows those playlists in its Playlists panel beside yours, and
every edit made there goes back to the file. It needs no network, no account and nothing
beyond Python 3's standard library.

Start with [Tones](../tones/) if you haven't written a plugin before. This one leaves out
everything Tones shows except what playlists need. The protocol it speaks is in the
[plugin guide](../../../README_PLUGINS.md), under Playlists.

## Trying it

1. Turn on Enable Plugins at the top of Settings > Plugins.
2. Press Reveal Folder on the Plugins page and copy this `tone-lists` folder into it.
3. Switch Tone Lists on and confirm the card.
4. Open the Playlists panel. Warm Up and High Notes are the service's, and play like
   your own.
5. Rename one, delete one, or make one from the New Playlist window. Pick Add Panel >
   Plugins > Tone Lists to list the tones, and add them to a playlist from their menu or
   by a drag. Each edit rewrites `playlists.json` in the plugin's data folder.
6. Edit `playlists.json` by hand and press Sync Now on the Plugins page. rox reads the
   playlists again and shows what the file holds.

Python 3 has to be on PATH as `python3` or `python`, or as `py` on Windows.

## How it reads a playlist

rox lists the playlists with `source.playlists`, then reads each with `source.sync`, the
playlist's id in place of a collection's. After an edit it sends the whole list of keys
back, built from that read. So a read the plugin can't finish whole answers with an
error, and never with a shorter list, which rox would take as the playlist and write
back:

- a key in the file that the plugin can't list,
- a file that's there and won't parse,
- a playlist that changed between two pages of one read. The cursor names the version
  the read started on, so a later page can tell.

A file that isn't there yet is a service nobody has edited, and lists the two starting
playlists.

## How it takes an edit

A set carries the token of the list rox built it on. The token is a hash of the keys, so
the plugin compares it with the file's list and refuses the set when they differ: someone
edited `playlists.json` since rox last read it, and the set would write over that. rox
then reads the playlist again. A set and a create answer with the new list's token, so rox
needn't read the playlist back to learn it. A rename answers `null`, since a name doesn't
move a token made from the keys.

## Talking to it without rox

The plugin reads one JSON-RPC request per line on stdin and answers on stdout, so a
shell can drive it:

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"hello","params":{"api":1,"config":{},"data_dir":"/tmp/tone-lists","platform":"linux-x86_64"}}' \
  '{"jsonrpc":"2.0","id":2,"method":"source.playlists"}' \
  '{"jsonrpc":"2.0","id":3,"method":"source.sync","params":{"collection":"p1","token":null,"cursor":null}}' \
  | python3 -B -u tone_lists.py
```

`-B` keeps Python from writing `__pycache__` into the folder. rox sets the same thing
for every plugin, since any new file in the folder changes its hash and switches it off.

## Making it yours

- Turn on Developer mode, the terminal button beside the plugin's switch, while you
  work on it. Otherwise every save switches the plugin off until you approve it again.
- Change `id` in `plugin.json` and rename the folder to match.
- Declare only the edits your service takes. `"playlists": {}` shows the playlists to
  play and lets rox change nothing.
- Answer a read with an error whenever you can't list the whole playlist.
- Keep exiting when stdin closes. It's the one signal that reaches a plugin on every OS
  when rox goes away without a shutdown.
- Write only under the `data_dir` that `hello` hands you.
