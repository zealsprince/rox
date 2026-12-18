# Plugins

A plugin brings a source from outside rox into the library: rox browses, searches,
syncs and plays it through a program the plugin supplies. A plugin is a manifest and
that program, shipped as one `.roxp` file or kept as a folder while you write it. rox
starts the program as a subprocess and speaks newline-delimited JSON-RPC 2.0 with it
over stdin and stdout.

rox doesn't ship plugins for streaming services. Three examples are there to copy, all on
nothing beyond Python 3's standard library, and all three run in [the sandbox](#the-sandbox)
asking for only what they use. [`examples/plugins/tones`](examples/plugins/tones/)
generates sine tones and chords, so it asks for nothing, and it's the place to start.
[`examples/plugins/internet-archive`](examples/plugins/internet-archive/) browses the
Internet Archive's freely licensed netlabel releases, uses every optional part of the
protocol and lists the computers it reaches. [`examples/plugins/lyrics-folder`](examples/plugins/lyrics-folder/)
is no source at all: it answers lyrics for any track in the library from a folder of
`.lrc` files, the one folder the user sets in its settings.

A renderer is a different kind of package: a program that draws the picture in a Renderer
panel or a render target on a canvas, fed the music's signals. It's built the same way
under names of its own, a `.roxr` file with a `renderer.json` manifest in the renderers
folder. It lists on the Renderers settings page with a switch of its own, Enable Plugins
doesn't affect it, and it speaks a wire of its own.
[README_RENDERERS.md](README_RENDERERS.md) covers installing and writing one, and
[`examples/renderers`](examples/renderers/) has two to copy.

This guide covers plugin API version 1, the only one the host supports.

## Installing one

1. Turn on Enable Plugins at the top of Settings > Plugins.
2. Press Install on the Plugins page and pick the plugin's `.roxp`. The page lists it
   with its switch off. Installing runs nothing.
3. Switch it on. The first time, a card shows what the plugin declares and which
   programs it runs, and asks you to confirm.

A `.roxp` dropped into the plugins folder installs the same way. Reveal Folder opens
that folder, creating it the first time.

To update a plugin, install its new `.roxp`. It replaces the old one, and the plugin
switches off until you switch it on again, when the card shows what changed.

The plugin then shows up under Add Panel > Plugins, which opens the External Sources
panel on its source. The checkmark that shows when you hover a collection, Keep in the
Library, syncs it into the library. Playing or queueing a track plays it without adding
it; the checkmark on a hovered track, or Add to Library in its menu, keeps it. A check
stays lit while its collection or track is in the library. Library, beside the panel's
search box, lists what the plugin has put there, its kept collections and the tracks
added one at a time, without asking the plugin.

Remove, the X on the Plugins page, drops the plugin's tracks, synced collections,
settings and approval, and leaves it installed and switched off. Uninstall, the trash
can, does the same and moves its `.roxp` or its folder to the system trash. What the
plugin wrote to its data folder stays either way.

## Trust

A plugin runs in a sandbox, the one a renderer runs in, and reaches only what its
manifest asks for. One that asks for nothing gets its own folder, a data folder and
the system's libraries, and nothing of yours. The enable card says what it runs as
before anything runs: the plugin's description first, set apart under "The author's
description", then rox's banner with each ask as a row under it. Each thing the manifest
declares is a row under "What it adds to rox": the source, scrobbling, lyrics,
favourites, menu actions, panels and providers. Every program it names is a row under
"Programs it uses", with whether that program was found.

