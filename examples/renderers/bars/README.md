# Bars

An example renderer to copy: one Python file on the standard library. It draws a bar per pool signal, a stripe for the playing position and a dot under the pointer. Its manifest asks for:

| Key | Use |
|---|---|
| `"palette": true` | Bars in the theme's accent on the `stage` colour, from the first `palette` line. Without it, its own four colours. |
| `"spectrum": true` | 64 thin bars from the spectrum's log row. rox lends no spectrum to a renderer that doesn't ask. |
| `"resizes": true` | It reads the size from `hello` and each `size` line and draws at it. Without it, rox gives it one size per session and fits the picture. |

As the backdrop (`"host": "backdrop"` in `hello`), it draws at half strength. The contract is in [the renderers doc](../../../docs/03-implementation/11-renderers.md).

## Trying it

1. Press Reveal Folder on Settings > Renderers and copy this `bars` folder into it.
2. Add a Renderer panel (Panels > Visualizers > Renderer), press Pick a Renderer, pick Bars and confirm its card.
3. Play something, and add signals under Application > Signals: each one is a bar.

On a canvas with Design Mode on, right-click the empty stage, or press the plus in the canvas inspector's header, and pick Add Render Target > Bars.

It needs Python 3.7 or later on PATH as `python3` or `python`, and runs on Linux and macOS. On Windows rox hands a renderer a section handle, which Python's `mmap` can't map, so it logs that and exits.

## Making it yours

- Turn on Developer mode, the terminal button beside the renderer's switch, while you work. A running renderer keeps the code it started with: switch it off and on for the new code.
- Change `id` in `renderer.json` and rename the folder to match.
- Keep the counter odd before the pixels go in and even after. rox drops a frame whose counter is odd or moved during the copy, and refuses one whose size doesn't match. Sixty refused frames in a row stop the renderer.
- Keep honouring `pause`. rox doesn't read stdout while paused, so announcing fills the pipe and blocks.
- Keep exiting when stdin closes. rox kills a renderer still running 200 ms later.
- Print announce lines and nothing else on stdout. Anything for a person goes to stderr.
