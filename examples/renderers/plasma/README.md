# Plasma

An example renderer in Rust. It draws a plasma on the CPU at 60 frames a second, sped up by the signals, tinted by the playing position, with a ring under the pointer. It writes frames through `rox_frames::Writer` from rox's own crate. The contract is in [the renderers doc](../../../docs/03-implementation/11-renderers.md).

Its manifest says `"resizes": true`, so it draws each new `size` with `Writer::frame_at` without restarting. It declares two settings, shown in the canvas inspector and a Renderer panel's settings: Look switches as soon as the `settings` line comes, and Frames a Second is read at start, so its `apply` is `restart`. Copy those entries in `renderer.json` for settings of your own.

It's a Cargo project with its own lockfile outside rox's workspace, depending on std and `rox-frames` with the `writer` feature.

## Building it

```sh
cargo build --release --manifest-path examples/renderers/plasma/Cargo.toml
mkdir <renderers>/plasma
cp examples/renderers/plasma/renderer.json <renderers>/plasma/
cp examples/renderers/plasma/target/release/plasma <renderers>/plasma/
```

`<renderers>` is the folder Reveal Folder on the Renderers page opens. On Windows the binary is `plasma.exe`. A renderers folder on a `noexec` mount fails the start with "Permission denied".

## Trying it

1. With the folder in place, Plasma lists on Settings > Renderers.
2. Add a Renderer panel (Panels > Visualizers > Renderer), press Pick a Renderer, pick Plasma and confirm its card.
3. Play something with a few signals in the pool (Application > Signals).

On a canvas with Design Mode on, right-click the empty stage and pick Add Render Target > Plasma. Developer mode on the renderer's row shows Pack, which writes a `.roxr`.

A renderer that draws on the GPU and reads back is covered under [A GPU renderer](../../../docs/03-implementation/11-renderers.md#a-gpu-renderer).
