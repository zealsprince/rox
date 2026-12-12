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
Plugins doesn't reach it, and on Linux it runs in a sandbox, as a plugin does.

This page is for installing and writing one. The full contract, every line on the wire
and every byte of the shared memory, is the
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
  > Appearance > Renderer Backdrop picks it, and it's never sent the pointer. It sits
  behind the panels' text, and `hello` tells it it's the backdrop, so it can draw calmer
  there, as both examples do.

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
   pool doesn't have, rox then offers to add them, and adds nothing until you press Add.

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

The card is the one place rox asks. Its title names the renderer, with a Renderer chip
beside it, the author, the version and the name the pickers list it by under it, and a
line saying where a renderer draws. Then, in this order:

- why it's asking again, when it isn't the first time: what moved since you last
  switched it on, each item marked New, Removed or Changed;
- its description, under "The author's description", in a muted italic set apart from
  everything rox says. A long one folds to three lines behind More;
- how it runs, in a banner whose colour and icon follow what it can reach: a lock for
  the sandbox with nothing extra, an open lock when it asks for more or this kernel
  can't stop something, and a struck-out shield when nothing confines it (see
  [The sandbox](#the-sandbox)). The banner's first line says what it reads and what it
  reaches, one clause each, so it never names a limit and takes it back. Each ask past
  the sandbox is a row of its own under "It asks for": the network, your library's
  folders, the folders it names, and an interpreter outside the system's folders with
  its paths. Under the network's row, one line says what it could send to any computer:
  what it reads and what rox sends it, each named. Anything an older kernel can't stop
  is a row under its own heading;
- what it will have access to, a row each: the music's signals and the playing
  position, your pointer while it's over its picture, and each thing its manifest asks
  for on top: your theme's colours, the playing track's cover art, the music's spectrum
  (how loud each frequency is, never the sound itself) along with the playing track's
  tempo, and the signals it asks rox to
  make from the music. Outside the sandbox the same rows sit under "From rox, it also
  gets", since the banner already says it can reach everything else. Only the list of
  signals folds away, under a count. Every grant and every ask is always a row you can
  see.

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

On macOS and Windows, and on a Linux whose kernel can't sandbox, a renderer runs as a
program with your permissions. The line at the top of the Renderers page says which one
your system is, and why.

## Writing your first renderer

[`examples/renderers`](examples/renderers/) has two to copy, and a test renderer.
[`bars`](examples/renderers/bars/) is one Python file on the standard library: a bar for
each signal, a row of thin bars from the spectrum, the theme's accent. Start there. It
maps the shared memory with `mmap` on Linux and macOS and through `ctypes` on Windows,
where it has never been run.
[`plasma`](examples/renderers/plasma/) is a Rust program on rox's own `rox-frames` crate,
with settings a target lets the user change. [`swatch`](examples/renderers/swatch/) fills
its target with one colour that turns through the hues, drawn into the GPU texture rox
lends on Windows and into the slots everywhere else. It's there to try the texture on
Windows, where it has never run. Each one's README says how to try it.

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
the picture is shown, `"host"` as `panel`, `target` or `backdrop`, then writes each frame into one of the shared memory's two slots and announces it on stdout
as `f <frame> <slot>`. The guide's [Writing a frame](docs/03-implementation/11-renderers.md#writing-a-frame)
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

While you work on a renderer in its folder, Developer mode on its row approves your saves
until rox quits, as long as `renderer.json` stays as you approved it. Pack, beside it,
writes the folder to a `.roxr` to share, and `roxctl renderer pack <id> <file>` does the
same from a script, as `roxctl renderer install <file>` installs one. What the renderer prints to stderr is in rox's
log and the Console window (F12), along with rox's own lines about it.

`rox --check bars.roxr` reads a package the way installing it does and prints, as JSON,
its sandbox tier, each thing it asks for past the sandbox and its enable card as text,
without opening a window. [Checking a package](README_PLUGINS.md#checking-a-package) has
the options.

## Screenshots

A package can show what it does before anyone switches it on. Put the pictures in a
`previews/` folder beside `renderer.json` and list them under `meta`:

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
steps through every one. Each
picture is a PNG, JPEG or WebP of at most 2 MiB and 3840 by 2160 pixels, and rox shows
six. `theme` says which theme the picture was taken in; rox shows the one that matches
its own where it has room for one, so a pair taken in each looks right on both. A
caption is a short line, at most 120 characters.

A good one is rox with your renderer doing its job, at the size a person would use it,
cropped to the part that matters. 1280 by 800 is plenty: a screenshot of a whole 4K
screen is mostly empty space at thumbnail size and costs megabytes. JPEG or WebP keeps a
photo-like picture small; PNG suits flat UI.

Pack checks every picture and says which one it refused and why. The pictures are part
of the folder hash, so changing one asks for approval again like any other file.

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

A setting is named by its `key` and a choice by its `value`, and a string you leave out
shows as written. rox picks by the language its interface is in: that tag, then the
language alone, so `pt` covers `pt-BR`, then the string as written. Switching rox's
language rewords the settings rows at once, without restarting the renderer, and the
renderer is still sent the same values. The renderer's name, author, licence,
description, label and signal names are never translated, and the enable card always
shows them as written.

Each translation is held to the rules of the string it replaces: at most 48 characters,
not blank, no control character or bidi mark. One that breaks them, or names a setting or
choice the manifest doesn't declare, is left out and the plain string shows, with a line
on the renderer's row saying why. The renderer still loads. `rox --check` refuses a
package with one, and lists the languages it carries and each string beside its
translations. Translations are part of the manifest, so changing one asks for approval
again.

`hello` also says which language rox is shown in, as `locale`, for a renderer that draws
text of its own. The stand-in sends `en-CA` unless `--locale` names another tag.

## The full contract

[docs/03-implementation/11-renderers.md](docs/03-implementation/11-renderers.md) holds
the rest: every key the manifest takes, the shared memory's layout, each line rox sends
and when, the size, the cover and spectrum mappings, the GPU texture a renderer can draw
into on Linux and Windows (never run on Windows), the limits that stop a misbehaving one, what the sandbox allows path by
path, and the stand-in host's options.
