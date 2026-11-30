<p align="center">
  <img src="crates/rox/assets/app/rox.png" alt="rox" width="64" />
</p>

<h1 align="center">rox</h1>

<p align="center"><em>If Foobar2000 was made in the current year.</em></p>

rox is a desktop music player for large, carefully tagged local libraries, on Linux, macOS and Windows. You compose the UI from panels, share a whole look as one workspace file, and tag deeply enough to trust it with a real collection. It's written in Rust on gpui.

rox is written with AI tools. The product and UX are mine, and every change runs on my own library before it ships. Handwritten PRs are welcome.

![rox](docs/0S-screenshots/Preview_Dark.png)

<table>
  <tr>
    <th width="50%">Default</th>
    <th width="50%">CaTRoX</th>
  </tr>
  <tr>
    <td valign="top"><img src="crates/rox/assets/workspaces/Default_Dark.png" alt="Default" width="100%"></td>
    <td valign="top"><img src="crates/rox/assets/workspaces/CaTRoX_Dark.png" alt="CaTRoX" width="100%"></td>
  </tr>
  <tr>
    <th>Foobar</th>
    <th>Llama</th>
  </tr>
  <tr>
    <td valign="top"><img src="crates/rox/assets/workspaces/Foobar_Light.png" alt="Foobar" width="100%"></td>
    <td valign="top"><img src="crates/rox/assets/workspaces/Llama_Dark.png" alt="Llama" width="100%"></td>
  </tr>
</table>

## Benchmarks

One machine (Ryzen 9 5950X, Linux/Wayland), the same 50k-track library on an external SSD, every player measured through one harness. Memory is PSS across the app's process tree, "fully loaded" is when CPU settles after launch, and idle is a paused player with its window visible.

| Player     | Window up | Fully loaded  | Memory  | Idle CPU |
| ---------- | --------- | ------------- | ------- | -------- |
| rox        | 0.3 s     | 2.3 s         | 180 MB  | 0.5%     |
| Elisa      | 0.7 s     | never settles | 206 MB  | 74%      |
| fooyin     | 0.3 s     | 18 s          | 364 MB  | 0%       |
| Quod Libet | -         | 19 s          | 384 MB  | 0.2%     |
| Strawberry | 0.3 s     | 32 s          | 434 MB  | 0.8%     |
| Museeks    | -         | 3 s           | 436 MB  | 0%       |
| Tauon      | 8.7 s     | 12 s          | 2.8 GB  | 0%       |

rox ships as one binary: a 44 MB download that unpacks to 133 MB.

## Download

Builds for every platform are on the [releases page](https://github.com/zealsprince/rox/releases/latest). Release candidates are GitHub prereleases, and the in-app update check offers them with Settings > Application > Include Release Candidates on.

- Arch Linux: [`rox-player`](https://aur.archlinux.org/packages/rox-player) (from source) or [`rox-player-bin`](https://aur.archlinux.org/packages/rox-player-bin) on the AUR.
- Flatpak: `flatpak install rox-v*.flatpak` on the bundle from the release.
- AppImage: `chmod +x` it and run it. AppImageUpdate can update it.
- Linux tarball: unpack it and run `./rox`.
- macOS: open the DMG and drag `rox` into Applications.
- Windows: run the setup, or unzip the portable zip and run `rox.exe`. If SmartScreen objects, More info > Run anyway.

On Linux, Japanese, Chinese and Korean text needs the static Noto Sans CJK fonts. NixOS and Fedora ship the variable ones, which rox can't use, so install `noto-fonts-cjk-sans-static` or `google-noto-sans-cjk-fonts`.

## Command line

- `rox <files or folders>` plays them now. A folder expands to the audio files directly inside it.
- `rox <file>` with a `.roxw`, `.roxo`, `.roxp` or `.roxr` opens it, as a double-click does.
- `--enqueue`, `-e` appends the files to the queue instead.
- `--new-instance` starts a second rox on the same data directory. Without it, files go to the rox already running.
- `--portable` keeps all data in `rox-data` beside the executable. An empty file named `portable` there, or the toggle under Settings > Application, makes it stick.
- `--check <file>` checks a package without opening a window ([details](README_PLUGINS.md#checking-a-package)).

## File types

| File | What it is | Made by | Holds | Names, without holding |
|---|---|---|---|---|
| `.roxw` | A workspace: a whole look | Settings > Workspace > Export | The layouts, palette and appearance, its images, shaders and signals, and up to six screenshots | The plugins and renderers it needs |
| `.roxo` | An object: one canvas item, often a group | Export Object on a canvas item | The item, its images, shaders and signals, and screenshots | The plugins and renderers it needs |
| `.roxp` | A plugin | Pack on the Plugins page in Developer mode | The program, its `plugin.json` manifest and screenshots | Programs it expects installed |
| `.roxr` | A renderer | Pack on the Renderers page in Developer mode | The program, its `renderer.json` manifest and screenshots | Programs it expects installed |

Each is a zip. Opening one never applies, places or runs anything until you confirm it, and a plugin or renderer lists switched off.

## Plugins, renderers and the catalogue

A plugin adds a music source to the library through a program it ships. rox publishes no plugins for any service. The [plugin guide](README_PLUGINS.md) has the protocol, and [`examples/plugins`](examples/plugins/) has three to copy.

A renderer is a program that draws a picture in a Renderer panel, on a canvas, or behind the panels. The [renderer guide](README_RENDERERS.md) covers installing and writing one.

Plugins and renderers run in a sandbox on Linux. See [SECURITY.md](SECURITY.md) for the trust model.

Application > Catalog lists reviewed workspaces, renderers, plugins and objects. An install is checked against the catalogue's size and checksum, then confirmed like a file opened from disk. A `rox://install/<id>` link opens the catalogue on that package.

## Building from source

With Nix, the dev shell has the toolchain and runs the vendor scripts on entry:

```sh
nix develop
cargo run
```

Without Nix you need stable Rust, cmake and gpui's system libraries. On Debian or Ubuntu:

```sh
sudo apt-get install -y pkg-config libasound2-dev libfontconfig1-dev \
  libwayland-dev libxkbcommon-x11-dev libx11-dev libxcb1-dev libvulkan-dev \
  libssl-dev cmake
./scripts/vendor-gpui.sh
./scripts/vendor-projectm.sh
cargo run
```

On macOS you also need Xcode, plus its Metal toolchain on Xcode 26: `xcodebuild -downloadComponent MetalToolchain`.

Copying `.env.template` to `.env` bakes in the optional Last.fm, Discord and AcoustID keys. In a debug build, `cargo run -- --fresh` runs against a scratch data directory, away from your real library and settings.

## Spec, bugs and chat

The [docs index](docs/README.md) holds the spec, and the [vision](docs/01-product/01-vision.md) says what's in scope. Bugs and feature requests go in the [issue tracker](https://github.com/zealsprince/rox/issues/new/choose). Chat is `#rox` on `irc.hivecom.net`, or the [web chat](https://hivecom.net/chat?channel=rox).
