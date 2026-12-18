# Plugins

How the plugin host is built: the package or folder a plugin is installed as, the
manifest, the wire rox speaks to it, how its rows enter and leave the library, how its
streams reach the engine, and the switch that approves it. This makes [ADR 30](../02-architecture/decisions/30-adr-plugins.md)
concrete, along with ADR 29's amendments for plugin streams and rows by membership
([ADR 29](../02-architecture/decisions/29-adr-source-contract.md)) and the `.roxp`
package of [ADR 32](../02-architecture/decisions/32-adr-plugin-packages.md), and the sandbox a plugin
runs in under [ADR 39](../02-architecture/decisions/39-adr-plugin-sandbox.md). The numbers behind
the timeouts, the read size and the buffering are in
[research 04](../0R-research/04-plugin-host.md). A plugin author can start from the
example in [`examples/plugins/tones`](../../examples/plugins/tones/).

Version-sensitive: the host speaks plugin API version 1 and nothing else
(`SUPPORTED_API = 1..=1`, `rox-plugins/src/manifest.rs`). The wire is JSON-RPC 2.0,
one object per line. A plugin's bytes are decoded by symphonia 0.6, so its containers and
codecs are the ones the engine reads. Folder hashes are sha2 0.10's SHA-256, the folder
watch is notify-debouncer-full 0.7, and the Windows job object is windows-sys 0.61. A
host list's network namespace needs unprivileged user namespaces, and its port rule
Landlock ABI 4 (Linux 6.7); the proxy is the standard library's blocking sockets on
threads, no new dependency.

## Using a plugin

The README in the Linux and Windows release archives gives a user these same steps, and
the Plugins page links to [README_PLUGINS.md](../../README_PLUGINS.md), the author-facing
guide drawn from this document.

1. Plugins are behind one switch, Enable Plugins at the top of Settings > Plugins
   (`set_plugins_enabled`, `rox/src/settings/window/plugins_page.rs`). The rest of the
   page lists only while it's on. A renderer isn't behind it: it's a `.roxr` in the
   renderers folder, the same format under its own names, and lists on the Renderers
   page with a switch of its own ([the renderers doc](11-renderers.md)).
2. Install on the Plugins page takes one or more `.roxp` files from the file dialog
   (`install_plugins`, `plugins_page.rs`). Each is copied in as
   `plugins/<id>.roxp` and listed with its switch off, and a toast names it or gives
   the reason it was refused. A `.roxr` picked there installs as the renderer it is,
   into the renderers folder. Installing runs nothing and asks nothing. A `.roxp` dropped
   into the plugins folder by hand lists the same way. Reveal Folder creates the plugins
   folder and opens it; rox never creates it on its own.
3. Switch it on. The first time, a card says what the plugin is and asks to confirm.
   Confirming approves exactly the files in that package or folder.
4. If any of its files change, or a new `.roxp` with its id replaces the old one, the
   plugin switches itself off until it's switched on again, and the card shows what
   changed. For a folder, Developer mode approves the change instead when the manifest
   is exactly the one last approved.
5. A plugin source's tracks are browsed and searched in the External Sources panel:
   Add Panel > Plugins > the plugin opens one on its source, and the bare panel is in
   the Catalogue group while plugins can run (`live` in `rox/src/panel_catalog.rs`).
   Keep in the library on a collection syncs it into the library, and Add to Library
   adds a single track. Playing, queueing or adding a track to a playlist plays it
   without adding it.
