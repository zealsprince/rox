# Lyrics Folder

An example provider plugin to copy. It has no tracks of its own: it answers lyrics for any library track from a folder of `.lrc` files, with no network and nothing beyond Python 3's standard library. The protocol is under `provider.lyrics` in the [plugin guide](../../../README_PLUGINS.md).

## Trying it

1. Turn on Enable Plugins at the top of Settings > Plugins.
2. Press Reveal Folder on the Plugins page and copy this `lyrics-folder` folder into it.
3. Switch Lyrics Folder on and confirm the card.
4. Under Lyrics Folder on the Plugins page, set Folder to a folder of `.lrc` files and switch Lyrics on.
5. Play a track with a sheet in the folder. A match by tags can be saved automatically. A match by file name scores lower and is listed under Lyrics Folder in Find Lyrics Online.

Python 3 has to be on PATH as `python3` or `python`, or as `py` on Windows.

It runs sandboxed and reads only the Folder field's folder, asked for with `"sandbox": { "read": ["config:folder"] }` and a field with `"format": "folder"`. Changing the folder restarts the plugin.

## How it matches

A file matches when its artist and title equal the track's, lowercased, with every run of spaces and punctuation as one space. Artist and title come from the file's `[ar:]` and `[ti:]` tags when it has both, and otherwise from its name split at the first ` - `, so `Some Artist - Some Song.lrc` matches with no tags. A tag match sends `confidence` 1.0, and a name match sends none. Subfolders are searched, links out of the folder are skipped, and the plugin writes nothing.

Without rox:

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"hello","params":{"api":1,"config":{"folder":"/home/me/lyrics"},"data_dir":"/tmp/lyrics-folder","platform":"linux-x86_64"}}' \
  '{"jsonrpc":"2.0","id":2,"method":"provider.lyrics","params":{"artist":"Some Artist","title":"Some Song","album":"","duration_secs":null}}' \
  | python3 -B lyrics_folder.py
```

## Making it yours

- Turn on Developer mode, the terminal button beside the plugin's switch, while you work. Otherwise every save switches the plugin off.
- Change `id` in `plugin.json` and rename the folder to match.
- Declare only the provider domains you answer. Each gets its own switch.
- Send `confidence` only when you're sure.
- Answer at most 50 candidates, and null or an empty list for none.
- Keep exiting when stdin closes.
- Read only what the user pointed you at, and write only under `data_dir`.
