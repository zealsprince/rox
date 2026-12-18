# Renderers

A renderer is a program that draws a picture inside rox. rox starts it, hands it a block
of shared memory to draw frames into, and sends it the music's signals and the playing
position as it plays. It draws in a Renderer panel or in a render target on a canvas, and
the user decides which renderers run and what each one gets.

A renderer is built the way a [plugin](README_PLUGINS.md) is, a manifest and a program,
under names of its own: it ships as one `.roxr` file with a `renderer.json` manifest, or
is kept as a folder while you write it, in the renderers folder. Past that the two have
little in common. A plugin brings a music source into the
library and speaks JSON-RPC. A renderer adds nothing to the library and speaks a wire of
its own: JSON lines in, frame announcements out, pixels through the shared memory. It
lists on the Renderers settings page with a switch of its own, the Plugins page's Enable
Plugins doesn't affect it, and on Linux it runs in a sandbox, as a plugin does.

The full contract, every line on the wire and every byte of the shared memory, is the
[renderer guide](docs/03-implementation/11-renderers.md).

## Where a renderer draws

- A Renderer panel shows one renderer filling a panel. An empty window offers one, and in
  design mode the Panels menu lists it under Visualizers. It docks, tabs and pops out like
  any panel. Pick a Renderer, on the panel itself or in its menu, chooses which one draws.
- A render target is a canvas item that shows a renderer's picture. With design mode on,
  right-click the empty stage, or press the plus in the canvas inspector's header, and
  pick Add Render Target. A target moves, scales and tilts with the rest of the canvas,
  and its Size, Render Scale and Fit rows in the inspector choose how many pixels the
  renderer draws and how the picture fills the box.
- The backdrop is a renderer drawing rox's window background behind every panel. Settings
  > Appearance > Renderer Backdrop picks it, and it's never sent the pointer. `hello`
  tells a renderer when it's the backdrop. Both examples draw dimmer there, since the
  panels' text is on top, and plasma moves slower too.

Each panel and each target runs its own copy of the renderer, and only while it's on
screen. One the window hides, or a target off the stage, is paused, and rox never starts
a renderer at launch.

A panel or a target with no picture says why where the picture would be: no renderer
picked, none installed, or the status of one that stopped, with a button that fixes it.
A canvas target does this outside design mode, and one meant to stay blank turns it off
with Explain When Empty in the inspector.

## Installing one

1. Open Settings > Renderers and press Install, then pick the renderer's `.roxr`, or
   open the file from your file manager or drop it on rox's window. Or press Reveal
   Folder and put the package, or a renderer's folder, in the renderers folder it opens.
   The renderer lists on the page switched off. Installing runs nothing.
2. Switch it on, with the switch on its row, or by picking it in a Renderer panel, a
   render target or the Renderer Backdrop picker. Either way its enable card comes up
   first, and only the card's Switch On switches it on. When it asks for signals your
   pool doesn't have, rox offers to add them where you put it to use: on adding its panel
   or render target, or on picking it for the backdrop. It adds nothing until you press
   Add, and a Renderer panel's settings keep an Add Signals button while any are missing.

To update a renderer, install its new `.roxr`. It replaces the old one, and the renderer
switches off until you switch it on again, when the card lists what changed. Install
refuses a package whose id a renderer folder already holds.

Uninstall, the trash can on its row, moves the renderer's `.roxr` or its folder to the
system trash and drops its settings and its cache folder. Panels and targets that named
the renderer keep its name and say it isn't installed.

A renderer packed as a `.roxp`, or holding a `plugin.json`, is refused with a line saying
it ships as a `.roxr` with a `renderer.json`, and so is a plugin packed as a renderer. A
renderer's folder in the plugins folder lists on this page with the same kind of line.

## The enable card

The card is the one place rox asks. From the top:

- **Title**: the renderer's name with a Renderer chip, then the author, the version, the
  name the pickers list it by, and a line saying where a renderer draws.
- **Why it's asking again**, when it isn't the first time: what moved since you last
  switched it on, each item marked New, Removed or Changed.