7. A plugin's row on the Plugins page has two controls. Remove, the X, drops its
   tracks, synced collections, settings and approval, which switches it off, and leaves
   it installed. Uninstall, the trash can, does the same and moves its `.roxp` or its
   folder to the system trash ([Removing and uninstalling](#removing-and-uninstalling)).
   The plugin's data folder stays either way.

The Plugins page links to that guide at the running build's release tag
(`GUIDE_URL`, `rox/src/settings/window/plugins_page.rs`).

## The plugins folder

```
<data>/plugins/<id>.roxp            an installed package
<data>/plugins/<id>/                a plugin as a folder, for its author
    plugin.json
    <entry and anything else it ships>
<data>/renderers/                   the renderers, as .roxr files and folders
<data>/plugin-cache/<kind folder>/<id>/<hash16>/  a package unpacked, rebuilt from both folders
<data>/plugin-data/<id>/            where the plugin writes, created on its first start
```

`<data>` is rox's data directory, `rox-data` beside the executable in portable mode
(`package_dir`, `plugin_data_dir` and `plugin_cache_dir`,
`rox-core/src/settings.rs`). The extension, the manifest's name and the folder are each
kind's own, defined once (`Kind`, `rox-package/src/kind.rs`). The plugin is told its data directory in `hello`
and should write nothing anywhere else inside rox's data. A write into its own folder
would change its hash and switch it off. The cache is outside the plugins folder, so
unpacking into it doesn't wake the watch.

A scan reads every subfolder of both folders, then every package in path order, parses
the manifest, hashes the plugin and checks the programs it lists (`scan`,
`rox-plugins/src/loader.rs`). A renderer in the plugins folder, or a plugin in the
renderers folder, is refused with a line saying where it goes and lists on its own
kind's page ([the renderers doc](11-renderers.md#the-package) has the lines). It runs nothing. A plugin that can't load still
comes back with its reason, which the page shows under "This plugin can't run". A
stray file beside them is skipped. A folder whose manifest `id` isn't the folder's name
is refused (`load`, `loader.rs`), because rows are filed under the id and the host
finds the plugin by it. A package's copy is named for its hash, so it's held to the id
its archive's manifest gave instead.

A package is read without unpacking first (`peek`, `rox-plugins/src/package.rs`):
the manifest its extension names at the archive's root, held to the same rules as a
folder's, and the archive's hash. A `.roxp` holding a renderer, or a `.roxr` holding a
plugin, is refused before its manifest is checked. The peek is remembered per path, length and modified time, so a rescan
rehashes only the packages that moved. A zip whose only manifest is one folder down is
refused with an error naming that folder, the shape a file manager's "compress folder"
gives. Then it's unpacked into `plugin-cache/<plugins or renderers>/<id>/<first 16 hex of the
hash>/` (`copies_of`) and
loaded from there like a folder (`unpack`, `package.rs`). A copy that already
hashes to the archive's hash is reused. Anything else in its place is removed and the
archive unpacked again. The fresh copy is hashed once more and refused on a mismatch,
so the copy that runs is the copy that was approved. After the scan, copies
under any other hash and ids with no package behind them are swept (`sweep`,
`loader.rs`). A copy that won't delete, as on Windows while a native plugin runs
from it, is left for the next scan.

An id is unique within its kind, so a plugin and a renderer may share one, each with its
own record and approval. Within a kind, one id lists one package: a folder holds its id
ahead of any package, and among packages the file that sorts first holds it. A package refused for an id already held still
lists, failed, with an error naming the file or folder that holds it
(`scan`, `loader.rs`). The scan sorts by id, then kind, with the holder first. The page keys a
refused row on the kind, the id and its place among that id's rows, so the two draw as separate
rows (`plugin_row`, `rox/src/settings/window/plugins_page.rs`). A `.roxp` that's a
symlink lists as failed (`scan`, `loader.rs`). Install refuses a package whose id a
folder or another package of its kind already holds, and copies through a
temporary name with no package's extension, so a scan mid-copy passes over it (`install_into`,
`rox-services/src/plugins.rs`). It leaves the record and the approval alone, so
an update to a switched-on plugin shows as Changed through `apply`.

Pack, beside Developer mode on a switched-on folder's row, writes the folder to a
`.roxp` the author names (`pack_plugin`, `plugins_page.rs`, then `pack`,
`rox-services/src/plugins.rs`). It takes only a folder that loads, refuses a file name
without its kind's extension and an archive path inside that folder, and hashes the finished archive against the folder's
hash, deleting it on a mismatch (`pack`, `package.rs`). Pack and Install's hashing
run off the UI thread. Install's copy runs on it, because `install` takes the `App`.

The limits a package is held to are `LIMITS` (`package.rs`): 20,000 entries and
1 GiB unpacked. Every archive rule beneath that (names, links, duplicates, sizes) is
`rox-package`'s. The executable bit is kept from the unix mode an entry stores, masked to
`0o755`. An entry with no stored mode unpacks as `0o644`.

Both folders are scanned at launch whether plugins are on or off, and a renderer lists
either way. The watch follows both folders while plugins are on, or any renderer is
installed, or the Renderers page is open, which rescans once as it starts it (`watch` and
`watch_folder`, `rox-services/src/plugins.rs`). Once started it runs until rox quits. A
scan starts nothing, and only the hosts `apply` builds, which need the switch on, run a
plugin. The watch follows its parent until the folder exists
(`Watch`, `loader.rs`). A dropped or replaced `.roxp` raises an event like a
folder edit. Events are hints to scan again, 500 ms debounced; a scan that finds what
the last one found changes nothing (`rescan`, `rox-services/src/plugins.rs`).
macOS reports event paths with symlinks resolved, so the watch matches both spellings
of the folder.

### Removing and uninstalling

Remove keeps a plugin's files and takes everything rox holds for it: the record and
the approval in one write (`forget_plugin`, `rox-core/src/settings.rs`), its home under
`plugin-home/<id>`, and its rows through `remove_source` (`remove`,
`rox-services/src/plugins.rs`). The plugin stays listed, switched off, and switching it
on again shows the enable card as a new install does. A package that stays installed
keeps its Add-ons record, so its updates still show. A Missing
plugin, whose folder is already gone, has only this control, and it clears the
Add-ons record too.

Uninstall stops the plugin first, the way its switch does, then moves its `.roxp` or
its folder to the system trash, never straight to deletion, so an author who trashes a
folder they were writing can get it back (`uninstall`). Only then does it run Remove,
delete rox's unpacked copies and clear its Add-ons record, so Add-ons offers
Install again (`forget`, `rox/src/addons.rs`). The data folder stays, and the
confirmation names its path when the plugin saved anything there. When the move fails,
because there's no trash on the platform or the volume or the OS refuses it, nothing
else runs: the plugin stays switched off with its record and approval, and its row
says the files couldn't be moved, with the OS's reason (`to_trash`,
`rox/src/settings/window/plugins_page.rs`).

Uninstall moves only an entry directly in the plugins or renderers folder. The entry's
parent is resolved and has to be one of those two folders, and the entry itself isn't,
so a linked folder goes to the trash as the link and what it points at stays
(`inside_package_dirs`, `rox-services/src/plugins.rs`). A row refused for an id another
folder or package holds has neither control. The control socket has no verb for
either.

## The plugin hash

The hash is the plugin's identity for trust: SHA-256 over every file under the folder,
each fed as `<relative path>\0<length as u64 little-endian><bytes>`, in byte order of the
relative paths, with `/` as the separator on every OS (`folder_hash`,
`rox-plugins/src/hash.rs`). `.DS_Store`, `Thumbs.db` and `desktop.ini` are skipped,
since the OS writes them and nothing runs them. `__pycache__` is not skipped: Python
would run a planted `.pyc`.

A package's hash is the same digest over its entries (`archive_hash`, `hash.rs`),
so a folder and the `.roxp` packed from it hash the same and share one approval. A
renamed file is a new hash, the manifest included. One
predicate picks what's hashed and what's unpacked (`hashed`, `hash.rs`): an
entry the hash leaves out never reaches the folder the plugin runs from. Names under
`_rox/` are reserved. An archive's are left out of the hash and never unpacked, and a
folder holding a top-level `_rox/` fails to load (`reserved_error`, `loader.rs`),
since plugin code could read files there that no hash covers.

A symlink anywhere inside refuses the plugin (`walk`, `hash.rs`), and so does a plugin
folder that is itself a symlink (`scan`, `loader.rs`). Following one would let an approved
hash stand for bytes outside the folder. A file name that isn't UTF-8 is refused too,
since it can't hash the same on every OS.

The host sets `PYTHONDONTWRITEBYTECODE=1` for every plugin
(`prepare`, `rox-plugins/src/env.rs`), so a Python plugin's first import doesn't write
`__pycache__/` into its own folder and change its own hash.

## The manifest

`plugin.json`, at most 256 KiB (`MAX_BYTES`, `rox-plugins/src/manifest.rs`). The tones example's:

```json
{
  "id": "tones",
  "name": "Tones",
  "version": "1.0.0",
  "api": 1,
  "entry": {
    "script": { "path": "tones.py", "interpreter": "python3" }
  },
  "meta": {
    "author": "rox",
    "description": "An example source plugin. ...",
    "website": "https://github.com/zealsprince/rox",
    "license": "AGPL-3.0-only"
  },
  "capabilities": {
    "source": { "label": "Tones", "scrobble": false }
  },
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
| `id` | `^[a-z0-9][a-z0-9-]{1,63}$` (`valid_id`, `manifest.rs`). Its rows are filed under `plugin:<id>` for good, so it never changes. |
| `name`, `version` | Shown on the Plugins page and the enable card. |
| `api` | The plugin API version it targets. Must be in `SUPPORTED_API`. |
| `entry` | Exactly one of `script` or `native`. |
| `meta` | `author`, `description`, `website`, `license`, `version`, all optional. The card shows the author and description. |
| `capabilities.source` | `label` names the source in rox. `scrobble` defaults to false. `lyrics` says it answers `source.lyrics`, which rox asks only once the user switches Lyrics on for it. `favourites` names the actions a heart runs; see [Favourites](#favourites). `ratings` says the service holds its tracks' ratings; see [Ratings](#ratings). `plays` says it's told what rox plays; see [Plays](#plays). |
| `capabilities.providers` | `lyrics`, `metadata` and `artist`, each false by default, say the plugin answers `provider.lyrics`, `provider.metadata` or `provider.artist` for any track in the library. Each waits on its own switch on the Plugins page. See [`provider.lyrics`](#providerlyrics). |
| `capabilities.panels` | Extra presets of core panel kinds, listed under the plugin in Add Panel. See [Panels](#panels). |
| `capabilities.sandbox` | Runs the plugin in the sandbox, with `network` and `read` asks past it (`Access`, `rox-plugins/src/sandbox.rs`). See [The sandbox](#the-sandbox). |
| `capabilities.unconfined` | Runs it with the user's permissions, and the card says so. Never beside `sandbox`. |
| `programs` | Programs the plugin runs, by name. The page reports each as found on PATH or missing. Outside the sandbox rox enforces nothing with it. A sandboxed plugin's listed programs are granted their installs, and nothing else outside the system's folders runs. |
| `config_schema` | JSON Schema for the plugin's settings. |
| `translations` | Its settings' and actions' text in other languages. See [Translations](#translations). |

A native entry names a binary per platform, keyed `<os>-<arch>` from Rust's own names
(`linux`, `windows`, `macos`; `x86_64`, `aarch64`):

```json
"entry": {
  "native": {
    "linux-x86_64": "bin/tones",
    "windows-x86_64": "bin/tones.exe",
    "macos-aarch64": "bin/tones-macos"
  }
}
```

A script entry runs `<interpreter> <args> <path>`. `python3` tries the `py -3` launcher first
on Windows, then `python3`, then `python`; `node` tries `node`; any other name is looked
up on PATH as written, with Windows' executable extensions tried before the bare name
(`aliases` and `on_path`, `manifest.rs`). rox doesn't start the program through `py`:
it runs `py -3 -c` to print `sys.executable`, takes the answer only as an absolute path
to a file outside the plugin's folder, probes that Python with `--version`, and starts
it directly. A launcher that names nothing usable is passed over for the next name
(`usable` and `launched_python`, `manifest.rs`). The launcher runs Python as its own
child process, and the Python rox probed is the one it starts. The entry path is resolved
inside the plugin folder and has to be a plain relative path to a file that exists
(`inside`, `manifest.rs`).

`args` is an optional list of strings, passed to the interpreter in order between any
of rox's own alias arguments (`py -3`'s `-3`) and the entry path, as separate arguments
with no shell in between:

```json
"entry": {
  "script": { "path": "draw.js", "interpreter": "deno", "args": ["run", "--allow-read=.", "--deny-net"] }
}
```

The process starts in the package's folder, so a relative path in an argument resolves
there. The arguments are part of what's approved, so they're shown whole and never
cut. A manifest is refused with more than 32 of them, with one past 256 characters, or
with one holding a control character or one of the characters that could make text pass
for other text (`check_args` and `misleads`, `manifest.rs`). The card shows the whole
line under Programs it uses, as "Starts it as" with `<interpreter> <args> <path>` below
it, and only when there are arguments (`start_row`, `rox/src/enable_card.rs`).
`rox --check` reports them as `entry.script.args`. They live in the manifest, so a
changed list changes the folder hash and asks for approval again, and the card's change
list names it as a changed entry (`changes`, `rox-services/src/plugins.rs`).

The Plugins page draws `config_schema.properties` as rows: `string`, `string` with
`"format": "password"` (a masked field), `number`, `integer`, `boolean`, and any property
with an `enum` (`field`, `rox/src/settings/window/plugins_page.rs`). A property's
`title` labels the row and its `description` shows under it. Anything else shows as raw
JSON. Values are stored in the plugin's record in `accounts.json`, in plaintext like the
rest of that file, and a change restarts the plugin with the new config when the edit
ends.

What refuses a manifest, with the reason the page shows:

- It isn't valid JSON, is bigger than 256 KiB, or isn't a plain file.
- An unknown top-level key, or an unknown key inside `entry` or `entry.script`: those
  are strict (`deny_unknown_fields`). Keys inside `meta` and `capabilities` that the host
  doesn't know are ignored, so a field added there later is additive. A new top-level key
  moves `api`.
- An `id` that doesn't match the pattern, or an `api` outside `SUPPORTED_API`
  (`parse`, `manifest.rs`).
- `entry` naming both kinds or neither.
- No native build for this platform ("no build for macos-x86_64"), an interpreter not on
  PATH ("interpreter python3 not found"), an entry path that leaves the folder, or an
  entry file that's missing (`entry_with`, `manifest.rs`).
- A declared panel with no name or a repeated one, no `panel_name`, any children, `info`
  that isn't `{ "panel": { ... } }`, or a `source browser` naming any source but
  `plugin:<id>` (`check_panels`, `manifest.rs`).
- `capabilities.sandbox` beside `capabilities.unconfined`, or either in a renderer's
  manifest, whose asks go under `capabilities.renderer` (`check_confinement`,
  `manifest.rs`).
- A plugin with neither `capabilities.source` nor a true flag under
  `capabilities.providers` loads but gets no host, since those are the capabilities that
  run anything (`apply`, `rox-services/src/plugins.rs`). One with providers only runs,
  but it has no rows, no section under Add Panel's Plugins and no place in the External
  Sources panel's picker: `running_plugins` and `live_sources` skip a host whose manifest
  has no source.

## Screenshots

A package can carry pictures of itself, listed under `meta.previews`. Each names a file
under `previews/` in the folder, with an optional caption and the theme it was taken in:

```json
"meta": {
  "previews": [
    { "file": "previews/dark.png", "caption": "The bars on a dark theme", "theme": "dark" },
    { "file": "previews/light.png", "theme": "light" }
  ]
}
```

The shape and its rules are `rox_package::preview`, the same for a plugin, a renderer, a
workspace, an object and an Add-ons record. A picture is PNG, JPEG or WebP, at most 2 MiB
and at most 3840 by 2160 pixels, and a card shows six. `theme` is `light` or `dark`;
anything else counts as either, and where rox has room for one picture it shows the
first taken in its own theme, then the first with none, then the first. `meta` ignores
keys it doesn't know, so a host from before previews loads the package unchanged, and
the list reads leniently: an entry that doesn't parse costs only itself.

The files are part of the folder, so the folder hash covers them like any other file.
Changing a screenshot is a new hash and takes the re-approval path, and Developer mode
treats a changed `previews` list as a manifest change. A preview is the package's own
claim about itself, and keeping it under the hash means a picture swapped into the folder
after approval can't be the one shown at the next card.

Pack (`package::pack`) checks every declared picture and refuses the package with the
reason: more than six, a name outside `previews/`, a file over 2 MiB or past the pixel
cap, a picture whose content doesn't match its extension, a caption past 120 characters.
It answers each picture's size, which `plugins.pack` and the Pack toast report. A reader
is lenient where the packer isn't, since a package from elsewhere can skip the packer: a
picture that fails a rule at read time is skipped with one line in the log, and the
rest show.

Reading goes through `rox/src/previews.rs`. A picture is read from the folder, or from
the unpacked copy rox runs, never through a link, and decoded on the background executor
by the `image` crate, the decoder rox already runs on cover art from arbitrary music
files. The header is read first and a picture past the pixel cap is refused before its
body is decoded, and the decoder is held to the same sides and an allocation ceiling in
case the header lied (`preview::decode`). Thumbnails are decoded at 320 pixels and kept in
one cache of 48 across every window, dropped from the atlases least recently used. The
viewer holds only the picture in front of it.

Where they show:

| Place | What it draws |
|---|---|
| A Plugins or Renderers row | The picture that suits the theme, 56 by 35, beside the name, with a count of the others, "+2", as a badge in its bottom right corner when there are others. A click on the picture opens the viewer on it, and one on the badge opens it on the next |
| The enable card, and a workspace's or an object's apply card | The pictures in one row at the top of the author's panel, under its "From the author" label and above the description. They share the row's width edge to edge with even gaps, each in the strip's 8 by 5 shape, no narrower than 88 and no wider than 256. A lone picture sits beside the description instead, at 112 by 70. When they don't all fit at 88, the last place in the row is a tile of the same size counting the rest, "+3", which opens the viewer on the first of them (`strip_layout`). Each picture's tooltip names whose screenshots they are, and a click on one opens the viewer on it |
| The viewer | A window of rox's own: its header names whose pictures they are, with the count, the caption under the picture, Previous, Next and Close. Left and Right step through, Escape closes |
| Add-ons | The record's pictures, the one for the theme large with its caption, the rest small, under the same label. A click opens the viewer |

A picture is only ever drawn inside a frame of its own at a fixed or bounded size, never over rox's
words and never in the card's banner, and clicking one only ever opens the viewer.

An Add-ons record's `previews` takes the same entries, with `file` a plain path on the
origin. A bare path string still reads, as a picture with no caption or theme. Its
pictures are fetched only while the Add-ons window is open, through the client's capped
and cached fetch, and decoded under the same rules.

## Translations

A manifest can carry its descriptive text in other languages under a top-level
`translations`, one object per language tag. `plugin.json` and `renderer.json` take the
same key, and each kind fills in its own parts. The tones example's German:

```json
"translations": {
  "de": {
    "config": {
      "volume": { "title": "Lautstärke", "description": "Spitzenpegel jedes Tons, ..." }
    },
    "actions": {
      "export": {
        "label": "Als WAV exportieren",
        "params": { "seconds": { "title": "Länge", "description": "..." } }
      }
    }
  }
}
```

| Part | Kind | What it translates |
|---|---|---|
| `config.<key>` | plugin | `title` and `description` of the `config_schema` property `<key>` |
| `actions.<id>.label` | plugin | The label of the action `<id>` in menus, its form's title and its toasts |
| `actions.<id>.params.<key>` | plugin | `title` and `description` of that action's `params` property `<key>` |
| `settings.<key>.title` | renderer | The title of the setting `<key>` ([the renderers doc](11-renderers.md#settings)) |
| `settings.<key>.choices.<value>` | renderer | The label of that setting's choice `<value>` |

A language with no `translations` reads as it always did, and a string a language leaves
out shows as written. A tag is a language of two or three letters, then any subtags of
one to eight letters or digits, joined by hyphens and 35 characters at most (`valid_tag`,
`rox-plugins/src/translations.rs`). Tags match in any case.

`spread` (`translations.rs`) reads the key after the manifest's own checks pass and puts
each translation beside the string it replaces: `Translated` on an action
(`ActionDecl::labels`, `ActionDecl::fields`), a setting (`RendererSetting::titles`) and a
choice (`SettingChoice::labels`), and `Manifest::translated` for config fields and the
list of languages. It never refuses the manifest. A translation is left out, and its
reason added to `translated.left_out`, when it:

- breaks the rule its plain string is held to: a setting's title or a choice's label
  that's blank, over 48 characters or holds a control or bidi character
  (`renderer_settings::plain`), or an action's label that's blank;
- names a setting, choice, action, config field or param the manifest doesn't declare;
- names a part rox doesn't translate, `name` or `label` among them, or the other kind's;
- sits under a tag that isn't one, or one the manifest already named in another case;
- isn't text, or an object where one belongs;
- translates a config field that `sandbox.read` names as `config:<key>`.

What's kept is then cleaned as its plain string is (`shown::manifest`,
`rox-plugins/src/shown.rs`): an action's label and a field's title to 64 characters, a
field's description to 1000 on one line, with control characters, bidi marks and
zero-width characters dropped. A translation that cleans to nothing is dropped and the
plain string shows. The Plugins and Renderers rows show `left_out` under "Some of its
translations were left out", one reason a line, and the package runs as it would
without them.

rox picks per string at draw time (`Translated::shown`): the tag `rox_i18n::locale()`
answers, then its language alone, so `pt` serves `pt-BR` and `zh` serves `zh-Hans`, then
the plain string. rox's own fallback to its source language isn't followed, since the
plain strings are the package's source. A `pt-BR` translation never serves `pt`, and
`zh-Hant` never serves `zh-Hans`. Nothing is cached by language, so a language switch
rewords the Plugins page, an action's menu and a renderer's setting rows the next time
they draw, and no package restarts.

Identity is never translated: the id, the name, the version, the author, the licence,
the website, the description, a source's label and icon, a declared panel's name, a
renderer's label, a wanted signal's name and a preview's caption. Neither is a config
field that names a folder the user picks, since the enable card and the Plugins page
name that folder by the field's title. The card reads the plain strings everywhere,
action labels included, so a translation can't change what it says a package is or
asks for. The control socket and MCP list actions with their plain labels too
(`actions`, `rox-services/src/plugin_actions.rs`), since a script matches on them; menus
use `shown_actions`.

`rox --check` refuses a package with anything in `left_out`, with the reasons joined, so
Add-ons never lists one. A package that passes reports `languages`, the tags it
carries, and `strings`: every string rox translates, as `{ "at", "plain",
"translations" }` with `at` the path above, `plain` the string as rox shows it and
`translations` an object of tag to text, after cleaning. A string with no translations
is listed with an empty object. A picked folder's field isn't listed.

`translations` is part of the manifest, so the folder hash covers it. An approved
package whose translations change has a new hash and goes down the re-approval path
like any other manifest change: it switches off, and its card's reason reads that the
manifest changed, though not in anything it asks for (`Since::Manifest`,
`rox-services/src/plugins.rs`). Developer mode treats it as a manifest change and
switches the package off too.

## The wire

Newline-delimited JSON-RPC 2.0 over the plugin's stdin (rox to plugin) and stdout
(plugin to rox). One object per line, UTF-8, each line at most 1 MiB. stderr is free
text: every line goes to rox's log as `plugin <id>: <line>`, cut at 4 KiB
(`drain_stderr`, `rox-plugins/src/process.rs`). The plugin calls rox only to list and
open files in the folders its card names ([Files through rox](#files-through-rox)).

Every request has an `id`, and the answer echoes it with either `result` or
`error: {code, message}`. rox may have many requests in flight, and a plugin may answer
them in any order. A plugin that answers one at a time is legal but stalls its own
playback behind its own searches, so the example runs everything but `shutdown` on a
thread pool. `jsonrpc` is optional on answers and has to be `"2.0"` when present.
`"result": null` is a real answer, told apart from a missing `result`
(`Response`, `rox-plugins/src/wire.rs`). An error's message is shown to the user
where the call was theirs (a browse, a sync) and logged otherwise.

Nothing is sent before `hello` answers. Every answer is parsed into a typed shape that
refuses unknown fields, and a line that doesn't parse or answers an id rox never sent
is logged and dropped (`parse_line`, `wire.rs`). A line with a `method` is a request
from the plugin (`Inbound::Call`), answered with the plugin's own id.

### `hello`

```json
> {"jsonrpc":"2.0","id":1,"method":"hello","params":{"api":1,"config":{"volume":30},"data_dir":"/home/me/.local/share/rox/plugin-data/tones","platform":"linux-x86_64","locale":"en-CA","features":["notice"]}}
< {"jsonrpc":"2.0","id":1,"result":{"name":"Tones","version":"1.0.0","api":1}}
```

`config` is the plugin's settings as the Plugins page stored them, `{}` or `null` when
there are none. The answer's `api` has to be in `SUPPORTED_API`, or rox hangs up
(`start`, `rox-plugins/src/host.rs`). `features` is `wire::FEATURES`, the
optional parts of API 1 this host reads, with `files` added for a plugin whose card
names folders (`Host::start`). A plugin uses one only when it's listed, since
an older host refuses a result that carries it. `locale` is `rox_i18n::locale()`, taken
when `reconcile` (`rox-services/src/plugins.rs`) makes the host and left out when empty.
A language switch doesn't restart a running plugin, since that would cut off a track it's
playing; the new locale reaches it on its next start.

### `source.browse`

`node: null` asks for the roots.

```json
> {"jsonrpc":"2.0","id":2,"method":"source.browse","params":{"node":null,"cursor":null}}
< {"jsonrpc":"2.0","id":2,"result":{"entries":[{"node":{"id":"tones","title":"Tones","subtitle":"6 sine tones","collection":true}},{"node":{"id":"chords","title":"Chords","subtitle":"4 triads","collection":true}}],"cursor":null}}
```

An entry is `{"node": {id, title, subtitle, collection}}` or `{"track": Track}`. Node
ids are non-empty. `collection: true` marks a node the user can keep in the library. A
non-null `cursor` means there's another page, fetched by sending that cursor back:

```json
> {"jsonrpc":"2.0","id":3,"method":"source.browse","params":{"node":"tones","cursor":null}}
< {"jsonrpc":"2.0","id":3,"result":{"entries":[{"track":{"key":"tone:A3","title":"A3, 220 Hz","artist":"rox","album_artist":"rox","album":"Tones","genre":"Test Tone","year":0,"disc_no":1,"track_no":1,"duration_ms":10000,"codec":"PCM","bitrate_kbps":705,"live":false}}, ...],"cursor":"4"}}
```

A Track has `key`, `title`, `artist`, `album_artist`, `album`, `genre`, `year`,
`disc_no`, `track_no`, `duration_ms`, `codec`, `bitrate_kbps` and `live`. None is ever
null: unknown text is `""` and an unknown number is `0`. A missing field reads as empty
rather than refusing the track (`Track`, `wire.rs`). `key` is opaque to rox,
non-empty, and has to stay the same across sessions and plugin versions, because it
becomes the row's path. A plugin that changes its key scheme orphans every row it made.

With `go-to` listed, a track may also carry `go_to`: the nodes its album and artists
open, each checked like a browse node (`GoTo`, `wire.rs`). It's boxed, since most tracks
leave it out and the entry enum would otherwise carry its size on every row. `page` in
`rox-services/src/plugins.rs` copies it into `Page::go_to`, keyed by track key. The
source browser merges each page's map into its listing and builds Go to from it
(`go_to_submenu`, `rox-panels/src/source_browser.rs`). Keyed rather than lined up with
the entries, it survives a sort and a dropped row without upkeep.

A row keeps its Go to too (ADR 30, amended 2026-10-02). `track` serializes rox's own
`GoTo` onto the `PluginTrack`, so every library write (a sync, a pick, an add) passes
it to `members::upsert`, which stores it in `source_go_to` beside the row. A write
without one leaves the stored one alone. Every path that deletes plugin rows sweeps
`source_go_to` after itself (`drop_stale_go_to`, `rox-library/src/members.rs`), since a
trigger on `tracks` wouldn't survive a migration that rebuilds that table. The library
view reads it back for its rows (`library_go_to`). The `plugin-go-to` migration also
lists every kept collection in `source_resync`, and `sync_collection` sends no token for
those once, so collections kept before rows stored Go to fill it in.

With `flags` listed, a track or node may carry `flags`: a short list of names for what
the row is right now, like `favourite`. An action's `when` reads them (below). A missing
`flags` means the plugin doesn't know, and `[]` means none. `page` collects them into
`Page::flags` by track key or node id, the ids an action's items carry. Sync ignores
them, since they go stale. `listing` notes every page's flags, and actions report the
ones they changed, into one per-source map (`note`, `report` and `known_flags`,
`rox-services/src/plugin_actions.rs`). A library row's menu reads it, so a track keeps
the newest flags the session saw for it. `refresh_flags` (`rox-services/src/plugins.rs`)
asks `source.flags` for every row the source has (`members::keys`), 500 at a time, at
the end of `sync_now`, which runs once per plugin at launch, and after a newly kept
collection syncs. It asks only a plugin with a `when` on some action or a `favourites`
declaration (`asks_flags_of`). Playing a track can change
its row too, like a copy the plugin keeps as it plays, so the engine's `Reader` asks for
that one track's flags when a read reaches its last byte and again ten seconds after the
stream closes, and reports the answer so an open listing merges it.

The shared track menu (`track_actions_with`, `rox-panel-api/src/panel.rs`) offers Go to
from `plugins::stored_go_to`. Picking an entry goes up through `openers::go_to_source` to
`source_browser::go_to_source`, which opens the node in the browser whose menu opened
last when it shows that plugin (`MenuOrigin`), else the first browser on it in
`TabHosts::groups`, else a new browser in the largest tab group on screen
(`Workspace::add_center`). When the listing has Go
to for the row, the browser builds its own, which skips the node shown, and passes it as
`Extras::go_to`, which stands in for the kept one. A listing that shows rows
already in the library stores their Go to too (`keep_listed_go_to`, then
`members::keep_go_to`), writing only what moved, so rows from before Go to was kept
pick it up wherever they're listed.

A plugin row's own items are one section of the shared menu, set apart by separators:
Open in Browser and Copy Link, the plugin's actions, then what holds the row in the
library, Remove from Library and Stop Keeping. A surface adds its own to the end of the
section through `Extras::plugin`, like the browser's Add to Library for a row that was
only played. `plugin_actions::offer` draws no separators, so the browser's node and
source menus bracket it the same way.

### `source.search`

```json
> {"jsonrpc":"2.0","id":4,"method":"source.search","params":{"query":"minor","cursor":null}}
< {"jsonrpc":"2.0","id":4,"result":{"entries":[{"track":{"key":"chord:A minor","title":"A minor", ...}}],"cursor":null}}
```

Same page shape as browse, so a search can return nodes as well as tracks.

What the user types can carry criteria: `artist:`, `title:` and `album:` terms, and
`"quoted phrases"`, with `title:"two words"` quoting a term that has a space
(`Criteria::parse`, `rox-services/src/plugin_criteria.rs`). `query` is every word typed
with the syntax taken off, so a plugin that knows nothing of criteria still searches its
service for all of it. When there are any, `params.criteria` carries them as typed, each
key present only when used:

```json
> {"jsonrpc":"2.0","id":4,"method":"source.search","params":{"query":"Dubmood ma version","cursor":null,"criteria":{"phrases":["Dubmood"],"title":["ma version"]}}}
```

rox holds every result to them itself, so a plugin can ignore the key. A track meets an
`artist` term in its artist or album artist, `title` in its title, `album` in its album,
and a phrase in any of the four, compared folded the way library search is. A node meets
what its kind names (an artist node's title for `artist`, an album node's title for
`album` and subtitle for `artist`) and a phrase in its title or subtitle; any other
field fails it. A heading whose rows all drop out goes with them. Bare words filter
nothing, so a plain search lists what the plugin sent. A page the criteria empty out
would read as the end, so rox asks for the next one, up to `CRITERIA_PAGES` (4) pages
in all, and hands back the last cursor (`search`, `rox-services/src/plugins.rs`).

History also searches to play a song it knows only by name, sending `"{artist} {title}"`
to the source the user chose (`find_track`, `rox-services/src/plugins.rs`), as plain
text with no criteria, since a title can hold quotes and colons. It reads
the first page's tracks and takes the first one that's the same song by the rules the
Last.fm import matches with (`names::Index`): names folded, and a bracketed qualifier
only matching when it settles on a single title. When no result is that song, nothing
plays. The top result is never taken blind, since a cover or a karaoke take would play
as the user's song. The track found is picked into the library like a played search
result, not saved.

The player runs the same search for the Unknown rows a play brings with it. A playlist
or a History run queues each one as a placeholder entry (`Locator::Placeholder`,
`queue_keys_for` in `rox-services/src/catalog.rs`), and the engine steps over a
placeholder with no refusal and no stream state. `follow` in
`rox-services/src/unknown_resolver.rs` watches the player beside the pre-open. When a
placeholder is the next entry after the one the engine opened, it searches as soon as
that track starts, since a search and a pick take longer than an open. A hit still ahead
of the decode cursor goes in after the placeholder and the placeholder comes out
(`land_placeholder`, `rox-services/src/player.rs`). A miss, a hit that lands after the
engine reached it, and a placeholder behind the cursor only come out. A Next onto one
holds until its search lands, with the transport showing it as opening, and a second
Next passes it. The plugin is the session's (`set_unknown_source`, set by the panel the
play started in to the plugin its double click would search), else the Plugins page's
default (`Settings::unknown_plugin`, which a Play From pick also sets), else the only one
running. With several running and none picked, the placeholder comes out unsearched.
A double click on an Unknown row in that state opens the Play From list at the pointer
instead (`unknown_play::Picker`). The
Unknown row is handed to the found track (`unknown::adopt`) once that track is audible.

### Views, fields and sort

Three parts of a page are read from a place's first page only, each behind its feature.

With `views` listed, a first page may offer `views`, up to `MAX_VIEWS` (12), each an `id`
and a `label`, and name the one it is under `view`, which has to be one of them
(`Page::check`, `wire.rs`). `page` copies both into the services `Page`. rox sends
`params.view` only for a place that offered views (`with_view`,
`rox-services/src/plugins.rs`), and every later page of the place carries the same one.

With `fields` listed, a page may declare up to `MAX_FIELDS` (4) columns, each an `id`, a
`label` and a `kind` (`count`, `percent`, `date` or `text`). Tracks and nodes carry their
values under `values` by field id, each a number or a string, and a value for a field the
page didn't declare fails the page. `page` lines the values up with the entries in
`Page::values`. The source browser draws a column per field, and a heading or the panel's
order button sorts the rows by it (`ordering::finished`,
`rox-panels/src/source_browser/ordering.rs`). Where the service applies none of the order
it first reads the rest of the place, up to `SORT_CAP` (1,000) rows.

With `sort` listed, a first page may say what the service can order the place by:
`sorts`, a list of key names, and `"sorts": true` on a field. The names are `SortName`'s:
`album_artist`, `artist`, `title`, `album`, `year`, `added`, `last_played`, `plays`,
`rating`, `duration` and `track_number`, the last meaning disc, then track number, a
track with no number last whichever way it runs. A page naming more than `MAX_SORT_NAMES` (32) fails. A name this
host doesn't know drops out when the page is read (`Sortable::of`,
`rox-services/src/plugins/sorting.rs`), so a plugin can offer keys a later host reads, and
so does a name given twice. File name isn't one of them, since a plugin's tracks have no
file.

```json
< {"jsonrpc":"2.0","id":4,"result":{"entries":[ ... ],"cursor":"50","sorts":["plays","year"],"fields":[{"id":"popularity","label":"Popularity","kind":"percent","sorts":true}]}}
> {"jsonrpc":"2.0","id":5,"method":"source.browse","params":{"node":"liked","cursor":null,"sort":[{"key":"plays","descending":true},{"field":"popularity","descending":true}]}}
< {"jsonrpc":"2.0","id":5,"result":{"entries":[ ... ],"cursor":"50","sorts":["plays","year"],"sorted":[{"key":"plays","descending":true}]}}
```

`params.sort` is an order of up to `MAX_SORT` (8) levels, each `{"key", "descending"}` or
`{"field", "descending"}` (`SortLevel`, `wire.rs`). Every later page of the place carries
the same `sort`. rox never sends one blind. `browse` and `search` look up what the place's
first page said (`sorting::declared`) and send the run of levels from the start of the
order the place can take (`Sortable::sendable`). A level after one it can't take stays out,
since sent alone it would lead. A place rox hasn't read a first page of gets no `sort`,
and neither does one whose first page offered nothing, so a plugin that never offers
sorting sees the same params it always did. Places are remembered by source, node or
typed search, and view, the newest 64 across every plugin, and a plugin's are forgotten
when `reconcile` stops or restarts it (`sorting::forget`).

The answer's `sorted` echoes the levels the service applied. It has to be what was sent or
the start of it (`wire::Page::applied`): a service that can only order by the first of two
levels echoes that one. An echo that isn't the start of what was sent, or that answers a
page sent no `sort`, is logged and read as nothing applied, so the page still lists and
rox orders every level itself. No echo is nothing applied too. `settle_sort` puts both on
the services `Page`: `sortable`, what the place's first page offered, and `sorted`.

A search is a place too, keyed by what was typed. The pages the criteria walk past
(`CRITERIA_PAGES`) carry the same `sort`, and what the place offers and what it applied
come from the first answer. `search_text`, History's search for a song by name, and
`list_node`, playing a node's tracks, send no `sort`.

### `source.sync`

Pages through one collection for the library.

```json
> {"jsonrpc":"2.0","id":5,"method":"source.sync","params":{"collection":"tones","token":null,"cursor":null}}
< {"jsonrpc":"2.0","id":5,"result":{"unchanged":false,"tracks":[ ...4 tracks... ],"cursor":"4","token":null}}
> {"jsonrpc":"2.0","id":6,"method":"source.sync","params":{"collection":"tones","token":null,"cursor":"4"}}
< {"jsonrpc":"2.0","id":6,"result":{"unchanged":false,"tracks":[ ...2 tracks... ],"cursor":null,"token":"bbeea25a853c2c83"}}
```

The first page includes the token rox stored after the last complete sync, and only the
first page does. Answering `"unchanged": true` there ends the sync with nothing written,
and rox keeps its stored token whatever the answer's says. The last page (null
`cursor`) holds the new token. rox replaces the collection's membership only after
the last page, so a sync that fails partway changes nothing
(`fetch_collection` and `sync_collection`, `rox-services/src/plugins.rs`). A
sync still paging after 2,000 pages is treated as a plugin looping on its own cursor
and fails.

### `source.open`

```json
> {"jsonrpc":"2.0","id":7,"method":"source.open","params":{"key":"tone:A4"}}
< {"jsonrpc":"2.0","id":7,"result":{"stream":"s1","hint":"wav","length":882044,"seekable":true,"live":false}}
```

`stream` is an id the plugin chooses. `hint` is a container extension for the probe, or
`""` to let it sniff. `length` is the total byte count, or null when unknown. `seekable`
says a read at any offset works. `live` is a stream with no end and no duration.
`buffer` is optional: `"ahead"` asks rox to read one chunk ahead instead of downloading
the whole track, for a service that meters or throttles fast downloads. A plugin can
lower the buffering this way, never raise it (`Open` and `Buffer`,
`rox-plugins/src/wire.rs`). `duration_ms` is optional too, sent only when `hello`
listed `open-duration`: the stream's length for a container that doesn't state one.
`Source::build` in `rox-playback/src/engine.rs` takes the container's length first, a
local fragmented MP4's `mehd` next, then the stated one, which is the open's
`duration_ms` or else the row's (`PluginStream::duration_ms`).

With `chapters` listed, the answer may carry `chapters`: `[{start_ms, title}]`, where
the stream's parts start. The wire refuses only the shape: more than `MAX_CHAPTERS`
(500), a title past `MAX_STRING`, or an unknown field (`Chapter`, `wire.rs`). Order and
blank titles are tidied in rox instead, since a bad list mustn't stop the track playing:
`tidy_chapters` (`rox-services/src/plugins.rs`) sorts by start, drops blank titles and
keeps the first of two that start together. The engine never sees them. `open` in
`plugins.rs` notes each non-live open's list against its source and key, keeping the
last `CHAPTERS_KEPT` (8) tracks', and a reopen with none forgets the old list.
`plugins::chapters` hands them out. The seek strip reads the playing track's on every
paint and draws them off the top edge as the cues' chevron at `CHAPTER_WEIGHT`, fainter
than the cues the user drops there, so the two read apart (`chapter_marks`,
`rox-panels/src/transport/seek.rs`). A chapter that starts past the track's length isn't
drawn. Hovering one shows its title and a click seeks to its start, through the same
overlay a station's songs use (`top_overlay`).

### `source.read`

```json
> {"jsonrpc":"2.0","id":8,"method":"source.read","params":{"stream":"s1","offset":0,"len":262144}}
< {"jsonrpc":"2.0","id":8,"result":{"data":"UklGRnR1DQBXQVZFZm10IBAAAAABAAEARKwAAIhYAQACABAAZGF0YVB1DQAAAGcCzQQtB4cJ1wsaDlAQ..."}}
```

At most `len` bytes from `offset`, base64. Fewer is fine, and an empty `data` means the
end of the stream. More than `len` is refused (`Read::bytes`, `wire.rs`). rox
asks for 256 KiB at a time and never more than 512 KiB, so an answer stays under the
frame cap once encoded. rox never sends overlapping ranges on one stream. A seekable
stream sees its next chunk asked for while the last is being used; a stream that can't
seek sees one read at a time, each starting where the last answer ended
(the module doc of `rox-plugins/src/stream.rs`). A plugin still has to accept a read on one stream
while a read on another is running.

A plugin that loses its upstream mid-stream should recover inside `source.read` and
answer an error only when that failed. An error isn't the end of the track: rox closes
the stream and reopens it (see Streams below).

A live stream answers each read with what it has ready rather than waiting to fill
`len`: a 256 KiB read at 128 kbps would take 16 s to fill, past the read timeout. A
segmented upstream is the plugin's to join into one continuous stream in a container
symphonia decodes (CAF, MP4, Matroska, Ogg, AIFF or WAV, or ADTS AAC and MP3). symphonia
0.6 has no MPEG-TS reader.

### `source.close`

```json
> {"jsonrpc":"2.0","id":9,"method":"source.close","params":{"stream":"s1"}}
< {"jsonrpc":"2.0","id":9,"result":null}
```

Sent when rox drops the stream (`Drop for Stream`, `stream.rs`). Nothing waits on
the answer.

### `source.cover`

```json
> {"jsonrpc":"2.0","id":10,"method":"source.cover","params":{"key":"tone:A4","size":512}}
< {"jsonrpc":"2.0","id":10,"result":null}
```

`{mime, data}` with the image base64, or `null` for no cover. `size` is the longest edge
rox asks for, in pixels: 512 for a row's thumbnail, which rox cuts to a 256 px square,
and 1280 for the cover panel, which draws the answer as it is. They're the sizes rox asks
a music server for (`COVER_SIZE` and `FULL_COVER_SIZE` in `rox-services/src/sources.rs`).
A plugin answers the service's size nearest to it, or its largest that fits under
`MAX_FRAME` once encoded when the service has one size. A plugin that reads only `key`
still works. `size` goes out ungated, like `hello`'s `locale`: `features` tells a plugin
what rox reads and can't vouch for what a plugin's parser accepts. Asked off the
UI thread, for rows with no stored thumbnail and for the track a cover panel is showing
(`cover`, `rox-services/src/plugins.rs`; `full_cover`,
`rox-services/src/sources.rs`).

### `source.lyrics`

```json
> {"jsonrpc":"2.0","id":11,"method":"source.lyrics","params":{"key":"chord:A minor"}}
< {"jsonrpc":"2.0","id":11,"result":{"text":"[00:00.00]A3\n[00:05.00]C4\n[00:10.00]E4","synced":true}}
```

A track's sheet: LRC when `synced`, plain lines otherwise, or `null` for none. A synced
sheet may be XLRC, which rox reads with the same parser (see
[Lyrics sheets](02-library.md#lyrics-sheets)). Sent only
to a plugin whose manifest declares `lyrics` and whose user switched Lyrics on for it
(`lyrics_from`, `rox-services/src/plugins.rs`). The text has its own cap, `MAX_LYRICS`
(256 KiB), since an enhanced sheet runs well past `MAX_STRING`; a blank one is refused,
since `null` says none (`LyricsAnswer`, `wire.rs`). It takes the listing timeout.

`target_for` (`rox-services/src/lyrics.rs`) reads the switch once per track and, when
it's on, puts a `PluginLyrics` on the `LyricsTarget`. The Lyrics panel's automatic
lookup asks it first (`maybe_auto_search`, `rox-panels/src/lyrics.rs`) and saves its
sheet through the same path a provider's match takes, without `AUTO_SAVE_CONFIDENCE`:
the answer is for this very track, so it comes in at confidence 1. A plugin with none,
or that fails, falls through to the providers when online lookups are on. The No Lyrics
mark still stops both. The match window lists the plugin's sheet first, under the
plugin's label, then the providers' (`merge`, `rox/src/lyrics/matcher.rs`). Its artist
and title boxes search the providers again as they're edited; the plugin's sheet is
asked for once and leads every search, since it answers by the track. Find
Online shows for a plugin track with the switch on even while online lookups are off,
since the switch is the user's choice for that source.

### `provider.lyrics`

```json
> {"jsonrpc":"2.0","id":21,"method":"provider.lyrics","params":{"artist":"Some Artist","title":"Some Song","album":"","duration_secs":241.3}}
< {"jsonrpc":"2.0","id":21,"result":{"candidates":[{"artist":"Some Artist","title":"Some Song","album":"","duration_secs":241.0,"text":"[00:12.00]<00:12.00>Bring <00:12.40>me ...","synced":true,"confidence":0.95}]}}
```

Sheets for any track in the library, found by its tags. `params` are `TrackQuery`'s
fields (`rox-net/src/providers/mod.rs`), with `duration_secs` `null` when unknown. Sent
only to a plugin whose manifest declares `providers.lyrics` and whose user switched
Lyrics on for it, the same switch `source.lyrics` waits on (`providers_on`,
`rox-services/src/plugins.rs`). A hit's `text` is LRC or XLRC when `synced` and plain
lines otherwise, never blank and at most `MAX_LYRICS`. `artist`, `title` and `album` take
`MAX_STRING`, a list holds at most `MAX_CANDIDATES` (50), and `confidence` is optional
and has to sit in 0 to 1 (`LyricsCandidates`, `wire.rs`). `null` or an empty list says
none.

Every `provider.*` call goes through `ask_provider` (`rox-services/src/plugins.rs`). It
refuses a plugin whose manifest doesn't declare the domain, takes the listing timeout,
and reads `null` as none. `provider_lyrics` maps each hit onto rox-net's
`LyricsCandidate` under the plugin's name, leaving `confidence` for the aggregate and
carrying the plugin's own as `hint`.

`enrichment::search_lyrics` (`rox-services/src/enrichment.rs`) gathers the switched-on
plugins in name order and hands them to `providers::search_lyrics` as `extra`. rox-net
runs the built-ins when online lyrics lookups are on, plus the extras, and scores every
candidate with the one function. `blend` mixes a hint in at `HINT_WEIGHT` (0.4), so text
0.6 with a hint of 1.0 scores 0.76, under the panel's `AUTO_SAVE_CONFIDENCE` (0.9). The
session cache keys on the query, the online flag and the extras' names in order
(`providers_key`), so a lookup with a plugin switched on never gets an answer cached
without it. The Lyrics panel's automatic lookup and the match window both search through
`enrichment`. Find Online shows when `lyrics_available` finds the online flag on or a
switched-on plugin offering lyrics. Past the flag that reads the settings file, so the
panel reads it with its target and again when the flag flips (`rox-panels/src/lyrics.rs`).

### `provider.metadata`

```json
> {"jsonrpc":"2.0","id":22,"method":"provider.metadata","params":{"artist":"Some Artist","title":"Some Song","album":"","duration_secs":241.3}}
< {"jsonrpc":"2.0","id":22,"result":{"candidates":[{"title":"Some Song","artist":"Some Artist","album":"Some Album","album_artist":"","artist_sort":"","album_artist_sort":"","year":"2003","track_no":"4","disc_no":"","duration_secs":241.0,"confidence":0.9}]}}
```

Tag candidates for any track, with the same `params` as `provider.lyrics`. Sent only to
a plugin whose manifest declares `providers.metadata` and whose user switched Tag Lookup
on for it. Every string field takes `MAX_STRING`, and one the service lacks stays empty,
which the tag compare leaves alone the same as a built-in's. The list cap and
`confidence` are as above (`MetadataCandidates`, `wire.rs`).

`provider_metadata` maps each hit onto `MetadataCandidate` the way `provider_lyrics`
does. `enrichment::search_metadata` hands the plugins to `providers::search_metadata`,
which runs MusicBrainz when online tag lookups are on, scores with `score_fields`, and
blends and caches the same way. The candidates land in the same picker, so a write still
waits on the user's pick. The entry points (the tag editor's Look Up, its per-row button
in table mode and the Metadata panel's Find Online) show when `metadata_available` finds
MusicBrainz on or a switched-on plugin offering Tag Lookup. The tag editor reads that
when it opens and again when the online flag moves (`refresh_lookup`,
`rox-tagging/src/tags/editor.rs`), and the Metadata panel reads it when its menu opens
(`rox-panels/src/metadata.rs`).

### `provider.artist`

```json
> {"jsonrpc":"2.0","id":23,"method":"provider.artist","params":{"name":"Some Artist","lang":"en"}}
< {"jsonrpc":"2.0","id":23,"result":{"bio":"...","url":"https://example.com/artist/1","tags":["..."],"similar":["..."],"country":"US","formed":2001,"ended":null}}
```

A sheet on the artist as tagged, in the primary subtag of the interface language
(`bio_lang`, `rox-services/src/artists.rs`). Sent only to a plugin whose manifest
declares `providers.artist` and whose user switched Artist Info on for it. `null` says
none. `bio` is plain paragraphs separated by blank lines, never blank and at most
`MAX_BIO` (64 KiB). `url` is empty or an http or https address, `tags` and `similar`
hold at most `MAX_ENTRIES` strings of `MAX_STRING` each, and `country` is empty or two
uppercase letters. There's no image field, so a sheet carrying one fails
(`ArtistSheet`, `wire.rs`).

`artists::get` asks the switched-on plugins in name order whenever its entry is stale or
forced, whether or not online artist info is on, and keeps the first sheet. One that
fails is logged and skipped. The sheet is saved on the entry as its overlay with the
plugin's name, beside the sources of every plugin that was on, and an entry fetched
under a different set is stale however young (`is_fresh`). `assemble` lays the overlay
over the built-ins at read time: the bio always, and the url, tags, similar artists,
country and years where the sheet has them. Listeners, play count, top tracks and every
picture stay the built-ins'. The wiki's link spans go with the bio they index. A sheet
with no built-in info behind it stands on its own, and that entry asks the built-ins
again on the next look rather than waiting out the TTL. `Artist::from_plugin` carries the
plugin's name when its sheet supplied the url, and the Biography panel's byline then
reads "From { $plugin }" (`biography-from-plugin`, `rox-panels/src/biography.rs`). A
sheet with no url keeps the Last.fm link and its byline.

### `shutdown`

```json
> {"jsonrpc":"2.0","id":12,"method":"shutdown"}
< {"jsonrpc":"2.0","id":12,"result":null}
```

Then the plugin exits. It should also exit whenever stdin closes: that's the one signal
that reaches a plugin on every OS when rox goes away without a shutdown.

## Timeouts and caps

| | Limit | Where |
|---|---|---|
| `hello` | 30 s | `Timeouts`, `rox-plugins/src/host.rs` |
| `source.browse`, `source.search`, each later sync page | 15 s | |
| `provider.lyrics`, `provider.metadata`, `provider.artist` | 15 s, the listing timeout | `ask_provider`, `rox-services/src/plugins.rs` |
| A sync's first page | 60 s | |
| `source.open` | 20 s | |
| `source.read`, `source.cover` | 10 s | |
| `shutdown` | 2 s, then killed | |
| A line on stdout | 1 MiB | `MAX_FRAME`, `rox-plugins/src/wire.rs` |
| A string in a result | 4 KiB | `MAX_STRING`, `wire.rs` |
| Entries or tracks per page | 500 | `MAX_ENTRIES`, `wire.rs` |
| Candidates in a `provider.*` answer | 50 | `MAX_CANDIDATES`, `wire.rs` |
| An artist sheet's bio | 64 KiB | `MAX_BIO`, `wire.rs` |
| A read's `len` | 256 KiB asked, 512 KiB at most | `Options`, `stream.rs`; `MAX_READ`, `wire.rs` |
| A stderr line | 4 KiB | `STDERR_LINE`, `process.rs` |
| Sync pages per collection | 2,000 | `MAX_SYNC_PAGES`, `rox-services/src/plugins.rs` |

A call that times out fails on its own; the plugin keeps serving its other calls. A
longer stdout line is dropped with a warning. A result over a cap fails that call.

## Process lifecycle

A plugin gets one process, started by the first call that needs it
(`conn`, `host.rs`). A plugin switched on starts at once, since switching on
syncs its kept collections, and that's the first call. The host has one thread writing
stdin, one reading stdout and a table of pending requests by id, so any number of calls
can be in flight.

The process starts in the plugin's folder (`spawn`, `rox-plugins/src/process.rs`) in an
environment rox builds from an empty one (`prepare`, `rox-plugins/src/env.rs`): the
variables in the table below that rox itself has set, with rox's values, then `PATH`
and three for Python. Nothing else rox was started with reaches the plugin, so a token
or key in rox's environment stays with rox. The interpreter probe runs in the same
environment (`speaks_python3`, `manifest.rs`), so a Python that won't start without
something left out is reported as not found instead of failing at start.

The list alone is no sandbox: it only keeps rox from handing on what it was handed. A
plugin that asks to run unconfined runs as the user with it, reads their files and
reaches their session bus, which is what its card says. Every other plugin gets the
[sandbox](#the-sandbox) on top, which drops the display and bus variables, points its
home and temp folders at its own, and for a host list replaces the proxy variables
with rox's.

| Variable | What breaks without it |
|---|---|
| `HOME`, `USER`, `LOGNAME` | Programs that keep a cache or config under `HOME` fail or write into the working folder. Shell scripts read the user name from `USER` and `LOGNAME`. |
| `LANG`, `LANGUAGE`, every `LC_*` | A C program runs in the C locale: messages, sorting and how file names decode. |
| `LOCALE_ARCHIVE` | A Nix-built program reads locales from `/run/current-system`, which only NixOS has. Under Nix on another distro this is how it finds them. |
| `TZ` | Times show in the system's zone instead of the one the user set for rox. |
| `TMPDIR`, `TEMP`, `TMP` | Temporary files land in the shared `/tmp`. On macOS `TMPDIR` is the user's private folder. |
| `XDG_RUNTIME_DIR` | No Wayland or session bus socket can be found. |
| `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `XDG_DATA_DIRS`, `XDG_CONFIG_DIRS` | Files go to the default folders when the user moved theirs. On NixOS, icons, MIME data and schemas are found through `XDG_DATA_DIRS`. |
| `WAYLAND_DISPLAY`, `DISPLAY`, `XAUTHORITY`, `XDG_SESSION_TYPE`, `XDG_CURRENT_DESKTOP`, `DBUS_SESSION_BUS_ADDRESS` | A plugin can't open a browser to sign in, show a notification or keep a token in the keyring. |
| `LD_LIBRARY_PATH` | A GPU renderer can't open `libvulkan.so.1` on NixOS, where no default library path holds it. |
| `VK_ICD_FILENAMES`, `VK_DRIVER_FILES`, `VK_ADD_DRIVER_FILES`, `VK_LAYER_PATH`, `VK_ADD_LAYER_PATH`, `__EGL_VENDOR_LIBRARY_FILENAMES`, `__EGL_VENDOR_LIBRARY_DIRS`, `LIBGL_DRIVERS_PATH`, `DRI_PRIME`, `MESA_VK_DEVICE_SELECT`, `__NV_PRIME_RENDER_OFFLOAD`, `__VK_LAYER_NV_optimus` | These pick the driver and the GPU, set by a wrapper such as nixGL or by a user choosing a GPU. Without them a renderer loads another driver or none, and a texture rox made on one GPU can't be imported on another. |
| `HTTP_PROXY`, `HTTPS_PROXY`, `NO_PROXY`, `ALL_PROXY`, and each in lower case | A network plugin behind a proxy reaches nothing. Tools read either case. A plugin with a host list gets rox's proxy in their place ([Hosts](#hosts)). |
| `SSL_CERT_FILE`, `SSL_CERT_DIR`, `NIX_SSL_CERT_FILE` | TLS fails where the certificates aren't at the system default. A Nix-built program on macOS or another distro reads `NIX_SSL_CERT_FILE`. |
| `SystemRoot`, `SystemDrive`, `windir`, `ComSpec`, `PATHEXT`, `USERPROFILE`, `USERNAME`, `HOMEDRIVE`, `HOMEPATH`, `APPDATA`, `LOCALAPPDATA`, `ProgramData`, `ProgramFiles`, `ProgramFiles(x86)`, `ProgramW6432`, `CommonProgramFiles`, `NUMBER_OF_PROCESSORS`, `PROCESSOR_ARCHITECTURE`, `OS` | Windows. Without `SystemRoot` a process can't load Winsock or the crypto provider. `ComSpec` runs `cmd`, `PATHEXT` finds a bare program name, and the profile and program folders are where Python and installers look. Python's `platform` reads the processor and OS names. |
| `__CF_USER_TEXT_ENCODING` | macOS. CoreFoundation reads the user's text encoding from it for every string it converts. |

Then rox sets its own, which win over anything above:

- `PATH` is the plugin search path: the plugin's `bin` folder, Program Folders, then
  rox's own `PATH` (`search_path`, `rox-plugins/src/search.rs`).
- `PYTHONDONTWRITEBYTECODE=1`, since a Python plugin's first import would write
  `__pycache__` into its folder and change its hash.
- `PYTHONUNBUFFERED=1`, since a piped stdout is block-buffered and answers would sit
  unsent.
- `PYTHONUTF8=1`, since Windows reads piped text in the ANSI code page.

A renderer gets its `ROX_*` variables on top ([the renderers doc](11-renderers.md#what-a-native-renderer-starts-with)).

Not passed: `SHELL` and `TERM`, which nothing a plugin does without a terminal
needs. `PYTHONPATH` and `PYTHONHOME`, so a plugin runs the same on a developer's machine as
on a user's. `DYLD_*`, which macOS strips from its own binaries anyway, `REQUESTS_CA_BUNDLE`
and `CURL_CA_BUNDLE`, Mesa's debugging switches, the rest of `NIX_*` and `NIXPKGS_*`
(a NixOS python3 and `vulkaninfo` start without them), and every `ROX_*` rox was started
with.

### Passing more while testing

`ROX_PLUGIN_ENV` names more variables to pass, comma-separated, read from rox's own
environment: `ROX_PLUGIN_ENV=RUST_BACKTRACE,MY_API_KEY rox`. It works in debug and
release builds alike, applies to every plugin and renderer, and rox logs it once at
startup (`ROX_PLUGIN_ENV is set: packages also get RUST_BACKTRACE, MY_API_KEY`). It's
for an author's own machine. A plugin that needs a key in normal use takes it through
its `config_schema`.

When a plugin exits unexpectedly, every call it had fails with "the plugin exited", and
the next call starts it again after a wait of 0, 1, 2 or 4 s for the first through fourth
crash inside ten minutes (`BACKOFF`, `host.rs`). The fifth stops it for good
with "Stopped after repeated crashes" on its row, until it's switched off and on
(`crashed` and `revive`, `host.rs`). A plugin that can't start,
or fails `hello`, counts as a crash, so a broken one stops instead of retrying forever.

Switching a plugin off sends `shutdown`, waits up to 2 s for requests still in flight,
then closes stdin and kills what's left (`stop`, `host.rs`). Quitting rox skips
the wait and hangs up at once (`hang_up_now`, `host.rs`). A changed config or a
changed folder hash replaces the host, which stops the old process
(`reconcile`, `rox-services/src/plugins.rs`).

Per OS:

- Linux and macOS: the plugin leads its own process group (`process_group(0)`), and
  stopping it sends SIGKILL to the whole group, so whatever it started goes with it
  (`kill`, `process.rs`). A child that moves itself to another group escapes, as
  it would from a shell. The plugin gets its three pipes and no other fd: every fd past
  2 is marked to close at exec, so nothing rox holds open, its database and sockets
  included, reaches it (`inherit_pipes_only`, `process.rs`).
- Windows: the plugin starts with `CREATE_NO_WINDOW`, so no console window opens, and
  suspended, so it's in a job object with kill-on-close before it runs (`Job::adopt` and
  `resume`, `process.rs`). Whatever it starts is in the job with it, and closing the job's
  handle ends everything in it. If the job can't be created the plugin still runs, with a
  warning in the log.

## The sandbox

A plugin runs in the renderer's sandbox unless its manifest asks for `unconfined`
([the renderers doc](11-renderers.md#the-sandbox)), built the same way. On Linux that's
Landlock rules and a seccomp filter made in rox, applied in the child between fork and
exec (`spawn_confined`, `rox-plugins/src/process.rs`). macOS's
Seatbelt profile is in [the renderers doc](11-renderers.md#on-macos), and Windows has
[its own section](#the-sandbox-on-windows). Nothing about the mechanism is a
plugin's own. What differs is the profile (`Profile::plugin`,
`rox-plugins/src/sandbox.rs`):

| Path | Rights |
|---|---|
| The plugin's folder, its interpreter's install and each listed program's when outside the system's folders, the system's library and program folders | Read and run |
| The `/etc` files the loader, locales and fonts read, `/sys/devices/system/cpu`, `/dev/urandom` and `/dev/random` | Read |
| With `network` as `true` or a list: `resolv.conf`, `hosts`, `nsswitch.conf`, `host.conf`, `gai.conf`, `services`, `protocols`, `/etc/ssl`, `/etc/pki`, `/etc/ca-certificates`, `/etc/crypto-policies` | Read |
| The folders its `read` asks name, as the renderer's do (`read_folders`, `rox-services/src/renderers.rs`), and the folder each `config:<key>` field holds ([A folder the user picks](#a-folder-the-user-picks)) | Read |
| `plugin-data/<id>`, its `data_dir`, and `plugin-home/<id>`, its home | Read and write, never run |
| `/dev/null`, `/dev/zero`, `/dev/full` | Read, write |

No GPU node, no sysfs device folder. The seccomp filter is the renderer's: `socket(2)`
answers EACCES for every family, or for all but `AF_INET` and `AF_INET6` with `network`,
and io_uring and the keyring calls answer EPERM. `socketpair(2)` isn't filtered, so
asyncio's self-pipe still works. Landlock from ABI 6 keeps it from signalling anything
outside its own sandbox; its own children are inside it. The environment is the
renderer's (`Profile::environment`): `HOME`, the XDG folders and `TMPDIR` in
`plugin-home/<id>`, whose `tmp` is emptied at every start, and no display, bus or runtime
folder variables. `plugin-home` is a folder of its own rather than the data folder so
that emptying `tmp` never touches what the plugin keeps. Remove and Uninstall delete
it, as they do a renderer's cache (`remove`, `rox-services/src/plugins.rs`).

What a plugin runs as is a `Tier`, the renderer's type (`plugin_tier`,
`rox-services/src/renderers.rs`), from what its manifest asks (`plugin_asks`,
`sandbox.rs`) and what this system can hold. A plugin that asks for neither `sandbox` nor
`unconfined` is sandboxed with no asks (`PLUGINS_SANDBOXED_BY_DEFAULT`, `sandbox.rs`),
the same tier as `"sandbox": {}`. A plugin's tier adds two things a renderer's never
has: `hosts`, its list as written, and `picked`, the config fields it reads a folder
from. The key spells them `hosts:<list>` and `pick:<keys>`, after the network and
before the folders' and programs' paths, and `gap:hosts` when this system can't give it
a network namespace. A renderer's key is unchanged.

The approval records the tier's key in `PluginRecord::sandbox` (`record_approval`,
`plugins.rs`), and `apply` switches a plugin off when its tier no longer matches it
(`sandbox_approved`, `renderers.rs`), exactly as a renderer's. `reconcile` builds the host
with the profile its approved tier names (`plugin_confinement`, `renderers.rs`;
`HostConfig::confine`, `rox-plugins/src/host.rs`), and the host starts every run of the
process inside it, creating the data folder first since a Landlock rule needs its folder
to exist. A host whose sandbox fails to apply counts the failure as a crash and never
starts the plugin another way, so five failures stop it.

The re-approval card's diff treats the sandbox asks as a renderer's grants: a new
`network` or folder ask is `Change::Grant`, and leaving the sandbox or coming into it is
`Change::Unconfined` (`changes`, `plugins.rs`). `sandbox` and `unconfined` aren't listed
as capabilities. The Plugins page names each plugin's tier on its row (`plugin_tier_mark`,
`rox/src/settings/window/plugins_page.rs`): Sandboxed, Sandboxed with what it asks for,
Unconfined, or Not sandboxed on this system.

### Hosts

A host list (`Access::hosts`, read at load by `hosts::parse_all`,
`rox-plugins/src/hosts.rs`, whose tests hold the grammar) puts the plugin in a user and
network namespace of its own. The child makes it between fork and exec, before the
filter and Landlock go up (`enter_private_network`, `sandbox.rs`): `unshare` with
`CLONE_NEWUSER | CLONE_NEWNET`, its own uid and gid mapped to themselves, loopback
brought up, and a TCP socket listening on `127.0.0.1:3128` there. It sends that socket
to rox over a `SOCK_SEQPACKET` pair made before the fork (`send_fd`), and rox's host
serves the proxy on it (`Proxy::serve`, `rox-plugins/src/proxy.rs`;
`serve_proxy`, `host.rs`). The namespace has no other interface, so the plugin's own
sockets reach nothing past its loopback. The filter is the one for `network`, so
`AF_INET` and `AF_INET6` sockets can be made, and Landlock from ABI 4 lets them connect
to port 3128 only and bind nothing. A unix socket stays refused by the filter, so the
display, the session bus and a name service cache stay out of reach, and abstract unix
sockets are scoped to the namespace anyway.

The socket lives in the plugin's namespace, so nothing outside it can connect: rox
accepts on it from its own namespace and dials out from there. That's why it's a TCP
port, which every HTTP client can be pointed at, with no secret in the URL. Measured
against the probe: `CONNECT` to a listed host through the proxy reaches the test's
server, an undeclared host, another port and a listed name that resolves to
`192.168.77.7` answer 403, a direct connection to a public address or to the test's own
loopback port answers EACCES, and a datagram to a public address ENETUNREACH.

The proxy accepts `CONNECT host:port`, and an absolute-form plain HTTP request for an
entry written with `http://`, rewritten to origin form with the proxy's own headers
dropped and `Connection: close`. It finds the entry the host and port match
(`Target::matches`), resolves a name through its `Net` (the system's resolver in rox;
a test stands its own in), keeps only public addresses (`hosts::class`) and dials the
first that answers. A literal written in the manifest is dialled as written, a private
one included, since the card named it. At most 32 tunnels are open at once, a head has
16 KiB and 10 s, a connect 10 s, and a tunnel with no byte either way for 120 s is
closed. Bytes aren't counted or capped. Each refusal is logged with its host and kept
on the host's `Refusals`, eight at most, one per target, across restarts, which the
row reads (`refused`, `rox-services/src/plugins.rs`). Stopping or losing the process
stops the proxy (`stop_proxy`, `host.rs`): the listener is shut and every tunnel with
it.

The environment's proxy variables, upper and lower case, and `ROX_PROXY` name
`http://127.0.0.1:3128`, `NODE_USE_ENV_PROXY=1` is set, and `NO_PROXY` is removed
(`Profile::environment`).

Whether the namespace can be made is probed once, by a forked child doing exactly that
(`private_network_works`). Where it can't, the support's `gaps.hosts` is set, and a
tier with a list carries `gap:hosts`: its card lists reaching computers it doesn't list
under what this system's kernel can't stop, and it runs with `network` as if it had
asked for any host. A namespace that fails at a start marks the same gap for the rest
of the session (`note_network_failure`), so a plugin approved with the list held goes
off and asks again, and renderers are left alone. `ROX_SANDBOX_SIMULATE=no-netns` shows
that card in a debug build.

### A folder the user picks

`"read": ["config:<key>"]` names a config property that has to be a string with
`"format": "folder"` (`check_confinement`, `manifest.rs`). The tier records the key,
never the path. At each start the host reads the field from the record's config
(`plugin_confinement`, `renderers.rs`) and grants the folder read-only when
`chosen_folder` (`sandbox.rs`) allows it: an absolute path to a folder, held to
`grantable`, with no step on the way to it resolving into rox's data folder, so a link
the plugin planted in its own folders can't redirect it. A changed config replaces the
host (`reconcile`), so the new folder is granted at once and the old one isn't. Only the
Plugins page writes a plugin's config (`set_config`, `plugins.rs`), and no socket verb
does. The page shows the granted path, or why it isn't one, under the field
(`picked_words`, `plugins_page.rs`).

### The sandbox on Windows

A plugin gets the renderer's AppContainer ([the renderers doc](11-renderers.md#the-sandbox-on-windows)),
`rox.<copy>.p.<id>`, with its data folder and `plugin-home/<id>` read and write in place of the
cache, and the same desktop, job and gaps. The folders its `read` asks name and a folder it picks in a config field
get no permission written on them: it reads them through rox
([Files through rox](#files-through-rox)).

A host list goes through rox's proxy as on Linux, by another road. The plugin's container
has no network capability, and an AppContainer can't reach loopback, so rox runs a
forwarder from its own binary inside the plugin's container (`start_forwarder` and
`forward`, `rox-plugins/src/process/windows.rs` and `sandbox/windows.rs`). The forwarder
listens on a loopback port the system picks, which only that container can reach, and
relays each connection over a named pipe only that container can open (`Relay`) to the
proxy, which listens on another picked port. The container may read and write the pipe and
can't serve its name itself, and rox opens it at identification level, so a package that
served it would learn who connected and could act as nobody. The relay carries 32
connections at once, the proxy's own limit, and the next waits for one to end. Loopback ports are shared by every user on
the machine, which is why neither is 3128. The proxy variables name the forwarder's
port. The forwarder needs to run rox's binary from inside the container, so rox grants
it read and run unless it's under the system's folders or Program Files, as an installed
rox is.

Measured from a non-elevated process (`tests/sandbox_windows.rs`): through the forwarder
a declared host and a wildcard match went through, and an undeclared host, another port,
a private address and plain HTTP answered 403. A direct connection to a public address
answered `WSAEACCES` and one to the test's loopback port timed out. Neither the test
process nor a second container reached the forwarder's port. A DNS query sent straight to a
public resolver and to the local network's got no answer, a lookup through Windows failed,
and a capture on the test machine showed none of their names leave it. Making another
instance of the relay's pipe answered access denied.

A start that fails on Windows fails that plugin alone, with its reason, and counts as a
crash. It doesn't mark the sandbox unavailable for the session as a failed apply does on
Linux, since each package's permissions are its own.

### Files through rox

A sandboxed plugin whose card names folders, `read` asks or a picked folder, finds
`files` in `hello`'s `features` and can ask rox for them. On Windows that's the only way
in. On Linux and macOS the sandbox lets it open the folders too, and asking works the
same. The four requests are JSON-RPC on stdout with ids the plugin picks, string or
number, and the answers come on stdin (`Inbound::Call`, `wire.rs`; `called`, `host.rs`;
`rox-plugins/src/files.rs`):

```json
< {"jsonrpc":"2.0","id":"lf-1","method":"files.roots","params":{}}
> {"jsonrpc":"2.0","id":"lf-1","result":{"folders":[{"name":"config:folder","path":"C:\\Users\\me\\Lyrics"}]}}
< {"jsonrpc":"2.0","id":"lf-2","method":"files.list","params":{"path":"C:\\Users\\me\\Lyrics","after":null,"limit":500}}
> {"jsonrpc":"2.0","id":"lf-2","result":{"path":"C:\\Users\\me\\Lyrics","entries":[{"name":"Artist - Song.lrc","kind":"file","size":1840}],"next":null}}
< {"jsonrpc":"2.0","id":"lf-3","method":"files.open","params":{"path":"C:\\Users\\me\\Lyrics\\Artist - Song.lrc"}}
> {"jsonrpc":"2.0","id":"lf-3","result":{"how":"handle","handle":732,"path":"C:\\Users\\me\\Lyrics\\Artist - Song.lrc","size":1840}}
< {"jsonrpc":"2.0","id":"lf-4","method":"files.close","params":{"handle":732}}
> {"jsonrpc":"2.0","id":"lf-4","result":null}
```

A root's `name` is the card's: `library`, `music` and the other standard folders, or
`config:<key>`. `how` is `handle` on Windows, a read-only handle's value in the plugin's
own process that it closes itself before it says `files.close`, and `path` on Linux and
macOS. `files.list` takes a limit from 1 to 1000, 200 by default, answers by name in
order, and `next` is the `after` for the next page. A request names a folder by its real
path, which `files.roots` answers, or by the spelling the card or the setting holds, which
differs for a folder reached through a link and for one under `/tmp` or `/var` on macOS.
Every answer carries the real path, the one the sandbox's rule names. The rules are the renderer's
([Files through rox](11-renderers.md#files-through-rox)): every path and every opened
handle resolved and held to the folders, rox's data folder never handed over, devices
and streams refused, and one error for everything refused, so nothing outside is
revealed. Four requests wait at most and 64 handles stay open, and each request runs on a
thread of its own, never the one that reads the plugin. Any other method gets an error.
The lyrics-folder example lists and opens through rox when `files` is offered and walks
the folder itself otherwise.

### What it could send

A sandboxed plugin's network ask, a host list or any host, has one line under its row
that names what the plugin could send to what it reaches. `given`
(`rox/src/enable_card.rs`) reads it off the manifest and `sends` words it, the same pair
a renderer's card uses. Each item is a call or a grant in the host:

| Item | Where rox hands it over |
|---|---|
| What's in the library's folders, the folders it names, the folder a config field picks | The `read` grants (`plugin_confinement`, `renderers.rs`) |
| What you set in its settings on the Plugins page, the passwords you enter there included when a field has `"format": "password"` | `config` in `hello` (`Host::start`, `rox-plugins/src/host.rs`) |
| What you open, search for, play and keep in a source, named by the plugin's name | `source.browse`, `source.search`, `source.open`, `source.radio`, `source.sync` and `source.flags` (`plugins.rs`, `stream.rs`) |
| The artist and title of songs not in your library that rox looks for in it | `find_track` (`plugins.rs`), from a History row, a Biography panel or the queue's resolver (`unknown_play.rs`, `biography.rs`, `unknown_resolver.rs`) |
| What you fill in for the menu items it adds, when an action declares `params` | `source.action` (`plugin_actions.rs`) |
| The artist, title, album and length of tracks rox looks up lyrics or tags for | `provider.lyrics` and `provider.metadata`, only while the record's switch is on (`providers_on`, `plugins.rs`) |
| The artists a Biography panel shows | `provider.artist`, only while Artist Info is on (`artists.rs`) |
| The paths of its own folders | `data_dir` in `hello` and the folder it runs in |

The locale and platform in `hello` aren't named: a language tag and an OS and CPU say
little about the user. Neither are the keys of its own tracks behind a heart or a menu
item, which the plugin made and the feature exists to tell it. Where the kernel can't
give a host list a network of its own, the line says any computer, as the gap row does.
The line follows from asks the approval already records, so it moves no tier key and no
change, and `rox --check` carries it as each row's `sends`.

### Plugins switched on before the default

A record whose `sandbox` is empty was approved when a plugin that asked for nothing ran
with the user's permissions. It still holds (`plugin_holds`, `renderers.rs`), as a
renderer's from before its record does: the plugin runs sandboxed, which only takes
access away. The next card's change list says it runs in the sandbox now.

The card's words for a plugin, past the renderer's ones it shares:

| Where | English |
|---|---|
| Banner, first line | One clause for files and one for the network (`sandboxed_line`, `rox/src/enable_card.rs`): Sandboxed: it can't read your files or use the network. / ...it can't read your files. It can reach any computer on the network. / ...it can't read your files and reaches only the computers listed below. / ...it can't use the network and reads only the folders listed below. / ...it reads only the folders and reaches only the computers listed below. / ...it reads only the folders listed below. It can reach any computer on the network. A picked folder or an interpreter counts as a folder, and a host list this system can't hold as any computer |
| Banner, second line | It can keep files in a data folder of its own. |
| Asks heading | It asks for |
| Banner, no sandbox here | rox has no sandbox for plugins on this system. |
| Ask, any host | The network: Any computer, on the internet, your local network or this one. |
| Ask, a list | Only these { $count } computers on the network, each host as written below it, folded behind "{ $count } computers" past five |
| A host's words | { $host }: any one name directly under { $parent } / a computer on your own network / plain HTTP, unencrypted |
| Ask, a picked folder | A folder you choose in its settings: { $fields }. Read only: it can't change the folder. |
| Gap | Reaching computers it doesn't list: this system can't give it a network of its own |
| Under the network ask | What it could send there: { $what }. / What it could send to any computer: { $what }. Each item as [What it could send](#what-it-could-send) lists them, joined by semicolons |
| Change | Runs in the sandbox now. You switched it on when plugins ran with your permissions. |
| Row marks | Sandboxed / Sandboxed, asks for { $what } / Unconfined / Not sandboxed on this system |
| Row, refused | It tried to reach computers it isn't allowed to: { $target }: its manifest doesn't list it |

`crates/rox-plugins/tests/sandbox.rs` runs the probe fixture as a plugin, with and without
the network, with a host list behind the proxy, a helper program under a fake home
declared and not, and the tones example through a sandboxed `Host`, and checks a host's
proxy threads go when its plugin is killed. They skip with a line where the kernel can't
sandbox, can't make the namespace, or no Python resolves.

## Streams

A plugin row plays through ADR 29's first amendment. The row stores no URL.
`store::locators_for` answers a `Locator::Plugin` holding the source, the key and the
live flag (`locators_for`, `rox-library/src/store.rs`), and the player hands the queue the opener
the services layer installed (`openers::current`, `rox-services/src/player.rs`,
`rox-services/src/openers.rs`). The engine never depends on the plugin host: the
opener is a boxed function (`Opener`, `rox-playback/src/plugin.rs`).

On the decode thread the engine calls the opener, names any failure after the plugin,
and builds a source from the result (`open_file_at`, `rox-playback/src/engine.rs`). A failed
open publishes a refusal naming the plugin, and the queue moves on. A dead or slow plugin
never stops local playback. A command that arrives during an open waits for it, since
commands drain at the top of the decode loop; research 04 measured pauses waiting up to
2.3 s behind cold opens.

The services side opens ahead (`follow`, `preopen_due`, `worth_preopening` and
`preopen`, `rox-services/src/plugins.rs`). Once the audible track has held
for 2 s and is within 20 s of its crossfade window, the entry after the one the engine
is opening or adopted last is opened (`upcoming_locators`,
`rox-services/src/player.rs`), and the one after that too when it starts
inside 60 s. One nobody takes within 60 s is closed, which is why a long track waits
for its end: opened at its start, the stream would be closed before the boundary and
the engine would open it cold mid-fade. A track of unknown length opens what's next as
soon as it holds. Counting from the engine's entry, not the clock's, keeps a skip from
reopening the track it just opened. An engine open that finds its stream pre-opened
takes it, or waits for the pre-open still under way (`take_preopened`,
`plugins.rs`). Live streams are never pre-opened, since
that would start a broadcast nobody hears yet.

What the engine reads through (`reader_for`, `rox-playback/src/plugin.rs`):

- A seekable stream of known length up to 64 MB, unless it asked for `"ahead"`, is
  downloaded whole while it plays, front to back on its own thread
  (`CAP`, `rox-playback/src/download.rs`). A read the download hasn't reached
  moves the download there, and what it skipped fills in after. The seekbar shows what's
  downloaded. The waveform fills in as the bytes land, from a decode that trails the
  download without steering it (`decode_peaks_trailing` and `Trailing`), and the one
  kept is decoded from the same bytes once they're all in. A pre-opened stream doesn't
  download until the engine opens it.
- Anything else reads one 256 KiB chunk ahead through the host's stream. With a length,
  its waveform fills in from the audio tap at the playhead as it plays, and isn't kept.

The decoder reads through `PluginSource`, which keeps a 1 MiB window of recent bytes so
the probe's small backward seeks never go back to the plugin
(`WINDOW`, `rox-playback/src/plugin.rs`). A seek outside the window is a read at the new
offset, and an error on a stream that can't seek.

A read that fails mid-track recovers before it refuses (`recover`,
`plugin.rs`). The stream is closed and reopened through the opener with radio's
backoff of 0, 1, 2 and 4 s (`BACKOFF`, `rox-playback/src/http.rs`), and the transport
shows Reconnecting. A host restart after a crash is one of those attempts. A seekable
stream of known length resumes at the byte it failed on, provided the reopened stream has
the same length; a different length is a different encode, and rox refuses to splice
two. A stream that can't seek, or has no length, can't resume and ends at once. Out of
attempts, the track ends with a refusal naming the plugin.

A live stream plays from radio's feed thread and tape (`open_live`,
`plugin.rs`). The feed pulls `source.read` whether or not anything decodes, so a
pause resumes where it stopped and the last minutes are seekable in the tape. A dropped
feed reopens at the live edge and marks a gap. A pause longer than 30 minutes hangs up
and rejoins live on Play (`LIVE_IDLE_HANGUP_SECS`, `rox-playback/src/engine.rs`).
The tape measures the stream's rate from the decoder, since the locator has no
bitrate.

## Rows

A plugin's rows come by membership, ADR 29's second amendment
(`rox-library/src/members.rs`). A plugin has no whole catalog to reconcile against, so
`source_members` records which collections hold each row and in what order. Tracks
picked one at a time are held in a collection of their own, `PICKED`, the empty string,
which no node id can be (`PICKED`, `members.rs`).

- A track becomes a row through `row_for` (`members.rs`): the wire fields, the key
  as the path, no URL, and the live flag.
- Keeping a collection syncs it, and `set_collection` makes the collection hold exactly
  the synced tracks, then prunes rows nothing holds any more (`members.rs`).
  Letting it go is `drop_collection`, which prunes the same way.
- Playing, queueing or adding a browsed track to a playlist `pick`s it: the row is
  upserted and held in `PICKED`, and nothing is pruned (`pick`). A row held by nothing
  but `PICKED` stays out of the library (ADR 29, amended 2026-09-29):
  `picked_only_ids` feeds `Projection::hide_rows` in `load_projection`
  (`rox-services/src/catalog.rs`), which takes it out of browse and general search
  while the queue, history and playlists still resolve it.
- Add to Library is `save`, which records the track in `source_saved`, a table of its
  own since a node id can be any non-empty string. A saved row counts as held.
  Remove from Library is `unsave`, which prunes the row if nothing else holds it. The
  browser offers Remove only for rows `Library::is_saved` says were added on their own.
- The shared track menu (`track_actions_with`, `rox-panel-api/src/panel.rs`) takes plugin
  rows out too, through `rox-panel-api/src/plugin_library.rs`. `members::holds` reads
  which of the selected rows are saved and which kept collections hold any of them, one
  lookup per row id. Saved rows get Remove from Library, the browser's `unsave`. Each
  kept collection gets Stop Keeping, named by its `SyncedCollection` title. It calls
  `set_synced` with sync off, the same write as the browser's keep switch. A single row
  of a kept collection can't be removed, since the next sync would put it back. Both
  writes reload the projection, and a failure shows in a toast on the menu's window.
- The Plugins page counts each switched-on plugin's rows with `members::in_library`:
  rows a kept collection holds or the user saved, picked-only rows left out. It reads
  the counts again when the projection moves. Show in Library replaces the shared
  filter with a Source pick on `plugin:<id>`, clears the shared search text and raises
  the workspace window (`show_in_library`, `rox/src/settings/window/plugins_page.rs`).
- At launch, `expire_picks` deletes picked-only rows neither picked nor played in 30
  days (`PICK_KEEP_SECS`), keeping the saved queue's rows and the last track, which
  restore by row id (`rox-services/src/plugins.rs`).
- Remove and Uninstall on the Plugins page run `remove_source`: every row, membership
  and saved entry of the source goes.

Each of these writes the rows, the membership, the prune and the relinks in one
transaction. Playlist members and listens snapshot their source beside their path, so a
playlist entry or a play's history reattaches when a plugin row comes back after a
re-sync, a re-pick or a reinstall (`playlists::reattach` and `listens::reattach`). Every
membership write refuses local, radio and Subsonic sources outright
(`refuse_other_shapes`, `members.rs`), since their rows aren't held by
membership and a prune would delete them.

Kept collections sync once when the plugin starts, and on Sync Now on the Plugins page
(`sync_now`, `rox-services/src/plugins.rs`). A kept collection opens in the
External Sources panel from the library, with no plugin call, so it still browses with
the plugin stopped or the network down. Its row draws from what `SyncedCollection` cached
of the node: title, second line, kind and art key, taken when it's kept and refreshed
whenever a listing shows the node again (`restyle_kept`,
`rox-panels/src/source_browser.rs`). A kept node's second line is the plugin's, then the
library's count of its tracks (`kept_line`).

A browse or search waits for the first `apply` before it looks up its host
(`listing`, `rox-services/src/plugins.rs`), since a panel restored at launch lists
before the hosts exist. When a listing fails, the panel asks `plugins::unavailable` why
and, when rox knows, shows that in its own words with an Open Plugins button instead of
the error (`unavailable_banner`, `rox-panels/src/source_browser.rs`). It asks again once
`plugins::answers` says the source is back, checked on each draw and each library
reload. A page's `notice` shows as a banner over the list, Info or, for `setup`, Warn
with the same button (`notice_banner`). An Info one over a page with entries carries a
Hide button that turns the panel's Show the Source's Notice setting off (`hideable`,
`shown_notice`).

A plugin's rows show only while it's switched on and its folder is loaded
(`live_ids`, `rox-services/src/sources.rs`). A switched-off plugin's rows are
hidden, not deleted. A Missing plugin, whose folder is gone, keeps its switch and its
rows, hidden, since deleting the old folder is how many people update a plugin. The
rows go only on Remove or Uninstall.

A plugin row scrobbles only when the loaded manifest declares `scrobble: true` and the
user leaves Scrobble Plays on (`may_scrobble`, `rox-services/src/lastfm.rs`).
A plugin that isn't loaded never scrobbles, whatever its record says. Capture never
applies: a plugin stream doesn't pass through the HTTP source or its ICY wrapper.

Lyrics are the same gate with the other default: a manifest that declares `lyrics`
gets a Lyrics switch under the plugin, off until the user turns it on, and approval
never turns it on (`set_lyrics`, `PluginRecord::lyrics`). The Providers page's online
switch covers the built-in providers only.

## Favourites

A source can name two of its track actions as the service's favourites, under
`capabilities.source`:

```json
"favourites": { "add": "favourite", "remove": "unfavourite" }
```

`check_actions` (`rox-plugins/src/manifest.rs`) refuses a name that isn't a declared
action offered on `track`, and one action named for both. The service's side is the row
flag `favourite` (`FAVOURITE_FLAG`), from listings, `source.flags` and action answers like
any flag.

Sync Favourites on the Plugins page is off by default (`plugin_favourites` in `Settings`,
read through `settings::plugin_favourites`). `follow` in
`rox-services/src/plugin_favourites.rs` subscribes to each workspace's library. On
`PlaylistsChanged` it diffs `favourite_ids` against one snapshot every library shares,
since they all read the same database and a change made in one window would otherwise
go out again from the next. `Updated` reseeds without sending, since a rescan can rewrite
ids. Switching on seeds from the hearts as they are, so nothing from before goes out,
and the Last.fm import's hearts join the snapshot unsent (`absorb`, beside the Scrobbler's
own). A plugin row whose `favourite` flag already matches the change is skipped.

What moved is queued per source, 20 keys a call (`BATCH`), since a plugin may make one
request per track inside the listing timeout. One call is in flight at a time, so an
unfavourite straight after a favourite can't overtake it. Each is a `source.action` like a
menu's: its flags are reported, its message is dropped, and a job is watched to its end
and lists in the Tasks window. A failure is logged and leaves the heart half.

Every change is owed until its call answers without error (`Owed`,
`rox-services/src/plugin_favourites.rs`): by source, each key with the side it goes to, so
a later opposite change replaces it and an answer pays only the side it sent. A change for
a plugin that isn't running is owed and not queued, since its declaration can't be read
until it runs. A running plugin that doesn't declare favourites is skipped. The set is kept
in `plugin-favourites-owed.json` in the data folder, written on each change and removed
when empty, so a heart given with the plugin down or rox about to quit still goes out.
`resend` queues what a source is owed once its host's first sync ends, and drops it when
the plugin turns out not to declare favourites. Switching off drops what's queued and
what's owed.

`MarkCache` (`rox-panel-api/src/marks.rs`) holds `Marks::remote` from
`plugin_favourites::remote`: None unless the switch is on, the plugin is running and
declares favourites, and something said the row's flags. It reads it again whenever
`plugin_actions::flags_moved` moves, which every listing, flags answer and action report
bumps, and so does flipping the switch. `Marks::half` is a remote that disagrees with
the local heart. The playback strip's heart, the track info heart and the custom
button's `player.favourite` state (`half`) draw `HEART_HALF` in the accent, with a tip
saying which side has it. A click goes through `plugin_favourites::toggle`: a half heart
that's only local queues the add and leaves the library alone, and any other heart
flips the local favourite and lets the diff carry it. The library's heart column and the
track menus read the local heart only.

## Ratings

A source that declares `ratings: true` under `capabilities.source` holds its tracks'
ratings (`SourceCap::ratings`, `rox-plugins/src/manifest.rs`). The wire carries rox's own
scale, 0 to 100 with 0 for no rating (`MAX_RATING`, `rox-plugins/src/wire.rs`), so nothing
converts on rox's side. A track's `rating` is gated by the `ratings` feature, and a
missing one means the plugin doesn't know.

`track` (`rox-services/src/plugins.rs`) copies it onto `PluginTrack::rating`, and every
library write (a sync, a pick, an add, a radio batch) passes it to `members::upsert`. The
shared upsert keeps a row's rating when the new one is 0, so `upsert` writes the
plugin's rating on its own, 0 included, and a `None` leaves the row alone
(`rate`, `rox-library/src/members.rs`). `rated_by` drops the rating from a plugin that
doesn't declare `ratings` before any of those writes, since rox's own rating on its rows
would never reach it. From there the rating is the row's like any other, so sorting,
`rating:` searches, smart playlists, the track info and the socket all read it.

`plugin_ratings::refresh` (`rox-services/src/plugin_ratings.rs`) asks `source.ratings`
for every row the source has, 500 at a time, beside `refresh_flags`: at the end of
`sync_now`, which runs once per plugin at launch, and after a newly kept collection
syncs. `members::set_ratings` writes only rows that exist and moved, and a move reloads
the projection. A collection that answers `unchanged` still gets its ratings this way.

Both asks run again when a workspace window becomes active (`refresh_on_focus`, called
from the window activation observer in `rox/src/workspace.rs`), for each running plugin
that asks for flags or declares `ratings`. `Asked` in `plugins.rs` keeps, per source, when
it was last asked and how many syncs or refreshes are asking it. A focus refresh claims a
source only when nothing is asking it and its last ask is `FOCUS_REFRESH_GAP` (five
minutes) old, and a sync's ask counts toward the gap. The refresh reloads the projection
only when `plugin_ratings::refresh` moved a row, and `plugin_actions::note` bumps the flag
generation only when an item's flags differ from what the session holds, so a focus that
finds nothing new redraws nothing.

The rating controls (the rating column, the playback strip and the track info) all
call `Library::rate` (`rox-services/src/catalog.rs`). It writes the new rating to the
linked group, then `sent_to_plugins` picks the rows whose source declares `ratings` and
whose rating moved, with what each held before, and `plugin_ratings::push` queues them. One `source.rate` call is
in flight at a time, so a second click can't overtake the first. Its answer or the
failure becomes `(id, sent, now)` per row (`settled`): the plugin's rating when it
answered, the rating from before when it refused, timed out or couldn't start.
`settle_ratings` writes `now` to the row's linked group through `write_rating`, the
write `rate` uses, tag writes included. A member holding anything but `sent` keeps it,
so a rating the user gave meanwhile stands. A failure is logged and held in the status line as
`tag-write-rating-failed` with the track's title and the plugin's message, the line a
failed tag write shows.

A switched-off plugin has no host, so a rating given to one of its rows where it still
shows, like the queue, stays in rox until the plugin's next refresh replaces it.

## Plays

A source that declares `plays` is told about its tracks as they play, by the scrobbler's
own events. `follow_plays` (`rox-services/src/sources.rs`) subscribes to `Started` and
`Crossed`, and `report_play` sends a plugin row to `plugin_plays::report`
(`rox-services/src/plugin_plays.rs`) and a music server's row to that server. `Started`
becomes `source.playing {key}` and `Crossed` becomes `source.played {key, started}`, with
the Unix time the watch stamped when audio first moved.

The scrobbler emits both only while scrobbling is on and the track passes `may_scrobble`,
which for a plugin row is the manifest's `scrobble` and the record's Scrobble Plays. So
`plays` rides that switch and has none of its own, and `report` checks only that the
running manifest declares `plays`. `Started` needs the track in the library for its tags,
so a row rox can't resolve gets `source.played` alone.

The rules are the music server's. Each call runs on the background executor with the
listing timeout, its answer is dropped, and a failure is a `warn` in the log. Nothing is
shown per track. Nothing is queued or retried either: a plugin that's down or a call
that fails loses that play on the service, the way a server that's offline does, while
rox's own listen is recorded all the same. A retry after a timeout would also count a
play twice on a service that did take it, since the request carries no id to tell them
apart.

## Panels

Contract capability `panels` (WT-P9). Every running plugin is listed under Add Panel >
Plugins with an External Sources panel on its own source (`browser_preset`,
`rox/src/panel_catalog.rs`), whatever its manifest says. `capabilities.panels` adds
more: each entry is a name and a `preset`, a dock `PanelState` with `PanelInfo::Panel`,
the same dump a saved panel preset holds (`DeclaredPanel`, `rox-plugins/src/manifest.rs`).
Nothing executes. The manifest check holds the shape; whether the kind exists is the
app's call, since only the app has the catalog. `plugin_preset_for` skips a kind this
build lacks rather than refusing the plugin, so a plugin written for a later rox still
runs.

`running_plugins` (`rox-services/src/plugins.rs`) reads the host table, so a plugin
lists only while it's switched on and approved, and none list with plugins off.
`plugin_sections` builds each plugin's entries, External Sources first, keyed by the
declared name or, for External Sources, the blank name no declared panel can have
(`BROWSER_ENTRY`). A declared `source browser` takes the External Sources slot instead
of listing a second time, and any after the first are dropped (`plugin_entries`). Each
is a `PanelPreset` with `owner` set to `plugin:<id>`. They're
built at open time and kept out of `CATALOG`, since their labels are the plugin's own
text rather than message keys.

A plugin with nothing declared is one entry; one with declared panels branches.

| Picker | Shape | Code |
| --- | --- | --- |
| Add Panel, a composite's slot picker | Plugins > plugin, or Plugins > plugin > entry | `panel_presets::plugins_submenu` |
| Panels menu, in the menubar and the menu panel, in design mode | Plugins > plugin, a branching plugin's entries each trailing its name | `MenuEntry::PluginsSubmenu` |
| New Window from Panel, same two | a Plugins group after the catalog's, same rows | `plugins_group`, `workspace/menubar.rs` |
| The macOS menu bar | Plugins > plugin, or Plugins > plugin > entry | `plugin_items`, `workspace/native_menu.rs` |
| An empty window's panel list | a Plugins section of single-entry plugins, and a section per branching one | `workspace.rs` |

Renderers follow Plugins in each of these, one row per renderer that's approved and switched
on (`renderer_entries`, `panel_presets::renderers_submenu`, `renderers_group`).

The hand-built flyouts go two levels deep and number their rows for the keyboard, so
there a branching plugin's entries sit in the one run instead of nesting a third level
(`plugin_panels`). A pick resolves the entry again by plugin and key (`plugin_preset`),
so a plugin stopped since the menu opened picks as a no-op. The macOS bar is a snapshot,
so `plugins::after_apply` rebuilds it after every apply.

`owner` lives on `PanelChrome`, flattened into every config, so it survives a dump and a
restore. It reads `plugin:<id>` for a renderer too, so where it sits says the kind: a
canvas target's and the Renderer panel's name a renderer, any other names a plugin.
`WorkspaceBundle::from_settings` fills `requires` with each as `<kind>/<id>` across the
layouts, panel presets and backdrop (`required_plugins`, `rox-core/src/settings.rs`),
and the apply card reads them from the layouts again and names the ones not running
(`required`, `rox/src/workspaces.rs`). A plugin panel is a core kind, so it restores
without its plugin; only a kind the binary doesn't have comes back as the dock's
`InvalidPanel` stand-in (`PanelRegistry::build_panel`, `rox-dock/src/panel.rs`).

Declarative panels with plugin-defined readouts and verbs are out of scope here.

## Trust

The switch is the approving act, following the shader gate's rule that only a direct
user action approves code to run. There's one gate and no second dialog behind it.

Approved hashes are stored in `session.json` as `approved_plugins`, `<kind>/<id>` to hash, next to
the shader approvals (`plugin_approved` and `approve_plugin`,
`rox-core/src/settings.rs`). They're machine-local, so a copied settings file
doesn't carry someone else's trust decision, and a renderer's approval never counts for a
plugin with its id. What rox remembers about a plugin is its
`PluginRecord` in `accounts.json` (`settings.rs`), keyed by its `kind` and `id`: the switch, the label, the
hash and manifest at the last approval, the scrobble, lyrics, tag lookup and artist info
choices, the kept collections and the config.

Switching a plugin on checks the folder's current hash against the machine's approval
(`switch_plugin`, `rox/src/settings/window/plugins_page.rs`). The same hash switches on
with no card. Any other hash opens the enable card, built from the folder as scanned
when the switch was pressed, so what gets approved is what the card showed. Only a
pointer click on the card's Switch On confirms it: Enter on the card does nothing, a
focused Switch On ignores Enter and Space, and Escape cancels (`switch_on_button` and
`card_key`, `rox/src/enable_card.rs`; ADR 35, amended 2026-12-03). Confirming writes the
approval and the record (`approve`, `rox-services/src/plugins.rs`).

Whenever the folders, the records or the approvals change, a switched-on plugin whose folder no longer
matches its approval is switched off (`apply`, `plugins.rs`). Its row reads
"Changed on disk". Switching it on again opens the card with the manifest diff against
the one approved last time (`changes`, `plugins.rs`): capabilities added or
dropped, programs added, the scrobble declaration turned on or off, a changed entry, and
a provider domain declared since, even inside a `providers` block already approved
(`Change::ProviderAdded`). The card lists them at its top, each marked New, Removed or
Changed. With none of those, the card says the manifest changed in nothing it asks for when
anything else in it did, like the description or the version, and says the files changed
when the manifest says the same and the hash differs from the one last approved (`since`,
`plugins.rs`). The hash is one digest over the whole folder, so the card can't name the
file. With the hash the same as last time, as after a settings file copied from another
machine, it says neither.

Developer mode is a per-plugin toggle for its author, an icon button beside a
switched-on plugin's switch (`plugin_row`, `rox/src/settings/window/plugins_page.rs`). It's
an in-memory set in `rox-services/src/plugins.rs` (`DEVELOPING`), never saved, so it
ends when rox quits, and switching the plugin off or removing it clears it. Before
`apply` looks for changed folders, `redevelop` approves each switched-on plugin in the
set whose folder loads and whose manifest equals the last approved one exactly, as JSON,
so only its other files moved (`since` answering `Files`; `redevelops`). The host then
restarts on the new hash like any re-approval. Any change to the manifest falls through
to the usual switch-off and card: a new capability, program or entry, and also a dropped
program, a changed label, settings schema, panel, description or version, none of which
the card's diff names. A folder that hashes as the approved one and still isn't approved
on this machine, as after a settings file copied from another, goes to the card too. A developing plugin whose folder stops loading
keeps its switch rather than being switched off, since it can't run either way.
Turning the toggle on is the direct user action that approves the saves that follow.

A first approval of a manifest that declares scrobbling turns Scrobble Plays on, since
the card just said so. A user who turned it off keeps it off across re-approvals that
don't change the declaration.

The Plugins page's copy, in English, for finding each string in the other locales:

| Where | English |
|---|---|
| Page intro | A plugin is a .roxp file in the plugins folder, or a folder while you're writing one. Nothing in it runs until you switch it on, and one that changes on disk switches off until you switch it on again |
| Buttons | Install, Reveal Folder, Rescan, Plugin Guide |
| After Install | Installed { $name }. It stays off until you switch it on |
| Empty page | No plugins yet. Install one, or drop a .roxp into the plugins folder |
| Row status | Under the name, after the version and the tier: Missing, Failed, Changed on disk, Stopped after repeated crashes, Needs { $programs }. A row that's simply on or off says nothing there, since its switch shows which |
| Under a failed row | This plugin can't run |
| Card head | The kind, Plugin: { $roles } (Source, Panels, Providers), over the name and the byline, beside a tile as tall as those lines. A renderer's line on where it draws sits under the head at the card's edge. `rox --check` prints the card's title, Switch on "{ $name }"? |
| Author's panel | From the author, over the package's screenshots and description, on a surface of its own |
| Card banner | It runs as a program on this computer with your permissions. rox doesn't sandbox it. / It can read and change your files, use the network, and reach your desktop and the other programs you run. A plugin that asks for the sandbox reads [the sandbox's](#the-sandbox) banner instead. |
| Card, description | From the package, then the manifest's description, folded behind More / Less after four drawn lines, only when that hides three lines or more. The fold ends on a sentence that closes in its last two lines, or on a word with dots |
| Card rows | Each a label over a clause: Source, Scrobbling, Lyrics, Favourites, Ratings, Menu actions, Panels, Providers, Program |
| Card, source | Adds { $label } as a source: rox browses, searches, syncs and plays it through the plugin. |
| Card, scrobbling | Asks to scrobble what it plays. |
| Card, lyrics | Offers lyrics for its tracks. rox only asks once you switch them on. |
| Card, providers | Offers { $domains } for any track in your library. rox only asks once you switch each on. (`$domains` from lyrics, tag lookup, artist info) |
| Card, actions | Adds to rox's menus: { $actions } |
| Card, panels | Adds these to Add Panel, made from rox's own panels: { $panels } |
| Card, programs | Uses { $program }, found on this computer. / Uses { $program }, which isn't on this computer's PATH. |
| Card, re-approval | Changed since you last switched it on, at the top / Its manifest changed, though not in anything it asks for: its description, version or another detail. / The manifest says the same as last time. Files in the plugin changed. |
| Card, changes | Each marked New, Removed or Changed: Capability: { $name } / Program: { $program } / Scrobbling what it plays / Starts a different way / Action: { $label } / Offers { $domain } for your library |
| Card button | Switch On |
| Page switch | Enable Plugins: Let the plugins in the plugins folder run. Each one still has its own switch below, and runs as a program on this computer with your permissions unless its row says it's sandboxed |
| Favourites switch | Sync Favourites: A heart on a plugin's track also favourites it on the plugin's service, for plugins that offer it. Hearts from before you switch this on stay where they are and show half filled until you click them |
| Card, favourites | Can favourite its tracks on its service once you switch on Sync Favourites. |
| Card, ratings | Ratings on its service: Its tracks show the rating its service holds, and a rating you give one is saved there. |
| Card, plays | Plays on its service: It's told when one of its tracks starts and when it counts as a play, while Scrobble Plays is on for it. |
| Under a switched-on plugin | Scrobble Plays, Lyrics, Tag Lookup, Artist Info, Synced Collections, Sync Now, The last sync failed |
| Lyrics switch, by what the manifest declares | `source.lyrics`: Ask this plugin for its tracks' lyrics before the lyrics providers. Offered because the plugin answers them / `providers.lyrics`: Include this plugin's sheets when rox looks up lyrics for any track. Offered because the plugin answers them / both: Ask this plugin first for its own tracks, and include its sheets when rox looks up lyrics for any other. Offered because the plugin answers them |
| Tag Lookup switch | Include this plugin's matches when you look up a track's tags. Offered because the plugin answers them |
| Artist Info switch | Ask this plugin about an artist first, and let the artist providers fill in what it leaves out. Offered because the plugin answers it |
| Developer mode tooltip | Developer mode: until rox quits, a change to this plugin's folder is approved on its own and restarts it. A change to its manifest still switches it off |
| Pack tooltip | Pack into a .roxp to share |
| After Pack | Packed into { $path } |
| Nothing kept | Nothing synced yet. Switch sync on for a collection in the plugin's source browser |
| Remove tooltip | Remove its tracks and settings, and switch it off / a Missing plugin: Remove its tracks and settings |
| Remove title | Remove "{ $name }"? |
| Remove body | Its tracks, synced collections and settings go, and it switches off. It stays installed and listed here. |
| Remove body, Missing plugin | Its tracks, synced collections and settings go. It's already gone from the plugins folder, so it won't show here again. |
| Uninstall tooltip | Uninstall and move its files to the system trash |
| Uninstall title, button | Uninstall "{ $name }"? / Uninstall |
| Uninstall body, folder | Its tracks, synced collections and settings go, and its folder moves to the system trash. |
| Uninstall body, package | Its tracks, synced collections and settings go, and its .roxp file moves to the system trash. |
| Uninstall body, after either when its data folder exists | The files it saved stay in { $path }. |
| Uninstall failed, over the OS's reason | Its files couldn't be moved to the trash, so it's still installed |

The keys are `settings-plugins-*` in `crates/rox-i18n/locales/*/rox.ftl`. The manifest's
own text shows in its author's language, except what its `translations` carry for
config fields and actions ([Translations](#translations)). The name, description and
source label are never translated.

The gate doesn't defend the machine against local software. Anything that can write the
plugins folder can write `session.json` too. It makes sure nothing runs that the user
didn't switch on, and shows what a plugin declared before any of it runs.

## What a plugin can't do

- Run code in the UI or draw anything.
- Process audio or hook the engine. A plugin hands over container bytes and decoding
  stays in rox, so nothing a plugin does reaches the decode thread's DSP or the output
  callback.
- Hand rox a URL to fetch. A service's URLs expire, can point at a different encode each
  time, and are often segmented; bytes make all of that the plugin's problem, and rox
  never fetches an address a plugin chose.
- Call rox, or connect to the control socket. The socket authenticates by filesystem
  permission and can't tell a plugin from `roxctl`. The pipe needs no identity: rox
  spawned the process.
- Write into its own folder without switching itself off.
- Scrobble without declaring it, or record through capture.

A plugin that doesn't ask for the sandbox does run with the user's permissions, its own
network and its own filesystem access, and the enable card says so. One that asks gets
what [The sandbox](#the-sandbox) lists.

## The example

[`examples/plugins/tones`](../../examples/plugins/tones/) is a source that makes its own
audio: sine tones and triads, each generated as a 16-bit mono WAV at 44.1 kHz the first
time it's opened, with its length known up front. It needs no network, no service and
no program beyond Python 3's standard library, and it declares `"sandbox": {}`, so it runs
confined with no network. It demonstrates two collections, paged
browsing and syncing with a token, search by name, a `null` cover, a config field, a
thread pool so reads never wait on searches, and exiting on stdin EOF.

With `fields` and `sort` in `hello`'s features, a collection's pages carry a Hertz field,
each track's lowest pitch, marked as one it sorts by, and offer `title` and `duration`.
Tones applies the whole order it's sent and echoes it. Chords applies only the first
level and echoes that one, so rox finishes the rest itself. A host without those
features gets the pages it always did.

Every tone and chord is built from whole numbers of hertz and lasts a whole number of
seconds, so it ends on a whole cycle and two tones played back to back join without a click.
`crates/rox-plugins/tests/tones.rs` runs the example against the real host: the folder
loads and hashes the same after running, `hello` answers, browse lists both collections,
a sync pages and then answers unchanged, a full read decodes to the frame count the
track's duration states, and a sort comes back applied and echoed, the first level alone
on Chords. `a_running_plugin_is_sent_an_order_once_its_place_offered_one`
(`rox-services/src/plugins/tests.rs`) runs it through the services: the first page is sent
no order and says what the place takes, the next is sent it, and an order led by a key the
place doesn't take isn't sent. The tests skip when no Python interpreter resolves.

[`examples/plugins/lyrics-folder`](../../examples/plugins/lyrics-folder/) only provides:
it declares `providers.lyrics` and no source, and answers `provider.lyrics` from the
`.lrc` files under a folder its one config field names. It matches on the file's
`[ar:]` and `[ti:]` tags, or on an `Artist - Title` file name without them, folded the
way rox's `normalize` folds, and sends `confidence` 1.0 only for a match by tags. It
reads nothing outside that folder and writes nothing at all. It runs sandboxed and
reads that folder through `"read": ["config:folder"]`, its field declared
`"format": "folder"` ([A folder the user picks](#a-folder-the-user-picks)). Its row on the Plugins page
carries a Lyrics switch and no library or synced blocks, and it adds nothing to Add
Panel. `crates/rox-plugins/tests/lyrics_folder.rs` runs it against the real host
with a scratch folder holding one word-timed sheet: the manifest loads with no source,
the folder hashes the same after a run, a tagged match answers with its hint and its
word tags intact, and a miss answers an empty list.

Two tones queued back to back play gaplessly through the engine. This was measured on the
position clock, which counts only frames the output actually played: a gap plays silence
the clock doesn't count (`fill`, `rox-playback/src/output.rs`), so it would show as wall
time pulling ahead of position. In a debug build on an Apple Silicon Mac, output at
48 kHz with crossfade off, the next tone opened from its pre-open in under a millisecond,
and wall time and position stayed within 16 ms of each other across the boundary, with
position ahead rather than behind. The same two tones played as local WAV files measured
the same to half a millisecond, so the plugin path adds nothing at the boundary. Nobody
listened to it. That confirms, for WAV at least, ADR 30's inference that a plugin with
only decoded samples can serve them in a container the engine reads.

## Reference

The host is `crates/rox-plugins`: `manifest.rs` (the manifest, `SUPPORTED_API`, the
entry and the interpreter table), `hash.rs` (the folder hash), `loader.rs` (the scan and
the folder watch), `wire.rs` (framing, the typed results and the caps), `process.rs`
(spawn, stderr, the process group and the job object), `env.rs` (the environment a
package starts with and `ROX_PLUGIN_ENV`), `sandbox.rs` (the sandbox and a plugin's
profile and asks, its network namespace and a picked folder's grant), `hosts.rs` (the
host list's grammar, address classes and refusals), `proxy.rs` (the proxy a host list
reaches the network through), `host.rs` (one plugin's process,
calls, timeouts, crashes and shutdown) and `stream.rs` (reads by offset with read-ahead).
Its tests are `tests/echo.rs` against the fixture in `tests/fixtures/echo/`,
`tests/tones.rs` against the tones example and `tests/lyrics_folder.rs` against the
lyrics-folder example.

The services side is `crates/rox-services/src/plugins.rs` (the host table, apply and
approval, browse, search, sync, pick, covers, the opener and the pre-open), with
`sources.rs` (`live_ids`, hiding and departing rows), `lastfm.rs` (the scrobble gate),
`plugin_favourites.rs` (Sync Favourites and the half heart),
`plugin_ratings.rs` (`source.rate`, its rollback and the ratings refresh),
`plugin_plays.rs` (`source.playing` and `source.played`),
`plugin_criteria.rs` (parsing and holding results to search criteria),
`unknown_resolver.rs` (filling queued Unknown rows),
`lyrics.rs` (`PluginLyrics`, the lyrics gate), `enrichment.rs` (the lyrics and tag
lookups with the switched-on plugin providers joined in), `artists.rs` (the artist
sheet's overlay),
`openers.rs` (the opener slot) and `thumbs.rs` (covers through the plugin). Records and
approvals are `PluginRecord`, `SyncedCollection` and `approved_plugins` in
`crates/rox-core/src/settings.rs`. The library side is `crates/rox-library/src/members.rs`
(rows by membership), `locator.rs` (`Locator::Plugin`), `cue.rs` (`PLUGIN_PREFIX`,
`Origin::Plugin`) and `store.rs` (`locators_for`). The engine side is
`crates/rox-playback/src/plugin.rs` (`Opener`, `PluginSource`, recovery, live streams)
and `download.rs` (whole-track download). The UI is
`crates/rox/src/settings/window/plugins_page.rs` (the Plugins page and the enable card),
`crates/rox/src/package_card.rs` (the head, the author's panel and the rows every
package card is built from),
`application_page.rs` (Enable Plugins), `crates/rox/src/previews.rs` (the thumbnails,
the strip, the viewer and the screenshot capture), `crates/rox-panels/src/source_browser.rs`
(the External Sources panel), `crates/rox/src/panel_catalog.rs` (`plugin_sections`) and
`panel_presets.rs` (`plugins_submenu`).