A plugin can ask to run unconfined instead, with your permissions, and the card says so
in its strongest banner. That's the exception: see [Running unconfined](#running-unconfined).
[README_RENDERERS.md](README_RENDERERS.md#the-sandbox) describes the sandbox from a
renderer's side.

### The sandbox

A plugin whose manifest says nothing about it runs sandboxed. Writing it out reads the
same, and is the clearest way to say a plugin needs nothing past it:

```json
"capabilities": {
  "source": { "label": "Tones" },
  "sandbox": {}
}
```

Sandboxed, it reads and runs its own folder, writes its `data_dir` and a home folder rox
makes for it, and uses the system's libraries and programs. It can't:

- read your files or rox's data
- reach rox's process or signal it
- open a unix socket, so it never reaches the session bus or the display
- use the network

The card's banner and the plugin's row on the Plugins page both say it's sandboxed.

It asks for more under `sandbox`, and the card names each ask:

```json
"sandbox": { "network": ["api.example.org"], "read": ["library", "config:lyrics_dir"] }
```

- `network` is either a list of the computers it reaches, which is what most plugins
  want ([Reaching the network](#reaching-the-network)), or `true` for any computer on
  any port, TCP and UDP, this machine's included. Either way it gets what name lookups
  and TLS read under `/etc`.
- `read` takes `library` (every folder in rox's library when the plugin starts), `music`,
  `pictures`, `videos`, `documents` and `downloads`, and `config:<key>` for the folder
  the user sets in one of its config fields ([A folder the user picks](#a-folder-the-user-picks)).
  Each is read-only. A name this rox doesn't know is skipped.

With an ask, the banner's first line says what it reads and what it reaches. Where this
system can't hold a host list, the banner says any computer. Each ask gets a row of its
own on the card.

Under the network's row, one line says what the plugin could send to the computers it
reaches. Each part of the manifest adds to it:

| The manifest has | The line adds |
|---|---|
| `library` under `read` | what's in the library's folders |
| `music`, `pictures` or another named folder under `read` | what's in those folders |
| `config:<key>` under `read` | what's in the folder the user picks in its settings |
| config fields | what the user enters in its settings, passwords named when a field has `"format": "password"` |
| `source` | what the user opens, searches for, plays and keeps in it, and the artist and title of songs not in the library that rox looks for there |
| a source action with `params` | what the user fills in when they run it |
| a lyrics or tag provider | the artist, title, album and length of the tracks rox looks up, while that switch is on |
| an artist provider | the artists a Biography panel shows, while its switch is on |
| anything | the paths of its own folders, which can show the user's name |

Declare only what you use.

What changes for the plugin:

- `HOME`, the XDG folders and `TMPDIR` point into its home folder,
  `<data>/plugin-home/<id>/`, and its temp folder is emptied at every start. Keep what
  has to last in `data_dir`. Nothing in your real home is reachable, so a library that
  reads config there finds none.
- The display, session bus and runtime folder variables aren't set. A plugin can't open
  a browser, show a notification or keep a token in the keyring. rox opens a page in the
  user's browser for it: a `notice` with a `link`, an action's outcome with a `link`, or
  `source.link`, each opened when the user clicks.
- A program it runs from outside the system's folders and its own folder, like one under
  your home, starts only when the manifest lists it in `programs`. Each listed program's
  install is granted read and run, the card names its paths, and a program at another
  path asks again. One it doesn't list doesn't start.
- A system that answers name lookups through a cache on a unix socket, as NixOS does,
  can't be asked, so glibc sends the lookup to the servers in `/etc/resolv.conf` itself.

#### Reaching the network

A list under `network` names every computer the plugin talks to, and rox holds it to
them:

```json
"sandbox": { "network": ["api.example.org", "*.cdn.example.org", "http://radio.example.net:8000"] }
```

An entry is a host, never a URL:

| Entry | Reaches |
|---|---|
| `api.example.org` | That name, on port 443. |
| `api.example.org:8443` | That name, on that port. |
| `*.cdn.example.org` | Any one name directly under `cdn.example.org`, like `n12.cdn.example.org`, for services that number their hosts. Not `cdn.example.org` itself, and not `a.b.cdn.example.org`. |
| `http://radio.example.net:8000` | That name and port over plain HTTP, port 80 unless written. The card says it's unencrypted. |
| `203.0.113.7:8000`, `[2001:db8::7]` | That address. One in a private range, like `192.168.1.20`, is shown as a computer on your own network. |

Names are lowercase, two labels or more, an international name in its `xn--` form. A
manifest is refused for an entry that's a URL with `https://` or a path, a single label,
`*.org`, a wildcard anywhere but the front, an IPv6 address outside brackets, a port
outside 1 to 65535, the same host twice, more than 32 entries, or an empty list. This
computer (`localhost`, `127.0.0.1`, `::1`), link-local addresses and the cloud metadata
address `169.254.169.254`, multicast and the reserved ranges can't be listed at all.

The plugin runs in a network of its own with nothing in it but rox's proxy, and the
proxy is its one way out. Its own sockets reach nothing else: the kernel turns away a
connection to any other address or port, and a name lookup has no server to ask. The
proxy takes `CONNECT host:port`, and a plain HTTP request for an entry written with
`http://`. It checks the host and port against the list, resolves the name itself and
connects to the address it checked, so a listed name that resolves to your router or a
service on your own network is refused rather than reached. It never decrypts anything:
TLS is between the plugin and the host. Tunnels with nothing moving for two minutes are
closed, and the proxy goes when the plugin does.

A refused connection answers `403 Forbidden` with the reason in its body, so the plugin's
HTTP library raises an error naming it. rox logs `plugin <id>: proxy refused
<host>:<port>: <reason>`, and the plugin's row on the Plugins page lists what it tried
to reach and why it was turned away, so you can see it without the log.

rox sets these for a plugin with a list:

| Variable | Value |
|---|---|
| `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY`, each in lower case too | `http://127.0.0.1:3128` |
| `ROX_PROXY` | The same, for code that wants rox's proxy whatever else is set |
| `NODE_USE_ENV_PROXY` | `1`, so Node's `fetch` reads the variables above |

`NO_PROXY` and `no_proxy` are removed. The address is the proxy's inside the plugin's
own network, so nothing else on your computer can reach it.

Most HTTP clients read those variables and send the host's name in `CONNECT` without
looking it up: Python's `urllib`, `requests` and `httpx`, Go's `net/http`, Rust's
`reqwest`, curl, and Node 24's `fetch` with `NODE_USE_ENV_PROXY`. Python's `http.client`
doesn't, and needs `set_tunnel`:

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

The Internet Archive example uses exactly this for its streams. A client that ignores the
variables, UDP, QUIC and a helper program with no proxy support reach nothing with a
list. A plugin that needs those asks for `"network": true`, and the card says it can
reach any computer.

#### A folder the user picks

A plugin that reads a folder the user names, like a folder of lyrics, declares the
config field and asks to read it:

```json
"capabilities": {
  "providers": { "lyrics": true },
  "sandbox": { "read": ["config:folder"] }
},
"config_schema": {
  "type": "object",
  "properties": {
    "folder": { "type": "string", "format": "folder", "title": "Folder" }
  }
}
```

The field has to be a string with `"format": "folder"`, or the manifest is refused. The
card's row reads "A folder you choose in its settings", with the field's title. Choosing
the folder on the Plugins page is the user's own act, so it needs no card: the plugin
restarts with read access to that folder and nothing beside it, and the line under the
field shows the path it reads. A path that isn't absolute, isn't a folder, or is your
home folder, a folder above it or inside rox's data isn't granted, and the line says
why. The plugin can't change the field: its config is written only by the Plugins page.

#### Running unconfined

`"unconfined": true` under `capabilities` runs the plugin with your permissions, as every
plugin ran before 2.0. The card's banner says it isn't sandboxed and can read and change
your files, use the network and reach your desktop, and adds "Its manifest asks to run
outside the sandbox." Its row reads Unconfined. Add-ons lists such a plugin only
behind a filter, so most people never see it. It's for what the sandbox can't hold: a
helper that needs the user's home, the keyring, the session bus or a device.

A manifest that asks for both `unconfined` and `sandbox` is refused, and so is a renderer
that asks under `capabilities` rather than under `capabilities.renderer`.

#### A plugin written before 2.0

Up to 2.0 a plugin that asked for nothing ran with your permissions. In 2.0 it runs
sandboxed with no asks, and this is what that takes from it, with the way through:

| A 1.x plugin that | Does this in 2.0 |
|---|---|
| Reach the network | List the computers under `network`, or ask for `"network": true`. |
| Open a browser to sign in | Send a `notice` with a `link`, or answer an action with one: rox opens it when the user clicks. A device code or a token the user pastes into a config field both work. A sign-in that waits for the browser on a local port doesn't, since nothing outside reaches the plugin's network. |
| Keep a token in the keyring | Keep it under `data_dir`, or in a `"format": "password"` config field. Neither is encrypted on disk. |
| Keep config or a cache under your home | `HOME` is its own home folder, which stays between runs, and `data_dir` is for what has to last. |
| Read a folder the user named | Ask for it with `config:<key>`. |
| Run a program from under your home | List it in `programs`. |

A 1.x plugin you switched on keeps its switch and runs sandboxed. Its next card, when it
updates, says so.

The approval records the tier the card read out, every ask in it, and what this system's
kernel can and can't hold. A manifest that asks for more, and a system that can enforce
more or less than it could, each switch the plugin off until you say yes again. A
changed host list is a change too. On a system rox can't sandbox, a
plugin shows a card that says it will run with your permissions here, and its
row reads Not sandboxed on this system. One approved as sandboxed never runs unconfined:
if the sandbox can't be applied, it doesn't start. Where the kernel can't give a plugin
a network of its own, its card lists reaching computers it doesn't list as something
this system can't stop.

#### On macOS

A plugin runs sandboxed on macOS as well, held to its package, its home and data folders,
the folders it asked to read, and the network it asked for. A list of hosts is held by
the same proxy with the same variables. macOS has no network of its own to give a
plugin, so the proxy listens on a port of your computer that rox picks at each start,
and that port is the one address the plugin's sockets reach. Read the address from
`ROX_PROXY` or the proxy variables, since it's never `3128` there. Another program on
your computer can connect to that port while the plugin runs, and the proxy takes it to
the listed hosts and nowhere else.

Switching a plugin on approves exactly the files in it, by a SHA-256 hash over every
file in its package or folder. A package hashes the same as the folder it was packed
from. The approval is stored per machine, so a copied settings file doesn't bring
someone else's trust decision along. When any file changes, or a new version of the
package replaces the old one, the plugin switches off and its row reads Changed on
disk. Switching it on again shows what changed in the manifest since the last
approval: capabilities added or dropped, new programs, the scrobble declaration, a
different entry, a provider newly offered.

Some things about the hash matter when you write a plugin:

- A write into the plugin's own folder changes its hash and switches it off. Write
  only under the `data_dir` that `hello` hands you.
- Editing your own plugin changes its hash too. [Developer mode](#developer-mode)
  approves those edits for one session.
- A symlink anywhere in the folder refuses the plugin, and so does a plugin folder
  or a `.roxp` that is itself a symlink. So does a file name that isn't UTF-8.
- A `_rox/` folder at the top of a plugin is reserved. A plugin folder holding one
  doesn't load, Pack refuses it, and a package's `_rox/` entries are never unpacked.
- `.DS_Store`, `Thumbs.db` and `desktop.ini` are left out of the hash, since the OS
  writes them. `__pycache__` is hashed, because Python would run a planted `.pyc`.
  rox sets `PYTHONDONTWRITEBYTECODE=1` for every plugin so a Python plugin's first
  import doesn't write one.
- A program the plugin ships under `bin/` is hashed like every other file. Replacing
  one there switches the plugin off until it's approved again, the same as editing
  the script or manifest.

The gate doesn't defend against other software on the machine: anything that can
write the plugins folder can write rox's settings too. It makes sure nothing runs
that the user didn't switch on, and shows what a plugin declares before any of it
runs.

## The plugins folder

```
<data>/plugins/<id>.roxp            an installed package
<data>/plugins/<id>/                a plugin as a folder, the way you write one
    plugin.json
    <entry and anything else it ships>
<data>/plugin-cache/<id>/<hash>/    a package unpacked, safe to delete
<data>/plugin-data/<id>/            where the plugin writes, created on its first start
```

Renderers keep to a folder of their own beside it, `<data>/renderers`. A renderer put in
`plugins`, or a plugin packed as a `.roxr`, is refused with a line saying where it goes.

`<data>` is rox's data directory, or `rox-data` beside the executable in portable
mode. rox reads every subfolder and every `.roxp` in `plugins`, parses the manifest,
hashes the plugin and checks the programs it lists, all without running anything. A
plugin that can't load still shows on the Plugins page with the reason. A folder whose
manifest `id` doesn't match the folder's name is refused.

A package runs from a copy rox unpacks into `plugin-cache`, under the package's hash.
rox hashes that copy again on every scan and unpacks it afresh when it no longer
matches. Old copies are swept, and the whole cache is rebuilt from the plugins folder
if it's deleted.

Each id lists one plugin, and a renderer may have the same id, since each kind keeps its
ids apart. A folder holds its id ahead of any package, and of two
packages with one id, the file whose name sorts first holds it. The other one stays on
the page as a failed row that names what holds the id. Install refuses a package whose id a folder or
another package of its kind already holds.

### Making a package

A `.roxp` is a zip with `plugin.json` at its top, beside everything else the folder
holds. A `.roxp` that holds a renderer is refused. Two ways to make one:

- On the Plugins page, turn on Developer mode for your switched-on plugin folder. The
  Pack button beside it writes the folder to a `.roxp` you name. It packs only a folder
  that loads, and the package hashes the same as the folder. `roxctl plugin pack <id>
  <file>` does the same from a script.
- Zip the folder's contents, not the folder itself, and rename the zip to
  `<id>.roxp`. A zip whose manifest is one folder down is refused, and the error
  names the folder.

A zip has unix permissions only when the tool that made it stores them, and rox
takes the executable bit only from those. A package made on Windows usually has
none, so a native binary in it unpacks without its executable bit on Linux and macOS.

### Checking a package

```sh
rox --check my-plugin.roxp
rox --check my-plugin-2.roxp --since my-plugin-1.roxp
```

`rox --check` reads a `.roxp`, `.roxr`, `.roxw` or `.roxo` the way installing it does, without
opening a window or touching your data folder, and prints what it found as JSON: the
kind, the id, the card's author, version and licence, the previews it would show, and
for a plugin or a renderer its sandbox tier, what it asks for and the enable card's words
as text. It exits 1 with rox's reason when rox would refuse the file. `--since` words the
card as someone who approved the older file sees it, with what changed at the top.
`--previews <folder>` writes the pictures that passed into a new folder. An add-ons site's
build runs the same command on every file it lists.

A package the machine can't run still passes, when the only reason is that the
interpreter it names isn't installed or it has no build for this platform. The report's
`here` says which: `{"runs": false, "why": "interpreter deno not found"}`.

The card is worded for a system that holds the whole sandbox, with the programs your
manifest declares as not found. A plugin whose interpreter isn't on the checking
machine's PATH doesn't load there, so check on a machine that has it.

## The manifest

`plugin.json`, at most 256 KiB. The tones example's:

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

| Key                   | Meaning                                                                                                          |
| --------------------- | ---------------------------------------------------------------------------------------------------------------- |
| `id`                  | `^[a-z0-9][a-z0-9-]{1,63}$`. The plugin's rows are filed under it for good, so it never changes once you have users. |
| `name`, `version`     | Shown on the Plugins page and the enable card.                                                                   |
| `api`                 | The plugin API version it targets: `1`.                                                                          |
| `entry`               | Exactly one of `script` or `native`.                                                                             |
| `meta`                | `author`, `description`, `website`, `license`, `version`, all optional. The card shows the author and description. |
| `capabilities.source` | `label` names the source in rox. `scrobble` defaults to false. `icon` is optional, see [The icon](#the-icon). `radio: true` says the plugin answers [`source.radio`](#sourceradio). `links: true` says it answers [`source.link`](#sourcelink). `lyrics: true` says it answers [`source.lyrics`](#sourcelyrics). `actions` lists what it can do with its items, see [Actions](#actions). `favourites` names the pair of actions rox's heart runs, see [Favourites](#favourites). `ratings: true` says the service holds its tracks' ratings, see [Ratings](#ratings). `plays: true` says it wants to hear what rox plays, see [Plays](#plays). |
| `capabilities.providers` | `lyrics`, `metadata` and `artist`, each false by default. `true` says the plugin answers [`provider.lyrics`](#providerlyrics), [`provider.metadata`](#providermetadata) or [`provider.artist`](#providerartist) for any track in the library, not just its own. A plugin can declare providers and no source. |
| `capabilities.panels` | Extra panels listed under the plugin in Add Panel. Optional. See [Panels](#panels).                              |
| `capabilities.sandbox` | What the plugin asks for past the sandbox: `network` (a list of hosts, or `true`) and `read`. Optional: a plugin runs sandboxed either way. See [The sandbox](#the-sandbox). |
| `capabilities.unconfined` | `true` runs it with your permissions instead of in the sandbox. Optional, and never beside `sandbox`. See [Running unconfined](#running-unconfined). |
| `programs`            | Programs the plugin runs, by name. The page checks the plugin's own `bin/` folder, then Program Folders, then PATH, and reports each name as found or missing. Outside the sandbox rox doesn't enforce the list. A sandboxed plugin can run a program from outside the system's folders only when it's listed. |
| `config_schema`       | JSON Schema for the plugin's settings.                                                                           |

A script entry runs `<interpreter> <args> <path>` from inside the plugin folder.
`args` is optional: a list of up to 32 strings, each up to 256 characters, passed in
order before the path, with no shell in between. The card shows the whole line they
make, and a changed list asks for approval again, as a changed file does. Every
program name, the interpreter included, is looked up in the plugin's own `bin/`
folder first, then the folders in Program Folders (Settings > Plugins, and beside
Convert's ffmpeg row on the Integrations page), then PATH.

On Windows, `python3` tries `py -3`, then `python3`, then `python`. Elsewhere it tries
`python3`, then `python`.
rox runs each candidate with `--version` and keeps it only if it prints a Python 3
line within a few seconds, which skips the Microsoft Store's placeholder and rules
out a `python` that's actually Python 2. The `py` launcher is asked which Python it
would run, and rox starts that Python directly, checked the same way. `node` tries `node` with no version check.
Any other name is looked up as written, with Windows' executable extensions tried
before the bare name, so a launcher can ship as `bin/run` and `bin/run.cmd`. The path has to be a plain relative path to a file in the
folder.

The plugin starts with a short list of rox's environment variables and nothing else:
the user's home, locale, time zone, temp and XDG folders, the desktop session, the GPU
driver selectors, proxy and certificate settings, and on Windows the system ones a
process needs. rox adds `PATH` as above and `PYTHONDONTWRITEBYTECODE`,
`PYTHONUNBUFFERED` and `PYTHONUTF8`. A token or key in rox's own environment doesn't
reach the plugin. The full list, with what each one is for, is under Process lifecycle
in [the plugins doc](docs/03-implementation/10-plugins.md#process-lifecycle). While
testing, `ROX_PLUGIN_ENV=RUST_BACKTRACE,MY_API_KEY` passes those names too, and rox
logs them at startup.

A native entry names a binary per platform, keyed `<os>-<arch>` with Rust's names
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

The Plugins page draws `config_schema.properties` as settings rows. It understands
`string`, `string` with `"format": "password"` (a masked field), `number`, `integer`,
`boolean`, and any property with an `enum`. A property's `title` labels the row and its
`description` shows under it. Anything else shows as raw JSON. Values are stored
in plaintext with the rest of rox's account settings. A change restarts the plugin
with the new config once the edit ends.

### The icon

`capabilities.source.icon` names an SVG in the plugin's folder, like `"icon.svg"`. The
External Sources panel shows it in its header in place of the source's name, which moves
to its tooltip. rox draws it as a mask in the theme's text colour, the way it draws its
own icons, so only its shape counts: colours are ignored, and it reads on every theme. It
should be square, and at most 64 KiB. An icon that holds an `<image>`, `<feImage>` or
`<foreignObject>` is refused, since the renderer would read the file one of those names
from disk. The icon is part of the folder hash like every other file.

### Screenshots

A package can show what it does before anyone switches it on. Put the pictures in a
`previews/` folder beside `plugin.json` and list them under `meta`:

```json
"meta": {
  "previews": [
    { "file": "previews/dark.png", "caption": "Browsing an album", "theme": "dark" },
    { "file": "previews/light.png", "caption": "Browsing an album", "theme": "light" }
  ]
}
```

They show on the package's row, on its enable card and in a viewer a click opens. The
row shows the one for the theme with a count of the rest beside it, and the card shows as
many as its width holds and a tile counting the rest. Either opens the viewer, which
steps through every one. Each picture is a PNG, JPEG or WebP of at most 2 MiB and 3840 by 2160 pixels, and rox shows
six. `theme` says which theme the picture was taken in; rox shows the one that matches
its own where it has room for one, so a pair taken in each looks right on both. A
caption is a short line, at most 120 characters.

A good one is rox with your package doing its job, at the size a person would use it,
cropped to the part that matters. 1280 by 800 is plenty: a screenshot of a whole 4K
screen is mostly empty space at thumbnail size and costs megabytes. JPEG or WebP keeps a
photo-like picture small; PNG suits flat UI.

Pack checks every picture and says which one it refused and why. The pictures are part
of the folder hash, so changing one asks for approval again like any other file.

A manifest is refused, with the reason on the Plugins page, when:

- it isn't valid JSON, is over 256 KiB, or isn't a plain file
- it has an unknown top-level key, or an unknown key inside `entry` or `entry.script`
- the `id` doesn't match the pattern, or `api` isn't a version the host supports
- `entry` names both kinds or neither
- there's no native build for this platform, the interpreter isn't on PATH, or the
  entry path leaves the folder or doesn't exist
- the icon isn't an `.svg`, leaves the folder, doesn't exist, is over 64 KiB, or embeds
  an image
- a declared panel has no name or shares one with another, has no `panel_name`, holds
  children, doesn't have `info` as `{ "panel": { ... } }`, or is a `source browser`
  whose `source` isn't the plugin's own `plugin:<id>`
- `capabilities` holds both `sandbox` and `unconfined`, or a renderer's holds either
- `sandbox.network` lists a host the grammar refuses, or `sandbox.read` names a
  `config:` field that isn't a string with `"format": "folder"`

Unknown keys inside `meta` and `capabilities` are ignored, so fields added there later
don't break older hosts. A new top-level key means a new `api` version. A plugin with
neither `capabilities.source` nor a provider loads but never starts, since those are
the capabilities the host runs.

### Translating a plugin's text

A plugin can carry the text of its settings and actions in other languages, under a
top-level `translations` key with one object per language tag. The tones example's
German:

```json
"translations": {
  "de": {
    "config": {
      "volume": {
        "title": "Lautstärke",
        "description": "Spitzenpegel jedes Tons, in Prozent der Vollaussteuerung. ..."
      }
    },
    "actions": {
      "export": {
        "label": "Als WAV exportieren",
        "params": {
          "seconds": { "title": "Länge", "description": "Sekunden jedes Tons, die geschrieben werden." }
        }
      }
    }
  }
}
```

`config` translates a `config_schema` field's `title` and `description`, by the field's
key. `actions` translates an action's `label` and its `params` fields, by the action's
`id`. A string you leave out shows as written. rox picks by the language its interface is
in: that tag, then the language alone, so `pt` covers `pt-BR`, then the string as
written. Switching rox's language rewords the Plugins page and the menus at once, without
restarting the plugin.

The plugin's name, author, licence, description, source label and panel names are never
translated, and neither is a field that `sandbox.read` names as `config:<key>`, since the
enable card names that folder. The card always shows your text as written, so a
translation can't change what it says the plugin is or asks for.

A translation is held to the rules of the string it replaces. One that breaks them, or
names a field, an action or a part rox doesn't translate, is left out and the plain
string shows, with a line on the plugin's row saying why. The plugin still loads.
`rox --check` refuses a package with one, and lists the languages a package carries and
each string beside its translations. Translations are part of the manifest, so changing
one asks for approval again like any change to it.

## Wire format

rox writes requests to the plugin's stdin and reads answers from its stdout. One JSON
object per line, UTF-8, each line at most 1 MiB. Every request has an `id`, and the
answer echoes it with either `result` or `error: {"code": n, "message": ".."}`.
`jsonrpc` is optional on answers and has to be `"2.0"` when present. `"result": null`
is a valid answer.

A plugin has to write UTF-8 and flush stdout after every line it writes, whatever
language it's in. An answer left in a buffer never arrives, and its call times out.

rox can have many requests in flight, and a plugin may answer them in any order. A
plugin that answers one at a time works, but its own playback then waits behind its
own searches. The tones example runs everything but `shutdown` on a thread pool.

Answers are parsed strictly. A result with a field rox doesn't know fails that call,
with an error naming the field. A line that doesn't parse, has a key the frame doesn't
define, or answers an id rox never sent is logged and dropped, and the call it was
meant for waits out its timeout.

An error's `code` has to be an integer, but rox reads only its `message`. That message is
shown to the user when the call was theirs (a browse, a sync, a link) and logged otherwise. The
tones example follows JSON-RPC's codes: -32601 for an unknown method, -32602 for bad
params, -32000 for anything else.

stderr is free text. Each line goes to rox's log as `plugin <id>: <line>`, cut at 4 KiB.
The log is live in the Console window (F12), and on disk at `<data>/logs/rox.log`, which
rolls to `rox.log.1` at 2 MiB. The plugin sends rox requests only to list and open the
files in the folders its card names ([Files through rox](#files-through-rox)).

### Files through rox

When `hello`'s `features` lists `files`, a plugin can ask rox for the folders its card
names, under `read` or picked in a config field. It's offered only to a plugin that has
such folders. On Windows it's the only way a sandboxed plugin reads them, since rox
writes no permission on your folders. On Linux and macOS the plugin can also open them
itself. Use the same code everywhere: ask rox when `files` is offered, and open the
folder yourself when it isn't.

The plugin writes a request on stdout with an `id` of its own, and rox answers on stdin
with the same `id`. Tell an answer from a request by its missing `method`:

```json
< {"jsonrpc":"2.0","id":"lf-1","method":"files.roots","params":{}}
> {"jsonrpc":"2.0","id":"lf-1","result":{"folders":[{"name":"config:folder","path":"/home/me/Lyrics"}]}}
< {"jsonrpc":"2.0","id":"lf-2","method":"files.list","params":{"path":"/home/me/Lyrics","after":null,"limit":500}}
> {"jsonrpc":"2.0","id":"lf-2","result":{"path":"/home/me/Lyrics","entries":[{"name":"a","kind":"folder"},{"name":"Artist - Song.lrc","kind":"file","size":1840}],"next":null}}
< {"jsonrpc":"2.0","id":"lf-3","method":"files.open","params":{"path":"/home/me/Lyrics/Artist - Song.lrc"}}
> {"jsonrpc":"2.0","id":"lf-3","result":{"how":"path","path":"/home/me/Lyrics/Artist - Song.lrc","size":1840}}
```

- `files.roots` names each folder, `library`, `music` and the rest, or `config:<key>`.
- `files.list` answers a page of a folder by name, `limit` from 1 to 1000 and 200 by
  default. Pass `next` back as `after` for the next page; it's `null` on the last.
- `files.open` answers `{"how":"path"}` on Linux and macOS, a path to open, and
  `{"how":"handle","handle":732}` on Windows, a read-only handle's value in your own
  process. Python reads one with `open(msvcrt.open_osfhandle(handle, os.O_RDONLY))`.
- `files.close` with that handle, after you close it, tells rox it's gone. 64 can be
  open at once.

Ask with a folder's path as `files.roots` answers it or as your setting holds it. Where
the two differ, a folder reached through a link or one under `/tmp` on macOS, rox takes
either and answers the real path, which is the one to open.

A path outside the folders, a missing file, a folder given to `files.open` and anything
in rox's data folder all get the same error, so the answer never says what lies outside.
Four requests can wait at once, and a fifth gets an error. The lyrics-folder example does
all of this.

## Methods

| Method           | Params                            | Answers                                          |
| ---------------- | --------------------------------- | ------------------------------------------------ |
| `hello`          | `api`, `config`, `data_dir`, `platform`, `features` | `{name, version, api}`           |
| `source.browse`  | `node`, `cursor`, `view`          | a page of entries                                |
| `source.search`  | `query`, `cursor`, `view`         | a page of entries                                |
| `source.sync`    | `collection`, `token`, `cursor`   | a page of tracks with the collection's token     |
| `source.open`    | `key`                             | a stream id and what rox needs to read it        |
| `source.read`    | `stream`, `offset`, `len`         | `{data}`, base64                                 |
| `source.close`   | `stream`                          | null                                             |
| `source.cover`   | `key`, `size`                     | `{mime, data}` with the image base64, or null    |
| `source.playing` | `key`                             | null                                             |
| `source.played`  | `key`, `started`                  | null                                             |
| `source.radio`   | `seed`, `cursor`, `count`         | a batch of tracks and where the next starts      |
| `source.link`    | `item`                            | `{url}` for its web page, or null                |
| `source.lyrics`  | `key`                             | `{text, synced}` for the track's sheet, or null  |
| `source.action`  | `action`, `items`, `params`       | an outcome, or `{job}` for work rox polls        |
| `source.job`     | `job`                             | the job's progress, and its outcome once it ends |
| `source.cancel`  | `job`                             | null                                             |
| `source.flags`   | `items`                           | `{flags}`, each item's flags now                 |
| `source.ratings` | `items`                           | `{ratings}`, each item's rating                  |
| `source.rate`    | `items`, `rating`                 | `{ratings}` as the service keeps them, or null   |
| `provider.lyrics`   | `artist`, `title`, `album`, `duration_secs` | `{candidates}`, sheets for the track, or null |
| `provider.metadata` | `artist`, `title`, `album`, `duration_secs` | `{candidates}`, tags for the track, or null   |
| `provider.artist`   | `name`, `lang`                    | a sheet on the artist, or null                   |
| `shutdown`       |                                   | null, then the plugin exits                      |

### hello

The first request, and nothing else is sent until it's answered:

```
→ {"jsonrpc":"2.0","id":1,"method":"hello","params":{"api":1,"config":{"volume":30},"data_dir":"/home/me/.local/share/rox/plugin-data/tones","platform":"linux-x86_64","locale":"en-CA","features":["notice"]}}
← {"jsonrpc":"2.0","id":1,"result":{"name":"Tones","version":"0.1.0","api":1}}
```

`config` is the plugin's settings as the Plugins page stored them, `{}` or null when
there are none. The answer's `api` has to be one the host supports, or rox hangs up.

`locale` is the language rox's interface is in, as a BCP 47 tag like `en-CA` or
`zh-Hans`. A plugin can use it for the text it writes itself: titles and lines it makes
up, errors, and action messages. Text from the manifest, like an action's label, is
translated in the manifest itself ([Translating a plugin's text](#translating-a-plugins-text)).
rox takes the locale when it starts the plugin, so a language change
reaches a running plugin the next time it starts. A host from before `locale` doesn't
send it, so a plugin treats a missing `locale` as unknown.

`features` names the optional parts of API 1 this host reads. A host from before a
feature refuses a result that uses it, so a plugin uses one only when it's listed, and
treats a missing `features` as an empty list. This host lists `notice`, `notice-link`,
`node-kind`, `node-art`, `sections`, `views`, `fields`, `tiles`, `home`,
`open-duration`, `go-to`, `flags`, `chapters`, `ratings` and `sort`.

### source.browse and source.search

Browse with `node: null` asks for the roots:

```
→ {"jsonrpc":"2.0","id":2,"method":"source.browse","params":{"node":null,"cursor":null}}
← {"jsonrpc":"2.0","id":2,"result":{"entries":[{"node":{"id":"tones","title":"Tones","subtitle":"6 sine tones","collection":true}},{"node":{"id":"chords","title":"Chords","subtitle":"4 triads","collection":true}}],"cursor":null}}
```

An entry is `{"node": {id, title, subtitle, collection}}` or `{"track": Track}`. Node
ids are non-empty. `collection: true` marks a node the user can keep in the library. A
non-null `cursor` means there's another page, fetched by sending that cursor back:

```
→ {"jsonrpc":"2.0","id":3,"method":"source.browse","params":{"node":"tones","cursor":null}}
← {"jsonrpc":"2.0","id":3,"result":{"entries":[{"track":{"key":"tone:A3","title":"A3, 220 Hz","artist":"rox","album_artist":"rox","album":"Tones","genre":"Test Tone","year":0,"disc_no":1,"track_no":1,"duration_ms":10000,"codec":"PCM","bitrate_kbps":705,"live":false}}, ...],"cursor":"4"}}
```

A Track has `key`, `title`, `artist`, `album_artist`, `album`, `genre`, `year`,
`disc_no`, `track_no`, `duration_ms`, `codec`, `bitrate_kbps` and `live`. Only `key` is
required. A field left out reads as empty, and null is refused: unknown text is `""`
and an unknown number is `0`.

`key` is opaque to rox and non-empty. It becomes the track's path in the library, so it
has to stay the same across sessions and plugin versions. A plugin that changes how it
builds keys orphans every row it made.

Search answers in the same page shape, so it can return nodes as well as tracks:

```
→ {"jsonrpc":"2.0","id":4,"method":"source.search","params":{"query":"minor","cursor":null}}
← {"jsonrpc":"2.0","id":4,"result":{"entries":[{"track":{"key":"chord:A minor","title":"A minor", ...}}],"cursor":null}}
```

A node can say what it is and carry a cover, each when `hello` listed the feature:

- `kind` (`node-kind`) is `album`, `playlist`, `artist` or `folder`, and picks the node's
  icon. Without one, a collection shows a playlist icon and anything else a folder.
- `art` (`node-art`) is a key rox passes to `source.cover` for the node's cover, like a
  track's `key`. It's opaque to rox and only has to mean something to the plugin's own
  `source.cover`. Without one, the node shows its icon in the same place, so node and
  track rows line up.

```
{"node": {"id": "album:500", "title": "Example Album", "subtitle": "Example Artist, 2019", "collection": true, "kind": "album", "art": "album:500"}}
```

An entry can also be a section, `{"section": {"title": "Albums"}}`, when `hello` listed
`sections`. rox draws it as a heading over the entries after it, and it can't be opened
or picked.

With `tiles` listed too, a section can ask for `"layout": "tiles"`. The entries under it,
up to the next section, show as a shelf: a row of covers over their titles that scrolls
sideways, the way a service's home page lays out new albums or mixes. A node on a shelf
opens on a click and a track plays on a double click, the same as their rows. Shelves
suit nodes with `art`; tracks read better as rows. Without `tiles`, the same section
shows its entries as rows. A page that's nothing but one tiles section wraps its covers
into a grid instead, so a node like a list of mixes opens as a wall of them.

```
{"section": {"title": "New albums", "layout": "tiles"}}
```

A plugin's pages can be whole screens of these. A node whose page is sections of shelves
and rows is how a service's home, its new releases or its genres reach rox.

The roots are what the panel shows before anyone searches, so a source with something to
discover, like a feed or a front page, lists it there as nodes.

A root node can mark itself the service's home with `"home": true`, when `hello` listed
`home`. rox then leaves it out of the roots and lists its page under them, paging on as
the user scrolls, so the home needs no click to open. The roots show first and don't wait
on it. The home page's fields, notice and views don't carry over, so a column the home
declares shows only when its node is opened on its own. Only the first node marked home counts, and only among the roots. The user
can turn this off in the panel's settings, and the node lists like any other.

```
{"node": {"id": "home", "title": "Home", "home": true}}
```

A track can name the nodes its album and artists open, in `go_to`, when `hello` listed
`go-to`. The source browser offers them under Go to in the track's menu. A node already
on the panel's trail is stepped back to, an album or artist page gives way to the next
one, and anywhere else the node opens on from the place shown. Each is a node in the same shape as a browse entry, and its `id` has to be one
`source.browse` answers for. `album` and `artists` are both optional, and several
artists are listed by name. The node the panel is already showing isn't offered. Sync
keeps `go_to` with the row, and so does a track the user plays or adds from the panel,
so the library's view of the source offers Go to too, and so does every other menu on
the row, like the queue's. From those, the node opens in an External Sources panel on
the plugin, a new one when none is open. A listing without `go_to` leaves
the kept one alone.

```
{"track": {"key": "t1", "title": "Example Song", "go_to": {"album": {"id": "album:500", "title": "Example Album", "collection": true, "kind": "album"}, "artists": [{"id": "artist:7", "title": "Example Artist", "kind": "artist"}]}}}
```

Either answer can carry a `notice`, a line rox shows above the entries, or on its own
when there are none:

```
← {"jsonrpc":"2.0","id":2,"result":{"entries":[],"cursor":null,"notice":{"text":"Add a cookies file in this plugin's settings to see your feeds.","kind":"setup"}}}
```

Send one only when `hello` listed `notice` in `features`. `kind` is `info`, the default,
or `setup` for a setting the plugin needs before it can
list something. A setup notice comes with a button that opens the Plugins page, where
the plugin's settings are. rox shows the notice from a place's first page and ignores it
on later ones. The text is the plugin's own and isn't translated, like the rest of what
it sends.

The user can hide an `info` notice that sits above entries, per panel. A `setup` notice
always shows, and so does any notice on a page with no entries, so say what the user has
to do with one of those.

A notice can also carry a `link`, which puts a button on it that opens a web page in
the browser, like a sign-in page the user has to visit:

```
← {"jsonrpc":"2.0","id":2,"result":{"entries":[],"cursor":null,"notice":{"text":"Sign in at https://example.com/device with the code ABCDE.","link":{"url":"https://example.com/device?code=ABCDE","label":"Sign In"}}}}
```

Send one only when `hello` listed `notice-link` in `features`. The `url` has to be an
`http` or `https` address, or the page fails. `label` names the button and is optional;
without it the button reads Open Link. The page opens only when the user clicks.

#### Views

A place's first page can offer other ways to list it, when `hello` listed `views`: a
filter or an order the service applies, like search results narrowed to albums, or
favourites sorted by artist. rox shows them as chips over the list.

```
← {"jsonrpc":"2.0","id":4,"result":{"entries":[ ... ],"cursor":"50","views":[{"id":"all","label":"All"},{"id":"albums","label":"Albums"}],"view":"all"}}
```

`views` lists up to 12, each an `id` and a `label`. `view` names the one this page is,
and has to be one of them. Picking a chip asks for the place again with that `view`, and
every later page of it carries the same `view`:

```
→ {"jsonrpc":"2.0","id":5,"method":"source.search","params":{"query":"minor","cursor":null,"view":"albums"}}
```

rox only sends `view` once the place offered views, so a plugin that offers none never
sees it. Opening a node, searching again or going up a crumb starts over with no `view`.
A collection kept in the library lists from the library, so it shows no views.

#### Fields

A page can declare columns the service knows and a track's tags don't, like a
popularity or a play count, when `hello` listed `fields`. Tracks and nodes carry their
values under `values`, by field id:

```
← {"jsonrpc":"2.0","id":4,"result":{"entries":[{"track":{"key":"t1","title":"...","values":{"popularity":78}}}],"cursor":"50","fields":[{"id":"popularity","label":"Popularity","kind":"percent"}]}}
```

A page declares up to 4 fields, each an `id`, a `label` and a `kind`: `count` (a whole
number, shown short, like 12k), `percent` (0 to 100), `date` (`YYYY-MM-DD` or a prefix of
it) or `text`. A value is a number or a string, and a value for a field the page didn't
declare fails the page. rox takes the fields from a place's first page.

The External Sources panel shows each field as a column at the right of the rows, and its
heading sorts by it: counts, percents and dates biggest first, text A to Z, rows without
a value last, each heading's rows kept under it. A sort rox does itself reads the rest of
the list first, up to 1,000 rows, since sorting one page would put the wrong rows on top. Fields stay in
the panel: a track kept in the library holds its tags and nothing from a field.

#### Sort

When `hello` listed `sort`, a place's first page can say what your service can order it
by: `sorts`, a list of key names, and `"sorts": true` on any of the page's fields. The key
names are `album_artist`, `artist`, `title`, `album`, `year`, `added`, `last_played`,
`plays`, `rating`, `duration` and `track_number`. `track_number` is disc, then track
number, and a track with no number goes last whichever way the level runs. rox drops a name it doesn't know and keeps the rest, so
you can name a key a later rox reads.

```
← {"jsonrpc":"2.0","id":4,"result":{"entries":[ ... ],"cursor":"50","sorts":["plays","year"],"fields":[{"id":"popularity","label":"Popularity","kind":"percent","sorts":true}]}}
```

rox then asks for an order with `sort`, up to 8 levels, each a `key` or a `field` with
`descending`. Every later page of the place carries the same `sort`:

```
→ {"jsonrpc":"2.0","id":5,"method":"source.browse","params":{"node":"liked","cursor":null,"sort":[{"key":"plays","descending":true},{"field":"popularity","descending":true}]}}
← {"jsonrpc":"2.0","id":5,"result":{"entries":[ ... ],"cursor":"50","sorts":["plays","year"],"sorted":[{"key":"plays","descending":true}]}}
```

Answer with `sorted`, the levels you applied. It has to be what rox sent or the start of
it: if your service orders by one thing at a time, apply the first level and echo that
one, and rox orders by the rest itself where it can. An echo that isn't the start of what
was sent counts as nothing applied, and so does no echo at all. rox sends `sort` only to a
place whose first page offered it and only levels from the start of the order that the
place offered, so a plugin that offers no sorting never sees it. Search pages take
`sorts` and `sort` the same way.

In the External Sources panel the order button lists As Listed, your own order, then the
keys the place offers or that rox can answer from what it holds, then the page's fields.
The panel remembers an order for each place, so the next time the place opens it's asked
for in that order.

### source.sync

Pages through one collection the user keeps in the library:

```
→ {"jsonrpc":"2.0","id":5,"method":"source.sync","params":{"collection":"tones","token":null,"cursor":null}}
← {"jsonrpc":"2.0","id":5,"result":{"unchanged":false,"tracks":[ ...4 tracks... ],"cursor":"4","token":null}}
→ {"jsonrpc":"2.0","id":6,"method":"source.sync","params":{"collection":"tones","token":null,"cursor":"4"}}
← {"jsonrpc":"2.0","id":6,"result":{"unchanged":false,"tracks":[ ...2 tracks... ],"cursor":null,"token":"bbeea25a853c2c83"}}
```

The first page's request includes the token from the last complete sync, and only the
first page's does. Answering `"unchanged": true` there ends the sync with nothing
written, and rox keeps the token it has. The last page, the one with a null `cursor`,
holds the new token. rox replaces the collection's tracks only after the last page, so
a sync that fails partway changes nothing. A sync still paging after 2,000 pages is
treated as a plugin looping on its own cursor and fails.

Kept collections sync when the plugin starts and on Sync Now on the Plugins page.
Between syncs they browse from the library with no plugin call, so they still work
with the plugin stopped or the network down.

### source.open

```
→ {"jsonrpc":"2.0","id":7,"method":"source.open","params":{"key":"tone:A4"}}
← {"jsonrpc":"2.0","id":7,"result":{"stream":"s1","hint":"wav","length":882044,"seekable":true,"live":false}}
```

| Field      | Meaning                                                                                |
| ---------- | -------------------------------------------------------------------------------------- |
| `stream`   | An id the plugin chooses for this stream.                                               |
| `hint`     | A container extension for the probe, or `""` to let it sniff.                          |
| `length`   | The total byte count, or null when unknown.                                             |
| `seekable` | A read at any offset works.                                                             |
| `live`     | A stream with no end and no duration.                                                   |
| `buffer`   | Optional. `"ahead"` asks rox to read one chunk ahead instead of downloading the whole track. |
| `duration_ms` | Optional, when `hello` listed `open-duration`. The stream's length in milliseconds. |
| `chapters` | Optional, when `hello` listed `chapters`. Where the stream's parts start: `[{start_ms, title}]`. |

`buffer: "ahead"` is for a service that meters or throttles fast downloads. A plugin can
lower rox's buffering this way but never raise it.

`duration_ms` is for a container that doesn't state its own length, like fragmented MP4
without a segment index. rox needs a length to seek and to draw the waveform. The
container's own length wins over it, and without either rox falls back to the track's
`duration_ms` from browse or sync.

`chapters` mark an episode's segments or a mix's tracks. rox draws them along the top of
the seek strip, names one on hover and seeks to its start on a click. Send at most 500,
each title under the 4 KiB string cap. rox sorts them and skips blank titles, so a list
that isn't tidy still plays, but a malformed one (a missing field, an unknown one) fails
the open. A live stream's chapters are ignored.

### source.read

```
→ {"jsonrpc":"2.0","id":8,"method":"source.read","params":{"stream":"s1","offset":0,"len":262144}}
← {"jsonrpc":"2.0","id":8,"result":{"data":"UklGRnR1DQBXQVZFZm10IBAAAAABAAEARKwAAIhYAQACABAAZGF0YVB1DQAAAGcCzQQtB4cJ1wsaDlAQ..."}}
```

Up to `len` bytes from `offset`, base64. Fewer is fine, and an empty `data` means the
end of the stream. More than `len` is refused. rox asks for 256 KiB at a time and never
more than 512 KiB, so an answer stays under the 1 MiB line cap once encoded.

rox never sends overlapping ranges on one stream. A seekable stream gets its next chunk
requested while the last one is still in use. A stream that can't seek gets one read at
a time, each starting where the last answer ended. A plugin still has to accept a read
on one stream while a read on another is running.

A plugin that loses its upstream mid-stream should recover inside `source.read` and
answer an error only when that fails. See [Streams](#streams) for what rox does with
the error.

### source.close

```
→ {"jsonrpc":"2.0","id":9,"method":"source.close","params":{"stream":"s1"}}
← {"jsonrpc":"2.0","id":9,"result":null}
```

Sent when rox drops the stream. Nothing waits on the answer.

### source.cover

```
→ {"jsonrpc":"2.0","id":10,"method":"source.cover","params":{"key":"tone:A4","size":512}}
← {"jsonrpc":"2.0","id":10,"result":null}
```

`{"mime": "..", "data": ".."}` with the image base64, or null for no cover. rox asks
only for tracks with no stored cover. `size` is the longest edge rox wants in pixels: 512
for a list row's thumbnail and 1280 for the cover panel. Send the service's size nearest
to it. A service with one size sends that, and a plugin that doesn't read `size` keeps
working. A host from before `size` doesn't send it. A host can send params a plugin
doesn't know, so read only the ones you need.

### source.radio

Sent only to a plugin whose manifest says `"radio": true`. rox offers Play Similar on its
tracks and nodes, and asks for a station seeded from the one picked, a track's `key` or
a node's `id`:

```
→ {"jsonrpc":"2.0","id":12,"method":"source.radio","params":{"seed":"t1","cursor":null,"count":20}}
← {"jsonrpc":"2.0","id":12,"result":{"tracks":[ ...20 tracks... ],"cursor":"20"}}
```

A node's own tracks play first (an album before its artist's radio), read through
`source.browse` in the plugin's default view. A track only seeds: it never plays as part
of its own station, so it's left out of every batch. The station's first batch follows,
less anything already in the lead, and rox
turns Similar shuffle on. A plugin with a radio is enough to offer Similar shuffle
without the library's acoustic analysis, and the random button's Similar draw while one
of the plugin's tracks plays starts the same way from that track. The rest
come as the queue runs down, the way rox's own
continuation fills it, each asking with the last answer's `cursor`. A null `cursor`
means the station ran out, and rox seeds a new one from the last of the plugin's tracks
that played. A batch holds at most `count` tracks, 500 at the most. Its tracks play
without joining the library, the way tracks played from the panel do, and ones that
already played this session are skipped. A queue started from the plugin's panel,
say an album, goes on the same way when it runs low, seeded from the last of its tracks
that played, rather than falling through to the local library. rox saves the station
with the queue, so it carries on after a restart. A radio's tracks keep coming only while
continuation is on in rox's playback settings.

### source.link

Sent only to a plugin whose manifest says `"links": true`. rox then offers Open in
Browser and Copy Link on the plugin's tracks and nodes, everywhere they show: the
External Sources panel, the queue, the library, playlists, history and what's playing.
They show on one item at a time, not on a selection. When the user picks one, rox asks
for the page of the item, a track's `key` or a node's `id`:

```
→ {"jsonrpc":"2.0","id":13,"method":"source.link","params":{"item":"t1"}}
← {"jsonrpc":"2.0","id":13,"result":{"url":"https://example.com/track/t1"}}
```

The `url` has to be an `http` or `https` address, or the call fails. Answer null for an
item with no page. rox asks on every click rather than keeping the answer, so a link
can change without anything going stale. The page opens in the user's browser or goes
to the clipboard, and rox itself never fetches it.

### source.lyrics

Sent only to a plugin whose manifest says `"lyrics": true`, and only once the user
switches Lyrics on for it on the Plugins page. That switch starts off. With it on, the
Lyrics panel asks the plugin for its own tracks' sheets before it asks the lyrics
providers, and saves the answer like a match the user picked:

```
→ {"jsonrpc":"2.0","id":14,"method":"source.lyrics","params":{"key":"chord:A minor"}}
← {"jsonrpc":"2.0","id":14,"result":{"text":"[00:00.00]A3\n[00:05.00]C4\n[00:10.00]E4","synced":true}}
```

`text` is LRC when `synced` is true, timed lines rox highlights as they play, and plain
lines otherwise. Answer null for a track with no sheet, and rox goes on to the
providers. The text can run to 256 KiB, past the usual string cap.

### provider.lyrics

Sent only to a plugin whose manifest says `"providers": {"lyrics": true}`, and only once
the user switches Lyrics on for it on the Plugins page. That's the switch `source.lyrics`
waits on too, so a plugin that declares both gets one switch, and it starts off. With it
on, rox asks whenever it looks up lyrics for any track in the library, by the track's
tags:

```
→ {"jsonrpc":"2.0","id":21,"method":"provider.lyrics","params":{"artist":"Some Artist","title":"Some Song","album":"","duration_secs":241.3}}
← {"jsonrpc":"2.0","id":21,"result":{"candidates":[{"artist":"Some Artist","title":"Some Song","album":"","duration_secs":241.0,"text":"[00:12.00]<00:12.00>Bring <00:12.40>me ...","synced":true,"confidence":0.95}]}}
```

`params` are the tags as the user has them, and `duration_secs` is null when rox doesn't
know the length. Answer every sheet you found, up to 50. Each one's `artist`, `title`,
`album` and `duration_secs` say what track it's for, and all four are optional. `text`
is LRC when `synced` is true and plain lines otherwise. It can't be blank and can run to
256 KiB. An enhanced sheet's word timings come through, and the Lyrics panel follows
them word by word. Answer null or an empty list when you have nothing.

`confidence` is optional too: your own view of the match, from 0 to 1. rox doesn't rank
by it. It compares every candidate's tags with the track's itself, yours and the
built-in providers' alike, and blends your confidence in at 40 percent of the score. A
match the service spelled differently gets a lift, and a poor match you're sure of still
lands under the bar the Lyrics panel's automatic save has to clear. Leave it out and rox
ranks the candidate by its own comparison alone.

Your candidates show in the lyrics match window under your plugin's name, ranked among
the built-ins'. rox asks you even with online lyrics lookups off on the Providers page,
since your switch is the one that counts.

### provider.metadata

Sent only to a plugin whose manifest says `"providers": {"metadata": true}`, once the
user switches Tag Lookup on for it. rox asks when the user looks up a track's tags, from
the tag editor or the Metadata panel, with the same `params` as `provider.lyrics`:

```
→ {"jsonrpc":"2.0","id":22,"method":"provider.metadata","params":{"artist":"Some Artist","title":"Some Song","album":"","duration_secs":241.3}}
← {"jsonrpc":"2.0","id":22,"result":{"candidates":[{"title":"Some Song","artist":"Some Artist","album":"Some Album","album_artist":"","artist_sort":"","album_artist_sort":"","year":"2003","track_no":"4","disc_no":"","duration_secs":241.0,"confidence":0.9}]}}
```

Answer up to 50 candidates. Every field is optional and every one but `duration_secs`
and `confidence` is a string, the shape a tag takes. Leave a field empty when the
service doesn't know it, and rox leaves that tag alone. `confidence` works as it does
for lyrics. The candidates join the built-in ones in the same picker, and nothing is
written until the user picks one and applies it.

### provider.artist

Sent only to a plugin whose manifest says `"providers": {"artist": true}`, once the user
switches Artist Info on for it. rox asks when it fetches an artist for the Biography
panel, with the name as tagged and the language rox's interface is in, as its primary
subtag:

```
→ {"jsonrpc":"2.0","id":23,"method":"provider.artist","params":{"name":"Some Artist","lang":"en"}}
← {"jsonrpc":"2.0","id":23,"result":{"bio":"...","url":"https://example.com/artist/1","tags":["..."],"similar":["..."],"country":"US","formed":2001,"ended":null}}
```

`bio` is plain paragraphs separated by blank lines. It can't be blank and can run to
64 KiB; answer null rather than a sheet with no bio. The rest is optional. `url` is the
artist's page on your service, `http` or `https`. `tags` and `similar` are lists of
names, `country` is an ISO 3166 two-letter code in capitals, and `formed` and `ended`
are years.

Your sheet leads: its bio replaces the built-in providers', and so does each other field
you fill. Listener counts, top tracks and every picture stay theirs, and a sheet with an
image in it fails, because rox never fetches an address a plugin chose. The byline under
the bio names your plugin when your `url` is the link it shows. When more than one
plugin offers artist info, the first by name with a sheet leads. rox keeps the answer
with the artist for a month, and asks again sooner when the user switches a plugin's
Artist Info on or off.

### Actions

A source can offer things to do with its tracks and nodes, like downloading one. Each
action in `capabilities.source.actions` has an `id`, a `label`, and `on`, the places rox
offers it:

```json
"actions": [
  {
    "id": "export",
    "label": "Export WAV",
    "on": ["track", "node"],
    "params": {
      "type": "object",
      "properties": {
        "seconds": { "type": "integer", "title": "Length", "minimum": 1, "maximum": 60, "default": 10 }
      }
    }
  }
]
```

| `on`     | Where rox offers it                                                                   |
| -------- | ------------------------------------------------------------------------------------- |
| `track`  | The menu of the plugin's tracks, everywhere they show, on one or a selection of only its tracks. |
| `node`   | The menu of its nodes in the External Sources panel, on one or a selection.            |
| `source` | The External Sources panel's own menu, with no item.                                    |

A name rox doesn't know is skipped. A plugin can declare up to 16 actions, and an `id`
that repeats, an empty `label` or an empty `on` refuses the plugin. The label shows as
written unless the manifest carries a translation for it.

`icon` is optional: an SVG in the plugin's folder, held to the same rules as the source
icon (see [The icon](#the-icon)), and a bad one refuses the plugin the same way. Without
one, rox draws a plug.

`when` is optional too: a flag name, or one negated with `!`, that rows have to carry or
lack for rox to offer the action. A pair like Add to Favourites and Remove from
Favourites declares `"when": "!favourite"` and `"when": "favourite"`. Flag names are
lowercase letters, digits, `-` and `_`.

When `hello` listed `flags`, a track or node can carry `flags`, a list of what it is
right now, up to 16. Leaving `flags` out says the plugin doesn't know, and `[]` says the
row has none. rox offers an action with a `when` if any picked row can take it, and a row
whose flags it doesn't know can take any. Sync ignores `flags`, since they go stale.

A library row holds only its tags, so rox asks for its flags with `source.flags`, once the
plugin is up, after each sync and when rox's window comes back to the front, at most once
every five minutes, up to 500 keys a call. rox only asks a plugin
that gives some action a `when` or declares `favourites`. An item left out of the answer stays unknown, and a
plugin that doesn't answer the call leaves every library row offering every action:

```
→ {"jsonrpc":"2.0","id":20,"method":"source.flags","params":{"items":["t1","t2"]}}
← {"jsonrpc":"2.0","id":20,"result":{"flags":{"t1":["favourite"],"t2":[]}}}
```

Between those calls, a library row's menu uses the newest flags rox saw for its track, in
a listing, a `source.flags` answer or an action's answer.

```
{"track": {"key": "t1", "title": "Example Song", "flags": ["favourite"]}}
```

An action's answer, or a job's last state, can carry `flags` for the items it changed,
keyed by the same keys and ids as `items`. rox merges them into what it shows, so the
next menu on those rows reflects the action without the panel listing the place again:

```
← {"jsonrpc":"2.0","id":14,"result":{"message":"Added to favourites","flags":{"t1":["favourite"]}}}
```

`params` is optional. When an action has it, picking the action opens a dialog with a row
per property, drawn from the same subset of JSON Schema as `config_schema`: strings,
`"format": "password"`, numbers, integers, booleans and enums. A property's `default`
fills its row, and the names in `required` have to be filled before Run works. Without
`params`, picking the action runs it at once.

A selection is one call. `items` holds the tracks' keys or the nodes' ids, and is empty
for an action offered on `source`:

```
→ {"jsonrpc":"2.0","id":14,"method":"source.action","params":{"action":"export","items":["tones"],"params":{"seconds":10}}}
← {"jsonrpc":"2.0","id":14,"result":{"job":"j1"}}
```

An action that finishes within the call answers its outcome instead of a job: a
`message`, and optionally a `link` and a `reveal`. rox shows the message in a toast, or
"<label> finished" when there's none. A `link` has to be an `http` or `https` address and
becomes an Open Link button. A `reveal` has to be an absolute path and becomes a Show in
Folder button, which shows it in the file manager and never opens it. An answer that's
only a `reveal`, with no `message` and no `link`, is the action itself: rox shows the
path in the file manager at once, with no toast. A toast with a button stays until the
user presses one or dismisses it. `null` is an outcome with
nothing in it. An error shows in a toast that stays until dismissed.

A job is work that outlasts a call. rox lists it in the Tasks window and asks
`source.job` about once a second until it ends:

```
→ {"jsonrpc":"2.0","id":15,"method":"source.job","params":{"job":"j1"}}
← {"jsonrpc":"2.0","id":15,"result":{"done":3,"total":6,"text":"C4, 262 Hz"}}
→ {"jsonrpc":"2.0","id":19,"method":"source.job","params":{"job":"j1"}}
← {"jsonrpc":"2.0","id":19,"result":{"done":6,"total":6,"text":"","finished":true,"message":"Exported 6 tones","reveal":"/home/me/.local/share/rox/plugin-data/tones/exports"}}
```

| Field      | Meaning                                                                       |
| ---------- | ----------------------------------------------------------------------------- |
| `done`     | How far it got, in whatever unit suits it, like files or bytes.                  |
| `total`    | What `done` counts up to, or 0 when the plugin can't tell.                       |
| `text`     | A line about what it's doing now.                                                |
| `finished` | The job ended well. The outcome fields (`message`, `link`, `reveal`) come with it. |
| `error`    | The job failed, and why. rox shows it in a toast that stays until dismissed.      |

A job has no time limit, but every poll has the listing timeout, and a poll that fails
ends the job as failed. A plugin that restarts loses its jobs that way, so it should
keep a job's state for as long as the plugin runs and forget it once it has answered the
end.

Stop in the Tasks window sends `source.cancel` with the job's id, then keeps polling. The
plugin stops the work and answers the next poll with an `error`. rox stops asking ten
seconds after the cancel either way.

Work runs in the plugin, with the plugin's own access. A file it saves goes under the
`data_dir` from `hello`, or a folder the user names in its settings, and never into its
own folder.

### Favourites

A service with favourites of its own can have rox's heart reach them. Declare a pair of
track actions that add to and take from the service's favourites, then name them under
`capabilities.source`:

```json
"actions": [
  { "id": "favourite", "label": "Add to Favourites", "on": ["track"], "when": "!favourite" },
  { "id": "unfavourite", "label": "Remove from Favourites", "on": ["track"], "when": "favourite" }
],
"favourites": { "add": "favourite", "remove": "unfavourite" }
```

Both names have to be actions offered on `track`, and they have to differ, or the plugin
is refused. With Sync Favourites switched on in rox's Plugins page, a heart given or
taken on one of the plugin's tracks calls `source.action` with the matching id, the same
call the menu item makes. rox sends at most 20 keys a call and one call at a time. The
answer's message isn't shown, so the flags it carries are what counts. A change the
plugin hasn't answered, because it wasn't running or the call failed, is kept and sent
again once the plugin starts, in this session or the next.

rox reads the service's side from the `favourite` flag, so answer `source.flags` and
report `favourite` in the action's `flags`. A heart whose two sides disagree draws half
filled, and a click on it favourites on both. A row whose flags rox doesn't know draws
rox's own heart.

### Ratings

A service that keeps ratings of its own can hold the rating of the plugin's tracks in rox.
Declare it under `capabilities.source`:

```json
"ratings": true
```

A rating on the wire is a whole number from 0 to 100, rox's own scale, and 0 is no
rating. Five stars are 20, 40, 60, 80 and 100, and ten points or half stars are steps of
10. rox's stars use steps of 20 and its numbers steps of 5, so a plugin rounds what it's
sent to the nearest step its service keeps, and a rating it's sent above 0 never rounds
down to 0.

When `hello` listed `ratings`, a track carries its rating in `rating`, in a listing, a
sync page or a radio batch. Leaving `rating` out says the plugin doesn't know, and rox
keeps the rating it has. rox reads `rating` only from a plugin that declares `ratings`.

```
{"track": {"key": "t1", "title": "Example Song", "rating": 80}}
```

A rating the user gives or clears on one of the plugin's tracks shows at once and goes to
the plugin in `source.rate`, one call at a time. Clearing sends 0. The answer is the
rating the service keeps for each item, or null when it keeps what it was sent:

```
→ {"jsonrpc":"2.0","id":21,"method":"source.rate","params":{"items":["t1"],"rating":70}}
← {"jsonrpc":"2.0","id":21,"result":{"ratings":{"t1":80}}}
```

rox shows the answer's rating, so a service with whole stars turns a 70 into an 80. An
error or a call that times out puts back the rating the track had before, and rox's
status line shows the error's message.

rox asks for the rating of every track the plugin has in the library with
`source.ratings`, after each sync, when the plugin starts and when rox's window comes
back to the front, at most once every five minutes, up to 500 keys a call. That
is how a rating changed in the service's own app reaches rox. An item left out of the
answer keeps its rating, so answer every item you know, 0 included:

```
→ {"jsonrpc":"2.0","id":22,"method":"source.ratings","params":{"items":["t1","t2"]}}
← {"jsonrpc":"2.0","id":22,"result":{"ratings":{"t1":80,"t2":0}}}
```

The service's rating replaces the one rox holds for the track. A plugin on a shared
server answers for the user it signs in as.

### Plays

A plugin that declares `"plays": true` hears about its tracks as they play: `source.playing`
when one starts, and `source.played` once it counts as a play, with `started` as the Unix
time in seconds it began. A play counts at the same threshold rox's scrobblers use.

```
→ {"jsonrpc":"2.0","id":23,"method":"source.playing","params":{"key":"t1"}}
→ {"jsonrpc":"2.0","id":24,"method":"source.played","params":{"key":"t1","started":1765500000}}
```

Both go out only while rox's scrobbling is on and Scrobble Plays is on for the plugin, so
`plays` needs `"scrobble": true` to do anything. rox ignores the answer. A failure or a
timeout is logged and the play isn't sent again, and playback never waits on either call.
A track rox can't find in the library gets `source.played` and no `source.playing`.

### shutdown

```
→ {"jsonrpc":"2.0","id":11,"method":"shutdown"}
← {"jsonrpc":"2.0","id":11,"result":null}
```

Then the plugin exits. It should also exit whenever stdin closes, since that's the one
signal that reaches a plugin on every OS when rox goes away without a shutdown.

## Streams

The plugin hands rox container bytes, and rox decodes them with the same decoder it
uses for files. It reads CAF, MP4, Matroska, Ogg, AIFF, WAV, and raw ADTS AAC and MP3.
There's no MPEG-TS reader, so a segmented upstream is the plugin's to join into one
continuous stream in one of those containers.

How rox reads depends on what `source.open` said:

- A seekable stream of known length up to 64 MB, without `buffer: "ahead"`, is
  downloaded whole while it plays, front to back. A seek past the download moves it
  there, and the skipped part fills in after. The seekbar shows what's downloaded.
- Anything else is read one 256 KiB chunk ahead of playback.

Once a track has played for 2 seconds, rox opens the next two entries in the queue
ahead of time when they're plugin tracks, so the next track doesn't wait on
`source.open`. A pre-opened stream nobody plays within 60 seconds is closed. Live
streams are never pre-opened.

When a read fails mid-track, rox closes the stream and opens it again, waiting 0, 1, 2
and 4 seconds before the attempts. The transport shows Reconnecting meanwhile. A
seekable stream of known length resumes at the byte it failed on, provided the reopened
stream has the same length. A different length is a different encode, and rox won't
splice two. A stream that can't seek or has no length can't resume and ends at once.
When the attempts run out, the track ends with an error naming the plugin, and the
queue moves on. A dead or slow plugin never stops local playback.

A live stream answers each read with what it has ready instead of waiting to fill `len`.
A 256 KiB read at 128 kbps takes 16 seconds to fill, past the read timeout. rox keeps
pulling a live stream while it's paused, so a pause resumes where it stopped and the
last minutes stay seekable. A pause longer than 30 minutes hangs up, and Play rejoins
at the live edge.

## Tracks in the library

A track enters the library when the user keeps a collection that holds it, or adds it
on its own with Add to Library. Syncing a collection makes it hold exactly the tracks
the sync returned, and a track no kept collection holds any more, and that the user
didn't add, leaves the library.

Playing, queueing or adding a track to a playlist from the External Sources panel plays
it without adding it to the library. It still has a place in the queue, history and
the playlist, and it stays out of the library's views and search. One that isn't
played or picked again for 30 days, and isn't in the saved queue, is deleted when rox
starts. Its playlist entries and play history reattach if it comes back.

A track's menu in the library, a playlist, the queue or history takes it back out the
way it came in. A track added on its own gets Remove from Library. A track a kept
collection holds gets Stop Keeping for that collection, which lets go of the whole
collection like its switch in the External Sources panel. There's no way to take one
track out of a kept collection, since the next sync would put it back. Under each
switched-on plugin, the Plugins page counts its tracks in the library and those added
on their own, and Show in Library narrows the shared search to the plugin's source.

A plugin's tracks show only while it's switched on and in the plugins folder. A
switched-off plugin's tracks are hidden, and so are those of a plugin that's gone
from the plugins folder, since deleting the old folder is how many people update a
plugin. They're deleted only on Remove. Playlist entries and play history reattach when a track comes
back with the same key.

A plugin's tracks scrobble only when its manifest declares `"scrobble": true` and the
user leaves Scrobble Plays on for it. Approving a manifest that declares scrobbling
turns Scrobble Plays on, since the card just said so.

## Panels

Every running plugin is listed under Add Panel > Plugins, and in the Panels menu, New
Window from Panel and an empty window's panel list. Picking it opens the External Sources
panel on the plugin's source. A plugin needs nothing in its manifest for that.

`capabilities.panels` adds more panels beside it, and then the plugin's entry opens into
a list: External Sources first, then its own. Each one is a preset of a panel rox
already has: a name for the entry, and a `preset` holding the panel's saved state.
Nothing in it runs. A plugin can't add a new kind of panel or draw one. A library panel
showing only the plugin's kept tracks looks like this:

```json
"panels": [
  {
    "name": "Library",
    "preset": {
      "panel_name": "library",
      "info": { "panel": { "query": "source:tones", "search": true } }
    }
  }
]
```

`panel_name` is the kind, and `info.panel` is that kind's settings, the same object rox
saves for a panel preset. The easy way to get one is to set a panel up in rox, save it
with Save As Preset from its menu, and copy its `panel` from `bundle.panel_presets` in
`workspace.json` in rox's data folder. A `source browser`, the External Sources panel,
has to name the plugin's own source, and it takes the External Sources entry's place
rather than adding a second one, so a plugin can give that panel its own title or look.

A `panel_name` this version of rox doesn't have is skipped, and the rest of the plugin
works as usual, so a plugin can declare a kind a newer rox added. Entries list only
while the plugin runs, which takes a `source` capability.

A panel added from one of these entries remembers its plugin. A saved workspace lists
the plugins its panels came from under `requires`, and applying it names any that
aren't running. The panels restore either way, since they're panels rox has and the
plugin only fills them.

## Process lifecycle

A plugin gets one process, started by the first call that needs it. Switching a plugin
on syncs its kept collections, so it starts right away. The process runs in the
plugin's folder with a short list of rox's environment variables (HOME and the rest,
never a token or key) and a PATH of its own: the plugin's own `bin/` folder, then
Program Folders, then rox's own PATH, joined the way the OS joins one (`:` on Linux
and macOS, `;` on Windows). A program the Plugins page
found is the same file the plugin's own PATH resolves to. Changing Program Folders
rescans every plugin's `programs` row; a plugin already running keeps its old PATH
until it next restarts.

rox also sets `PYTHONDONTWRITEBYTECODE=1`, `PYTHONUNBUFFERED=1` and `PYTHONUTF8=1` for
every plugin. The last two only help a Python plugin, and only cover what rox itself
starts: running a script by hand, the way [Trying a plugin without
rox](#trying-a-plugin-without-rox) does, doesn't set them, so a script still has to
flush after every line and write UTF-8 on its own.

When the plugin exits unexpectedly, every call it had in flight fails, and the next
call starts it again after 0, 1, 2 or 4 seconds for the first through fourth crash
within ten minutes. The fifth stops it with "Stopped after repeated crashes" on its row
until the user switches it off and on. A plugin that can't start or fails `hello`
counts as a crash.

Switching a plugin off sends `shutdown`, waits up to 2 seconds for requests still in
flight, then closes stdin and kills what's left. Quitting rox skips the wait. A changed
config restarts the plugin.

On Linux and macOS the plugin leads its own process group, and stopping it kills the
whole group, so programs it started go with it. A child that moves itself to another
group escapes, as it would from a shell. On Windows the plugin starts with no console
window, in a job object that everything it starts joins, and stopping it ends
everything in the job.

## Platforms

The wire, the methods and the limits are the same on Linux, macOS and Windows. These
differ:

| | Linux | macOS | Windows |
|---|---|---|---|
| The sandbox | holds the plugin to what its card lists | holds the plugin to what its card lists | holds the plugin to what its card lists, and can't stop it reading the registry or FAT and exFAT drives |
| A host it doesn't list under `network` | can't be reached | can't be reached | can't be reached |
| The folders it reads | opened directly, or through rox | opened directly, or through rox | through rox alone, as handles ([Files through rox](#files-through-rox)) |
| `HOME` | a folder of the plugin's own | a folder of the plugin's own | a folder of the plugin's own, also as `USERPROFILE`, `APPDATA` and `LOCALAPPDATA` |
| `python3` is looked up as | `python3`, then `python` | the same as Linux | `py -3`, then `python3`, then `python` |
| A launcher in `bin/` | a script with its executable bit | the same as Linux | a `.cmd` or an `.exe`, found ahead of a file with no ending |
| A path in a message | `/home/you/Music` | `/Users/you/Music` | `C:\\Users\\you\\Music` in JSON, with a drive letter |

All three hold a plugin to its asks, so one that reaches a computer or a folder it never
listed fails on each. A folder it did list opens directly on Linux and macOS and only
through rox on Windows, so ask rox for files if the plugin is to run there. Build paths
with your language's path functions, and take `data_dir` and the paths rox sends as they
come.

The Flatpak build runs plugins inside rox's own sandbox, which can't see programs on
the host. The Flatpak runtime includes Python 3, so a script plugin that only needs
the standard library runs as is. Anything else has to ship under the plugin's own
`bin/`: a Python zipapp runs through that same Python, and a native Linux binary
needs its executable bit set before it's dropped in. Program Folders only helps with
directories the sandbox can already see.

A macOS app launched from Finder or the Dock doesn't inherit a shell's PATH, so
Homebrew's folders are usually missing from it. Add them to Program Folders. Plugins
and Convert both search it.

Script plugins need Python installed on the machine running them. Most Linux
installs already have it. Windows and macOS usually don't.

On Windows, a native plugin's own files can't be replaced or deleted while it's
running. Switch it off on the Plugins page before updating its folder. A package
doesn't need that: its new version unpacks beside the running copy.

## Timeouts and caps

| What                                                 | Limit                          |
| ---------------------------------------------------- | ------------------------------ |
| `hello`                                              | 30 s                           |
| `source.browse`, `source.search`, later sync pages   | 15 s                           |
| `source.radio`, `source.link`, `source.lyrics`       | 15 s                           |
| `source.action`, `source.job`, `source.cancel`       | 15 s                           |
| `provider.lyrics`, `provider.metadata`, `provider.artist` | 15 s                      |
| A sync's first page                                  | 60 s                           |
| `source.open`                                        | 20 s                           |
| `source.read`, `source.cover`                        | 10 s                           |
| `shutdown`                                           | 2 s, then killed               |
| A line on stdout                                     | 1 MiB                          |
| A string in a result                                 | 4 KiB                          |
| Entries or tracks per page                           | 500                            |
| Actions a plugin declares                            | 16                             |
| Views a page offers                                  | 12                             |
| Fields a page declares                               | 4                              |
| Chapters an open names                               | 500                            |
| A lyrics sheet                                       | 256 KiB                        |
| Candidates in a `provider.*` answer                  | 50                             |
| An artist's bio                                      | 64 KiB                         |
| Rows read to sort by a field                         | 1,000                          |
| Tracks read from a node to play it or start a radio  | 1,000                          |
| A read's `len`                                       | 256 KiB asked, 512 KiB at most |
| A stderr line                                        | 4 KiB                          |
| Sync pages per collection                            | 2,000                          |
| Entries in a `.roxp`                                 | 20,000                         |
| A `.roxp`, unpacked                                  | 1 GiB                          |

A call that times out fails on its own, and the plugin keeps serving its other calls.
A longer stdout line is dropped with a warning in the log. A result over a cap fails
that call.

## What a plugin can't do

- Run code in rox's UI or draw anything.
- Process audio or hook the engine. Decoding stays in rox.
- Hand rox a URL to fetch. rox never fetches an address a plugin chose, and bytes make
  expiring, segmented or shifting URLs the plugin's problem.
- Call rox or connect to the [control socket](README_IPC.md). The socket authenticates
  by filesystem permission and can't tell a plugin from any other local program.
- Write into its own folder without switching itself off.
- Scrobble without declaring it.

A sandboxed plugin gets what [The sandbox](#the-sandbox) lists and nothing more. One
that asks to run unconfined runs with your permissions, its own network and its own
filesystem access.

## Developer mode

Every save to a plugin you're writing changes its folder's hash, which switches it off
until you approve it again. Developer mode, the terminal button beside a switched-on
plugin folder's switch on the Plugins page, approves each change on its own instead, and
the plugin restarts on the new files. A package has no Developer mode, since nothing
edits it in place. While Developer mode is on, the Pack button beside it makes the
folder into a `.roxp` (see [Making a package](#making-a-package)).
It lasts until rox quits or you switch the plugin off, and it's never saved.

It approves only changes that keep the manifest's declarations. A save that adds a
capability, a provider or a program, changes the entry, or turns scrobbling on or off
switches the plugin off as usual, and switching it back on shows the card with what changed.
Developer mode stays on through that. A folder that stops loading mid-edit, say with a
half-written manifest, keeps its switch and starts again once it loads.

## Trying a plugin without rox

A plugin is a program that reads lines on stdin, so a shell can drive it. From the
tones folder:

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"hello","params":{"api":1,"config":{},"data_dir":"/tmp/tones","platform":"linux-x86_64"}}' \
  '{"jsonrpc":"2.0","id":2,"method":"source.browse","params":{"node":null,"cursor":null}}' \
  | python3 -B -u tones.py
```

`-B` keeps Python from writing `__pycache__` into the folder, which would change its
hash. `-u` (or `PYTHONUNBUFFERED=1`) flushes stdout after every line. rox sets it for a plugin
it starts, and a shell doesn't. Without it, answers show up only when the process exits.
