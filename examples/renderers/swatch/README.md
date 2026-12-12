# Swatch

A test renderer for the GPU texture rox lends. It fills its target with one colour that
turns a little round the hue circle every frame, at 60 frames a second off its own clock,
so a frame that never shows or shows twice is easy to spot. Its manifest says
`"gpu": true` and nothing else.

On Windows it opens the texture `hello` describes with Direct3D 11, on the adapter whose
LUID `hello` names, clears it through an sRGB view, waits on an event query until the GPU
has done the clear, and announces `t`. Where it can't open the texture, and on Linux and
macOS, where it doesn't try, it fills the shared memory slots with the same colour and
announces those. Its first line in rox's log says which: `drawing into the GPU texture`,
or why it's on the slots.

The Windows half type-checks for `x86_64-pc-windows-gnu` and has never run on Windows.

The contract it follows is in [the renderers doc](../../../docs/03-implementation/11-renderers.md),
the Windows texture under
[On Windows](../../../docs/03-implementation/11-renderers.md#on-windows).

It's a Cargo project of its own with its own lockfile, outside rox's workspace, so rox's
build never compiles it. It depends on std, `rox-frames` with the `writer` feature and, on
Windows, the `windows` crate.

## Building it

```sh
cargo build --release --manifest-path examples/renderers/swatch/Cargo.toml
```

Make a folder for it in rox's renderers folder (Reveal Folder on the Renderers page opens
it) and copy the manifest and the build in:

```sh
mkdir <renderers>/swatch
cp examples/renderers/swatch/renderer.json <renderers>/swatch/
cp examples/renderers/swatch/target/release/swatch <renderers>/swatch/
```

On Windows the build is `swatch.exe`, the name `renderer.json` gives for `windows-x86_64`.

## Trying it

1. Swatch lists on the Settings > Renderers page, switched off.
2. Add a Renderer panel (Panels > Visualizers > Renderer), press Pick a Renderer and pick
   Swatch, then confirm its card.
3. The panel fills with one colour that turns slowly through red, yellow, green, cyan,
   blue and magenta, a full turn every four seconds. Open the Console (F12) for its line
   saying whether it draws into the texture, and rox's `renderer swatch: started at ...`
   line, which ends `lent a texture` when rox lent one.
