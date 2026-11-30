# Tones

An example source plugin to copy. It serves six sine tones and four chords, each generated as a WAV the first time it's opened, and uses nothing beyond Python 3's standard library. The protocol is in the [plugin guide](../../../README_PLUGINS.md).

## Trying it

1. Turn on Enable Plugins at the top of Settings > Plugins.
2. Press Reveal Folder on the Plugins page and copy this `tones` folder into it.
3. Switch Tones on and confirm the card.
4. Pick Add Panel > Plugins > Tones. Tones and Chords are collections you can keep in the library.
5. For lyrics, switch Lyrics on under Tones on the Plugins page.

Python 3 has to be on PATH as `python3` or `python`, or as `py` on Windows.

Without rox:

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"hello","params":{"api":1,"config":{},"data_dir":"/tmp/tones","platform":"linux-x86_64"}}' \
  '{"jsonrpc":"2.0","id":2,"method":"source.browse","params":{"node":null,"cursor":null}}' \
  | python3 -B tones.py
```

`-B` keeps Python from writing `__pycache__` into the folder, which would change its hash.

## Making it yours

- Turn on Developer mode, the terminal button beside the plugin's switch, while you work. Otherwise every save switches the plugin off.
- Change `id` in `plugin.json` and rename the folder to match. The id can't change once the plugin has users.
- Keep `key`s stable. A changed key orphans the library row it made.
- List every program the plugin runs in `programs`.
- Keep the thread pool. rox sends reads while a search is still running.
- Keep exiting when stdin closes.
- Write only under the `data_dir` that `hello` gives you.