- **The author's description**, in a muted italic set apart from everything rox says. A
  long one folds to three lines behind More.
- **How it runs**: a banner whose first line says what it reads and what it reaches. Its
  colour and icon follow what it can reach ([The sandbox](#the-sandbox)):
  - a lock: the sandbox with nothing extra
  - an open lock: it asks for more, or this kernel can't stop something
  - a struck-out shield: nothing confines it
- **Asks past the sandbox**, a row each:
  - the network, with one line under it saying what it could send to any computer
  - your library's folders
  - the folders it names
  - an interpreter outside the system's folders, with its paths
  - anything an older kernel can't stop, under its own heading
- **Access**, a row each:
  - the music's signals and the playing position
  - your pointer while it's over its picture
  - your theme's colours, if it asks
  - the playing track's cover art, if it asks
  - the playing track's tags (its title, artist, album and the rest), if it asks
  - the music's spectrum (how loud each frequency is, never the sound itself) and the
    playing track's tempo, if it asks
  - the signals it asks rox to make from the music, folded under a count

  Outside the sandbox the access rows sit under a heading of their own, since the banner
  already says it can reach everything else.

Switch On approves exactly the files in the package, by a hash over every one of them,
on this machine only. When any file changes, the renderer switches off and its row reads
Changed on disk. When the manifest changes, its card shows what changed since you last
switched it on, at the top, and a new ask is marked New. When what rox can enforce on this
system changes, its row reads Off: the sandbox changed, and the card says what it runs as
now. Nothing switches a renderer back on except Switch On.

## The sandbox

On Linux a renderer runs confined from its first instruction. It can read and run its own
package, write its own cache folder, read the system's libraries and use the graphics
card. It can't read your home folder or rox's data folder, open a network connection or
any local socket, reach your desktop or its session bus, or signal or trace rox and your
other programs. A kernel too old for part of that still sandboxes the rest, and the card
names each thing it can't stop.

A renderer can ask for more in its manifest, and each ask is a row on its card and a
mark on its row:

```json
"renderer": {
  "label": "Gallery",
  "access": { "network": true, "read": ["library", "pictures"] }
}
```

`network` opens TCP and UDP to any address. Unix sockets stay closed, so the session bus
and the display are still out of reach. `read` takes `library` for your library's
folders and `music`, `pictures`, `videos`, `documents` or `downloads` for your own, all
read-only. `"unconfined": true` asks to run outside the sandbox with your permissions,
and its card says so in plain words.

On Windows a renderer runs in an AppContainer of its own, with the same asks and card. It
can't read your files or rox's data, see your windows or the clipboard, or reach a
program on this computer, and with `network` it reaches the internet and your local
network but not this computer. Windows can't stop it reading the registry, or anything
on a FAT or exFAT drive, and the card names both. A renderer that asks for `read` gets
those folders' files from rox on every system ([Files through
rox](docs/03-implementation/11-renderers.md#files-through-rox)): it writes
`{"files":{"id":1,"ask":"list","path":"..."}}` and reads the answer on stdin. On Windows
that's the only way in, and an open answers with a handle.

On a Linux whose kernel can't sandbox, and on a Windows whose rox data folder is on a
FAT, exFAT or network drive, a renderer runs as a program with your permissions. The line
at the top of the Renderers page says which one your system is, and why.

### On macOS

A renderer runs confined on macOS too, under a Seatbelt profile, with the same asks and
the same card. It reads and runs its package, the system's software and Homebrew's,
writes its cache folder and uses the graphics card through Metal. Your files, the
clipboard and your other apps are out of reach. Three things differ from Linux:

- The Nix store isn't readable as a whole. An interpreter from it gets the store paths it
  needs, and a native renderer built in a Nix shell gets the `lib` folders its libraries
  are in. A release build that links only the system's libraries needs neither.
- A refusal is `EPERM`, and macOS writes each one to the system log as a Sandbox `deny`
  line that names what was refused.
- Metal keeps a renderer's compiled shaders in a folder of that renderer's own. Its first
  start compiles every pipeline, which can take seconds, and later starts read them
  back.

## Writing your first renderer

[`examples/renderers`](examples/renderers/) has two to copy, and a test renderer.
[`bars`](examples/renderers/bars/) is one Python file on the standard library: a bar for
each signal, a row of thin bars from the spectrum, the theme's accent, and a stripe in a
colour worked out from the playing track's title. Start there. It
maps the shared memory with `mmap` on Linux and macOS and through `ctypes` on Windows.
[`plasma`](examples/renderers/plasma/) is a Rust program on rox's own `rox-frames` crate,
with settings a target lets the user change. [`swatch`](examples/renderers/swatch/) fills
its target with one colour that turns through the hues, drawn into the GPU texture rox
lends on Windows and into the slots everywhere else. It's there to try the texture on
Windows. Each one's README says how to try it.

The smallest manifest that loads, as `renderer.json` in a folder named for its `id` in
the renderers folder:

```json
{
  "id": "dots",
  "name": "Dots",
  "version": "0.1.0",
  "api": 1,
  "entry": {
    "script": { "path": "dots.py", "interpreter": "python3" }
  },
  "capabilities": {
    "renderer": { "label": "Dots" }
  }
}
```

`label` is what the pickers list. A renderer can't also declare a source, panels or
providers, and a native program takes an `entry.native` table by platform instead of a
script. The program reads `hello` from stdin, which gives the size to draw at and where
the picture is shown, `"host"` as `panel`, `target` or `backdrop`, then writes each frame
into one of the shared memory's two slots and announces it on stdout as `f <frame> <slot>`. The guide's [Writing a frame](docs/03-implementation/11-renderers.md#writing-a-frame)
and [The wire](docs/03-implementation/11-renderers.md#the-wire) give the exact steps, and
the bars example follows them.

A renderer can be run and checked outside rox with
[`examples/renderers/standin.py`](examples/renderers/standin.py), which plays rox's part
and reports what rox would have refused:

```sh
python3 examples/renderers/standin.py --palette --spectrum path/to/dots
```

The stand-in grants everything the flags ask for and runs the renderer unconfined, so
run it only on code you trust, and test the sandbox in rox itself.

On macOS the shared memory is a POSIX shared memory object, and two habits from Linux
fail on one: a map of length 0 and a length read with `lseek`. Map it with its own
length from `fstat`, which is the block's or up to a page more. A rox opened from Finder
or the Dock doesn't have a terminal's `PATH` either, so an interpreter from Homebrew or
Nix shows as missing on the renderer's row until its folder is listed under Program
Folders on the Renderers page. Say so where the people installing your renderer will
read it.

A renderer that asks for the playing track's tags, with `"tags": true` beside `label`,
gets a `tags` line when it starts and each time the track or its tags change:

```json
{"tags":{"title":"Lanterns Over Kettle Bay","artist":"Marrow Vale","album":"Low Tide Almanac","year":2019,"track_no":3}}
{"tags":{}}
```

A key the library has nothing for is left out, and `{}` means nothing is playing or rox
has no tags for the track. The text comes from a file or a station, cut at 256 bytes and
held to one line: draw it, and never build a command or a path from it. `--tags` makes the
stand-in send them.

While you work on a renderer in its folder, Developer mode on its row approves your saves
until rox quits, as long as `renderer.json` stays as you approved it. Pack, beside it,
writes the folder to a `.roxr` to share, and `roxctl renderer pack <id> <file>` does the
same from a script, as `roxctl renderer install <file>` installs one. What the renderer
prints to stderr is in rox's log and the Console window (F12), along with rox's own lines
about it.

`rox --check bars.roxr` reads a package the way installing it does and prints, as JSON,
its sandbox tier, each thing it asks for past the sandbox and its enable card as text,
without opening a window. [Checking a package](README_PLUGINS.md#checking-a-package) has
the options.

## Running on Linux, macOS and Windows

The lines, the bytes of a frame and the limits are the same on all three. How the memory
arrives isn't:

| | Linux | macOS | Windows |
|---|---|---|---|
| The shared memory | an fd, in `ROX_FRAMES_FD` | an fd, in `ROX_FRAMES_FD` | a handle's value, `handle` in `hello`, and no `ROX_*_FD` |
| The cover and the spectrum | `fd` in their part of `hello` | the same as Linux | `handle` in their part of `hello` |
| Mapping them | `mmap` with the length from `fstat` | the same, and the length can be up to a page more | `MapViewOfFile`, with the length worked out |
| The GPU texture | Vulkan's, `"opaque-fd"` | none | Direct3D 11's, `"d3d11-texture"`, with other keys |
| The sandbox | yes | yes, a Seatbelt profile | yes, an AppContainer |
| Files from `read` folders | opened, or asked of rox | opened, or asked of rox | asked of rox, answered with a handle |

`texture` in `hello` has different keys on Linux and Windows. A parser that demands one
system's keys throws away the whole first line on the other, and the renderer never draws.
Read it only when `handle_type` is one you open, and draw into the shared memory otherwise.

You can check most of this on the system you have.
[`examples/renderers/hello`](examples/renderers/hello/) holds the first line as each system
writes it, and one from a rox that doesn't exist: every line has to parse. The stand-in runs
on all three and takes `--foreign-texture`, which sends your renderer another system's
texture. The guide's [Platforms](docs/03-implementation/11-renderers.md#platforms) has every
difference, the calls on Windows and what to run before you list a system.

## The frame rate limit

The user can cap frame rates, and can have rox lower them while it's in the background.
`hello` then has a `max_fps`, and a `{"max_fps":15}` line can follow at any time, with
`null` when the limit goes. Draw at the lower of that and your own rate, and move things by
the time that passed, so the motion keeps its speed. `standin.py --max-fps 15` checks both
halves. The details are in the guide's [The frame rate
limit](docs/03-implementation/11-renderers.md#the-frame-rate-limit).

## Screenshots

A renderer lists pictures under `meta.previews` the way a plugin does, with the
`previews/` folder beside `renderer.json`. [Screenshots](README_PLUGINS.md#screenshots)
has the format and the limits.

The stand-in can make one for you: `--dump 80 --dump-dir .` writes frame 80 as a PPM,
which any image tool turns into a PNG. Bars and plasma carry a picture made that way.

## Translating a renderer's text

A renderer can carry its settings' titles and its choices' labels in other languages,
under a top-level `translations` key with one object per language tag. Plasma's German:

```json
"translations": {
  "de": {
    "settings": {
      "look": {
        "title": "Aussehen",
        "choices": { "rainbow": "Regenbogen", "ember": "Glut", "ice": "Eis" }
      },
      "rate": { "title": "Bilder pro Sekunde" }
    }
  }
}
```

A setting is named by its `key` and a choice by its `value`. The renderer's name,
author, licence, description, label and signal names are never translated. Switching
rox's language rewords the settings rows at once, and the renderer is still sent the same
values.

Each translation is held to the rules of the string it replaces: at most 48 characters,
not blank, no control character or bidi mark. One that breaks them, or names a setting or
choice the manifest doesn't declare, is left out. Which language rox picks, what a broken
translation shows, and what `rox --check` says about it work as they do for a plugin:
[Translating a plugin's text](README_PLUGINS.md#translating-a-plugins-text).

`hello` also says which language rox is shown in, as `locale`, for a renderer that draws
text of its own. The stand-in sends `en-CA` unless `--locale` names another tag.

## The full contract

[docs/03-implementation/11-renderers.md](docs/03-implementation/11-renderers.md) holds
the rest: every key the manifest takes, the shared memory's layout, each line rox sends
and when, the size, the cover and spectrum mappings, the playing track's tags and their
limits, the GPU texture a renderer can draw into on Linux and Windows, the limits that
stop a misbehaving one, what the sandbox allows path by path, and the stand-in host's
options.
