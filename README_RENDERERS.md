# Renderers

A renderer is a program that draws a picture inside rox, in a Renderer panel, a render target on a canvas, or the backdrop behind the panels. rox starts it, gives it shared memory to draw frames into, and sends it the music's signals and the playing position as JSON lines. It's packaged like a [plugin](README_PLUGINS.md): a `.roxr` file with a `renderer.json` manifest, or a folder, in the renderers folder. Every key, line and byte is in [the renderer guide](docs/03-implementation/11-renderers.md).

## A renderer in two files

`<data>/renderers/glow/renderer.json`:

```json
{
  "id": "glow",
  "name": "Glow",
  "version": "0.1.0",
  "api": 1,
  "entry": { "script": { "path": "glow.py", "interpreter": "python3" } },
  "capabilities": { "renderer": { "label": "Glow" } }
}
```

`<data>/renderers/glow/glow.py`, which fills the picture with a colour that follows the loudest signal (Linux and macOS):

```python
import json, mmap, os, struct, sys

mem = mmap.mmap(int(os.environ["ROX_FRAMES_FD"]), 0)
slot_bytes = struct.unpack_from("<Q", mem, 24)[0]
width = height = 0
paused = False
n = 0

for line in sys.stdin:
    msg = json.loads(line)
    if "hello" in msg:
        width, height = msg["width"], msg["height"]
    elif "pause" in msg:
        paused = msg["pause"]
    elif "signals" in msg and not paused:
        level = max(msg["signals"], default=0.0)
        pixel = bytes([int(255 * level), 64, 160, 255])

        slot = n % 2
        base = 4096 + slot * slot_bytes
        struct.pack_into("<Q", mem, base, 2 * n + 1)
        struct.pack_into("<II", mem, base + 16, width, height)
        mem[base + 64 : base + 64 + width * height * 4] = pixel * (width * height)
        struct.pack_into("<Q", mem, base + 8, 0)
        struct.pack_into("<Q", mem, base, 2 * n + 2)

        sys.stdout.write(f"f {n} {slot}\n")
        sys.stdout.flush()
        n += 1
```

The steps are the guide's [Writing a frame](docs/03-implementation/11-renderers.md#writing-a-frame): an odd counter, the size and RGBA pixels, an even counter, then `f <frame> <slot>` on stdout. `hello` comes first, with the size to draw at and `host` as `panel`, `target` or `backdrop`. [The wire](docs/03-implementation/11-renderers.md#the-wire) lists every line.

Two fuller examples:

| Example | Shows |
|---|---|
| [`bars`](examples/renderers/bars/) | One Python file: the palette, the spectrum, the pointer and resizing. |
| [`plasma`](examples/renderers/plasma/) | Rust on rox's `rox-frames` crate, with settings a target lets the user change. |

## Trying it

Run a renderer outside rox with the stand-in host, which plays rox's part and reports what rox would refuse:

```sh
python3 examples/renderers/standin.py --palette --spectrum path/to/glow
```

It grants everything its flags ask for and runs the renderer unconfined, so run it only on code you trust. `--dump 80 --dump-dir .` writes frame 80 as a PPM. `--help` lists the rest.

In rox:

1. Open Settings > Renderers and press Install, then pick the `.roxr`, or put the package or folder in the folder Reveal Folder opens. It lists switched off, and nothing runs.
2. Switch it on from its row, or pick it in a Renderer panel, a render target or Settings > Appearance > Renderer Backdrop. Confirm its card.

Each panel and target runs its own copy, only while it's on screen. rox never starts a renderer at launch. stderr goes to rox's log and the Console window (F12).

## Approval

Switching a renderer on approves exactly its files by a hash, on this machine only. A changed file, or a change to what rox can enforce on this system, switches it off until it's confirmed again, and the card shows what changed. Developer mode on a renderer folder's row approves your saves until rox quits, as long as `renderer.json` stays as approved. A running renderer keeps the code it started with.

A new `.roxr` with the same id replaces the old one and switches it off. Install refuses a package whose id a renderer folder holds. Remove drops the renderer's settings and cache folder, and deletes an installed `.roxr`. A renderer packed as a `.roxp`, or holding a `plugin.json`, is refused.

## The sandbox

On Linux a renderer runs confined from its first instruction. It reads and runs its own package, writes its cache folder, reads the system's libraries and uses the graphics card. It can't read the user's home or rox's data, open a network connection or any local socket, reach the desktop or session bus, or signal or trace other programs. A kernel too old for part of that still sandboxes the rest, and the card names each thing it can't stop. On macOS and Windows, and on a Linux kernel that can't sandbox, a renderer runs with the user's permissions.

It asks for more under `capabilities.renderer`:

```json
"renderer": {
  "label": "Gallery",
  "access": { "network": true, "read": ["library", "pictures"] }
}
```

| Ask | Grants |
|---|---|
| `access.network: true` | TCP and UDP to any address. Unix sockets stay closed. |
| `access.read` | Read-only: `library` (the library's folders), `music`, `pictures`, `videos`, `documents`, `downloads`. |
| `unconfined: true` | Runs outside the sandbox with the user's permissions. |

`palette`, `cover`, `spectrum` and `signals` under `capabilities.renderer` ask rox for the theme's colours, the playing cover, the music's spectrum and the signals it follows. `resizes`, `gpu`, `rests` and `settings` change how rox runs it. The guide's [package section](docs/03-implementation/11-renderers.md#the-package) has each key. A renderer can't declare a source, panels or providers.

## Packing and checking

Pack, beside a renderer folder in Developer mode, writes it to a `.roxr`. From a script:

```sh
roxctl renderer pack <id> <file>
roxctl renderer install <file>
rox --check bars.roxr
```

`rox --check` prints the sandbox tier, each ask and the enable card as JSON, without opening a window. [Checking a package](README_PLUGINS.md#checking-a-package) has the options.

Screenshots go under `meta.previews` with the same rules as a plugin's: see [Screenshots](README_PLUGINS.md#screenshots).
