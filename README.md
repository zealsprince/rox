<p align="center">
  <img src="crates/rox/assets/app/rox.png" alt="rox" width="64" />
</p>

<h1 align="center">rox</h1>

[<img width="1830" height="1008" alt="Splash" src="https://github.com/user-attachments/assets/f733e6fe-f2be-47a7-b3d3-60f28243dbf3" />](https://rox.music/)

rox is a desktop music player for people with large, carefully tagged local libraries.
The UI is panels you compose yourself, duplicate with independent configs, and pop out
into real OS windows. Themes are token sets a person can share. Tagging is deep enough
to trust with a real collection, and the whole thing stays fast at tens of thousands of
tracks. Rust, built on gpui, with Linux, Mac, and Windows all first-class. If it doesn't
start in under a second, it isn't rox.

<details>
<summary><strong>The feature rundown</strong></summary>
<br>

| Area      | What's there                                                                                                                                                                                                        |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Library   | Parallel scanner reading full tags, true durations, and each file's own codec, sample rate, and bit depth, live folder watching that handles renames, files with unreadable tags indexed by filename so nothing silently drops, folder tree, filters, and search, cue sheets whose tracks become real rows instead of one long file, a quick-play box over the whole workspace on one key, a duplicate finder that groups copies and trashes the ones you don't keep, ffmpeg-backed conversion writing into a folder pattern you name, sort names read from the files or filled in from MusicBrainz, romanized readings for Japanese, Korean, and Chinese names, and a Library Health window of tiles that open the tracks missing each tag or the pass that fixes them |
| Playback  | Gapless single-stream engine, queue with shuffle, repeat, and play-next, endless play that refills the queue from your browse order, from what you've neglected, or from what the current track sounds like, crossfade that leaves album-contiguous boundaries alone, recovery when an audio device disappears, media keys and now-playing integration on all three platforms, A-B repeat with no gap at the splice, a speed control from half to double speed with the pitch following it or kept where it was, a pitch shift of up to an octave either way, a cover disc you can hold and scratch, a sleep timer that lets the current track finish, and bookmarks you drop with a key, shown as chevrons on the seek strip and waveform and listed in their own panel |
| Sound     | Optional local analysis describing how each track actually sounds, driving a sortable Similar column, Play Similar, and a nearest-by-sound shuffle. The built-in extractor needs no download; PANNs CNN10 or a weights file of your own if you want a heavier ear. Nothing leaves the machine |
| Audio     | A ten-band equalizer in a window of its own, ReplayGain off the tags (Opus R128 gains included) with an EBU R128 pass for the files no tagger ever measured, Opus decoded in pure Rust, windowed-sinc resampling, and an exclusive output mode (ALSA, WASAPI, CoreAudio) that reports the format the hardware accepted |
| Panels    | Around fifty panel types (library, queue, history, bookmarks, playlists, lyrics, cover, biography, artist and genre grids, spectrum, spectrogram, oscilloscope, waveform, VU, milkdrop), composed freely, duplicated with independent configs, popped out into OS windows, saved as named presets, drawers that slide out over a panel and a mini layout you shrink into, and a design mode switch so a finished layout stays put |
| Theming   | Workspaces as single shareable files (layout, palette, appearance) in a folder you can drop a bundle into, palette tinting from the playing album's cover per window, light and dark following cover brightness |
| Shaders   | Music-reactive WGSL shaders in a panel or over the whole window: multi-pass pipelines, cover-art and image bindings, shipped examples or your own files, and a signals window for tuning what drives them. Shaders are included in workspace bundles and never run without your approval |
| Milkdrop  | MilkDrop presets through libprojectM, in a panel or as a backdrop behind every window over the blurred cover art, with a preset browser (thumbnails, favourites, rotation over the library, one folder, or your favourites, and a lock), colour modes that keep the preset's palette, flip it for the light theme, paint it in the theme's, or tint it from the playing cover, and a render thread that stops when nothing plays |
| Tagging   | Full tag editor with atomic writes, batch edits, and find and replace over a batch (literal or regex, previewed with a count), multi-value genres with merges kept as a library opinion rather than a tag write, ratings stored in the files themselves (FMPS and POPM), online tag and cover lookup through MusicBrainz, iTunes, Deezer, and TheAudioDB, artist biographies, and a pass that embeds what rox stores (lyrics, gains, acoustic descriptions) into the files so another player reads it too |
| Lyrics    | Synced and plain lyrics from sidecar files, tags, or lrclib, with an in-panel editor that writes back where it read from                                                                                              |
| History   | A full listen log driving the history panel and stats window, Last.fm, ListenBrainz, and Libre.fm scrobbling at one shared threshold, with Last.fm favourites and loved tracks synced in both directions                                                                          |
| Playlists | Favourites, drag reorder across playlists, M3U, PLS, and XSPF import and export, smart playlists that stay a query with their own sort and limit, entries that persist when their files leave and come back                            |
| Sharing   | Discord rich presence whose card lines are patterns over the playing track, with optional Last.fm and YouTube buttons and a pick of which line shows beside your name in the member list, and an Icecast source client that pushes what rox plays out as MP3, connecting outward only so an unreachable server never touches local playback |
| Language  | Follows the OS by default, with numbers, dates, and plurals rendered per locale, and imports any [language from a file](#languages): German, French, Italian, Spanish, Brazilian Portuguese, Russian, Ukrainian, Japanese, and Simplified Chinese come with each release |
| Control   | A JSON-RPC socket keyed to the data directory that reads the library, drives the transport and queue, and pushes playback, track, and queue events, with a `rox-mcp` proxy beside the app so an MCP client can ask what's playing, search the library, work the transport, read the queue, and start scans and analysis passes. The proxy stays off until you turn AI features on, and every tool call rechecks the toggle |
| System    | Tray with quit-to-tray, one instance per data directory, portable mode, a self-updater that checksum-verifies the release and stages it beside the running build (notify-only where the install folder isn't writable), a keymap where every shortcut rebinds, chords included, and a tasks window for the long library jobs with time estimates measured on your own machine |

</details>

## Benchmarks

All first-party numbers: one machine (Ryzen 9 5950X), the same 60,000-track
library, every player measured through one harness. Window up, fully loaded and
memory are the median of five launches with the library already imported, from
the hard drive. "Loaded" is when CPU settles after launch, and idle is a player
with its window visible and nothing playing. The first import is one run from an
empty profile, with the library on an SSD and on a hard drive. Memory is PSS
across the full process tree on Linux and the private working set on Windows, so
compare within one table.

Linux:

| Player     | Window up | Fully loaded | Memory | Idle CPU | First import SSD | First import HDD |
| ---------- | --------- | ------------ | ------ | -------- | ---------------- | ---------------- |
| rox        | 0.20 s    | 0.76 s       | 164 MB | 0.3%     | 37 s             | 11 min 28 s      |
| Elisa\*    | 1.3 s     | 10 s         | 180 MB | 16%      | 2 min 32 s       | 21 min 55 s      |
| fooyin     | 1.4 s     | 4.8 s        | 425 MB | 0.05%    | 1 min 14 s       | 15 min 37 s      |
| Museeks\*  | 1.1 s     | 7.0 s        | 469 MB | 0.03%    | 3 min 43 s       | 23 min 00 s      |
| Quod Libet | 5.1 s     | 8.3 s        | 455 MB | 0.1%     | 1 min 56 s       | 14 min 22 s      |
| Strawberry | 0.79 s    | 5.8 s        | 506 MB | 4.2%     | 1 min 17 s       | 17 min 02 s      |
| Tauon      | 0.72 s    | 2.5 s        | 393 MB | 0.03%    | 4 min 24 s       | 19 min 40 s      |

\* Left out part of the library.

Windows:

| Player      | Window up | Fully loaded | Memory | First import SSD | First import HDD |
| ----------- | --------- | ------------ | ------ | ---------------- | ---------------- |
| rox         | 0.29 s    | 0.94 s       | 98 MB  | 1 min 09 s       | 7 min 16 s       |
| AIMP        | 0.67 s    | 1.3 s        | 165 MB | 8 min 38 s       | 22 min 17 s      |
| foobar2000  | 0.11 s    | 5.7 s        | 28 MB  | 6 min 49 s       | 19 min 19 s      |
| MediaMonkey | 1.4 s     | 10 s         | 174 MB | 11 min 16 s      | 25 min 02 s      |
| MusicBee    | 2.2 s     | 3.7 s        | 64 MB  | 7 min 13 s       | 21 min 10 s      |

The same players with 10,000 tracks, the launch figures from the SSD, every run
behind these figures and the data as CSV are at
[rox.music/benchmarks](https://rox.music/benchmarks).

rox pulls full tags and true durations from every file on import instead of
skimming headers, so the library you browse matches what's actually in the
files. Importing the 60,000 tracks it read 14.5 GB from the drive, where the
other Linux players read between 54 and 94 GB. With 10,000 tracks on an SSD the
import takes 9 seconds.

rox ships as one binary: a 56 MB download that unpacks to 167 MB. Tauon's Flatpak is a
[135 MB download](https://flathub.org/apps/com.github.taiko2k.tauonmb), the
Spotify client idles between 300 and 900 MB. Foobar2000 itself stays lean, but
you knew that, that's the point.

## Why

I loved Foobar2000 because of panel UI you build yourself, a theme community on top of it
(CaTRoX, NekoRoX, Georgia), and tag and library management that held up at scale. That
stack is stranded on Windows, and nothing on Linux or Mac covers all three legs: Tauon's
tagging is shallow, Strawberry isn't composable, Quod Libet isn't something you'd theme.

Oh right, and it needs to be native, everywhere.

I've been working on and off on variations of rox over the years through Golang and its
fragmented GUI ecosystem. I landed on Wails but work on it was sporadic and I still had
my Foobar setup. Progress took ages because making a GUI app on Go maybe isn't the best
or maybe I'm just bad at it, but as I progressed, I also noticed that I was just doing
another webapp which killed a lot of my motivation to make a true spiritual successor
to Foobar2000 in my mind. It had to be fast, it had to be native, it had to look as
close as possible to CaTRoX.

Jump to the start of 2026 and I did a full-time move to Linux. Because of how CaTRoX
(and my NekoRoX fork) is built with tons of random workarounds, Internet Explorer
essentially running in panels and so on and so forth, it's just a pain to run through
Wine and it really surfaces just how hacky everything is put together. It feels like
the foundation isn't solid and everything is just one OS change away from exploding again.

I've been working on [Orbit](https://github.com/hivecom/orbit) on the side and wanted to
do an evaluation of [gpui](https://gpui.rs/) since I use [Zed](https://zed.dev/) and I
very much love the vision of going back native. I've been loving working with it for
prototypes and I realized I had most of the foundation written and all I had to do
is start mapping it over. So that's what I did. And now we have a new native player.

Even as a rewrite on an existing foundation, a project this size by one person invites
the question, so to be clear:

**rox is written with AI tools.**

I'm building it as the music player I want to use myself, and I can only deliberately
work on so many projects at once. That's what lets one person keep the release pace and
turn feedback around quickly. The product and UX are mine and everything that lands runs
on my own library first.

If that's a dealbreaker, that's alright. If you'd rather contribute handwritten code,
PRs are welcome.

## Screenshots & Additional Workspaces

A workspace is a whole look in one shareable file: layout, palette, appearance.
These all ship in the box, one click away on the welcome window or in settings:

<table>
  <tr>
    <th width="50%">(Default / NekoRoX)</th>
    <th width="50%">CaTRoX</th>
  </tr>
  <tr>
    <td valign="top"><img src="crates/rox/assets/workspaces/Default_Dark.png" alt="Default" width="100%"></td>
    <td valign="top"><img src="crates/rox/assets/workspaces/CaTRoX_Dark.png" alt="CaTRoX" width="100%"></td>
  </tr>
  <tr>
    <th>Critters</th>
    <th>Diffuse</th>
  </tr>
  <tr>
    <td valign="top"><img src="crates/rox/assets/workspaces/Critters_Dark.png" alt="Critters" width="100%"></td>
    <td valign="top"><img src="crates/rox/assets/workspaces/Diffuse_Dark.png" alt="Diffuse" width="100%"></td>
  </tr>
  <tr>
    <th>Evergreen</th>
    <th>Foobar</th>
  </tr>
  <tr>
    <td valign="top"><img src="crates/rox/assets/workspaces/Evergreen_Dark.png" alt="Evergreen" width="100%"></td>
    <td valign="top"><img src="crates/rox/assets/workspaces/Foobar_Light.png" alt="Foobar" width="100%"></td>
  </tr>
  <tr>
    <th>Llama (WinAmp)</th>
    <th>Metro</th>
  </tr>
  <tr>
    <td valign="top"><img src="crates/rox/assets/workspaces/Llama_Dark.png" alt="Llama" width="100%"></td>
    <td valign="top"><img src="crates/rox/assets/workspaces/Metro_Dark.png" alt="Metro" width="100%"></td>
  </tr>
  <tr>
    <th>Phosphor</th>
  </tr>
  <tr>
    <td valign="top"><img src="crates/rox/assets/workspaces/Phosphor_Dark.png" alt="Phosphor" width="100%"></td>
  </tr>
</table>

## Download

Grab your platform's build from the [releases page](https://github.com/zealsprince/rox/releases/latest).
Release candidates ship ahead of a release as GitHub prereleases; the in-app update check
offers them once you turn on Include Release Candidates under Settings > Application.

- **Linux**
  - **Arch Linux** - Available on the AUR as [`rox-player`](https://aur.archlinux.org/packages/rox-player), built from source, or [`rox-player-bin`](https://aur.archlinux.org/packages/rox-player-bin), the prebuilt release tarball.
  - **Flatpak** - Download the `.flatpak` bundle from the release and run `flatpak install rox-*.flatpak`; the runtime comes from Flathub.
  - **AppImage** - Download it, `chmod +x` it, and run it. The first launch offers a menu entry. It carries update information, so AppImageUpdate and the launchers that use it can update it with a delta download.
  - **Tarball** - Unpack the tarball and run `./rox`.
- **macOS** - Open the DMG and drag `rox` into Applications.
- **Windows** - Run the setup, and rox lands in your Start menu. Prefer portable? Unzip
  the zip anywhere and run `rox.exe`. If SmartScreen objects, More info > Run anyway.

On Linux, Japanese, Chinese and Korean text needs the static Noto Sans CJK fonts to draw
quickly. NixOS and Fedora install the variable ones by default, which rox can't use as a
fallback, so add `noto-fonts-cjk-sans-static` or `google-noto-sans-cjk-fonts`.

## Command line

- `rox <files or folders>` - play them now, replacing what's loaded. Folders expand to
  the audio files directly inside them.
- `rox <file.roxw>`, `rox <file.roxo>`, `rox <file.roxp>` or `rox <file.roxr>` - open a
  workspace, an object, a plugin or a renderer, as [File types](#file-types) describes. Double-clicking the file, or dropping
  it on the window, does the same.
- `--enqueue` / `-e` - append the given files to the up-next queue instead of playing.
- `--help` / `-h` / `help` - list what rox takes on the command line and exit.
- `--version` / `-V` - print the version and exit, without starting rox.
- `--new-instance` - start a second rox against the same data directory. Without it a
  launch hands its files to the rox already running, which raises its window and takes
  them.
- `--portable` - keep all data (library, settings, caches) in a `rox-data` folder beside
  the executable for this run. To stay portable across launches, drop an empty file named
  `portable` next to the executable, or flip the toggle under Settings > Application.
- `rox ctl <command>` - control the rox that's running: playback, the queue, library
  search. `rox ctl help` lists the commands. It works once Enable rox ctl is on under
  Settings > Application.

## File types

rox makes and opens four kinds of file. Each is a zip under its own extension, with a card
that says who made it and what it is.

| File | What it is | Made by | Holds | Points at, without holding |
|---|---|---|---|---|
| `.roxw` | A workspace: a whole look | Settings > Workspace > Export | The layouts, palette and appearance, every image the look uses, its shaders and signals, and up to six screenshots | The plugins and renderers it needs, by id |
| `.roxo` | An object: one canvas item, often a group | Export Object on a canvas item | The item, the images it uses, the shaders and signals it relies on, and screenshots | The plugins and renderers it needs, by id |
| `.roxp` | A plugin | Pack on the Plugins page in Developer mode | The program, its `plugin.json` manifest saying what it asks for, and screenshots | Programs it expects to find installed, by name |
| `.roxr` | A renderer | Pack on the Renderers page in Developer mode | The program, its `renderer.json` manifest saying what it asks for, and screenshots | Programs it expects to find installed, by name |

A workspace or an object never carries a program. When one needs a plugin or a renderer,
it names it, and rox says what's missing and offers to find it in Add-ons. That
package is installed and switched on by itself, through its own card.

Opening a file never applies, places or runs anything. A workspace joins your saved
workspaces and asks before it replaces the look. An object joins your objects and is
offered to the canvas in front. A plugin or a renderer lists on its own settings page,
switched off until you switch it on.
Shaders inside a workspace or an object are approved the same way.

The Windows installer also offers rox for the audio formats it plays, in Open with and under
Windows' Default apps, and leaves the player you have as the default. Once rox is the default
for a format, its files take the icon in the `icons` folder beside `rox.exe`, such as
`mp3.ico`. Replace one to restyle that format: an update leaves the icons alone.

## Languages

rox follows the system's language, and Settings > Appearance > Language picks another. The
list there can grow: Import a Language takes an `.ftl` file, adds the language and switches to
it. Get Languages opens the release your rox came from, where `rox-<version>-languages.zip`
holds a file for each language. Unpack it and import the one you want.

rox keeps its own copy in the `languages` folder of its data folder. Import a newer file for the
same language to replace it, and use Remove under Imported Languages to take it out. A file for
a language that's built in is used instead of the built-in text until you remove it. Texts a
file doesn't have are shown in English. The file words every button and question in rox, so
import one only from someone you trust.

To translate rox or try out a change, copy
[`en-CA/rox.ftl`](crates/rox-i18n/locales/en-CA/rox.ftl), which is in the
[Fluent](https://projectfluent.org) format, and set the two messages at its top:

```
language-code = sv
language-name = Svenska
```

`language-code` is the language's tag, like `sv` or `pt-BR`, and `language-name` is what the
language calls itself. Without a `language-code` the file's name says the language, as in
`sv.ftl`. It doesn't have to be a language rox comes with. Import the file, and import it again
after each change. A file rox can't read is refused with the line that's wrong. A message that
uses a variable the English one doesn't, or refers to something that isn't there, is left out
and listed in the log.

## Plugins

A plugin brings a source from outside rox into the library: rox browses, searches, syncs
and plays it through a program the plugin supplies. A plugin is a `.roxp` file you
install from the Plugins settings page, and nothing in it runs until you switch it on
there. rox doesn't publish plugins for any service. It publishes
the protocol in the [plugin guide](README_PLUGINS.md) and an example
to copy in [`examples/plugins/tones`](examples/plugins/tones/). A renderer is a `.roxr`,
built the same way under names of its own, and draws a Renderer panel, a render target on
a canvas, or the backdrop behind the panels. It's switched on from the Renderers settings page, and the
[renderer guide](README_RENDERERS.md) says how to install and write one.

Both run in a sandbox. A plugin or renderer can't read your files or rox's data and has no
network unless its manifest asks for more, and everything it asks for is listed on the card
you approve before it runs. A plugin that names the hosts it talks to is held to them. What
the sandbox can't hold back on your system is listed on the card too. The guides have the
details for
[plugins](README_PLUGINS.md#the-sandbox) and [renderers](README_RENDERERS.md#the-sandbox).

## Add-ons

Application > Add-ons browses workspaces, renderers and plugins that were
reviewed before they were listed. Install downloads one, checks it against the size and checksum that
Add-ons states, and hands it to the same path a file opened from disk takes, with the
same confirm. Nothing applies, places or switches on until you say so. An install button
on a web page is a `rox://install/<kind>/<id>` link, which opens Add-ons on that package and
leaves pressing Install to you. Settings > Application > Add-ons Address points rox at
another address; left empty, it reads rox's own.

The same listing is on the web at [addons.rox.music](https://addons.rox.music), where
each package has an install link.

## Development

With Nix:

```sh
nix develop
cargo run
```

The dev shell has the Rust toolchain and the Linux libraries gpui loads at runtime.
If you use direnv, `direnv allow` gets you the same shell on cd. The first build
compiles the whole gpui tree and takes a few minutes.

On a Mac you also need Xcode installed, nix or not: gpui compiles Metal shaders at
build time and nix can't ship Apple's Metal toolchain. On Xcode 26 that toolchain is
a separate one-time download: `xcodebuild -downloadComponent MetalToolchain`.

Without Nix you need stable Rust, cmake, and gpui's system libraries from your distro
(Wayland, X11, Vulkan, xkbcommon, fontconfig, alsa); every Rust dependency comes from
crates.io. cmake is there because the milkdrop visualizer builds libprojectM from
source. On Debian or Ubuntu that's:

```sh
sudo apt-get install -y pkg-config libasound2-dev libfontconfig1-dev \
  libwayland-dev libxkbcommon-x11-dev libx11-dev libxcb1-dev libvulkan-dev \
  libssl-dev cmake
```

Run both vendor scripts once before building (the nix shell does this on entry):

```sh
./scripts/vendor-gpui.sh      # gpui and gpui-component, plus the patches under patches/
./scripts/vendor-projectm.sh  # the pinned libprojectM that rox-milkdrop-sys compiles, plus patches/projectm/
```

Neither tree is checked in, and both are hard requirements: `[patch.crates-io]` points at
`vendor/gpui`, so cargo won't even resolve without it, and rox-milkdrop-sys's build script
refuses to run without `vendor/projectm`.

Copy `.env.template` to `.env` to bake service identities into the binary at
compile time: `LASTFM_API_KEY` and `LASTFM_API_SECRET` for one-click scrobbler
connect, `DISCORD_APPLICATION_ID` for rich presence, `ACOUSTID_CLIENT_KEY` for
identifying tracks by sound. Exported environment variables win over the file. A
build without any of them works the same minus those integrations, and the
settings pages take your own Last.fm pair and AcoustID key at runtime either way.

A `.env` added after a first build is picked up once rox-net's build script
runs again: `touch crates/rox-net/build.rs`.

Last.fm ties its API to a Pro subscription on the account that owns the key.
Using rox with the pair a release build carries needs nothing from you. A pair
you register yourself needs Pro to create. Without Pro on its account it still
scrobbles and connects, and every other call is refused with error 33, so loved
tracks, the play history import, artist pages and the scrobble counts in Track
Info stay empty.

Debug builds accept a `--fresh` flag that runs rox against a wiped scratch data
directory in the OS temp folder, so `cargo run -- --fresh` goes through the first-run
experience without touching your real settings or library. Release builds ignore it.

## Bugs & Feature Requests

Something broke, or rox is missing the thing that would make it yours?
[Open an issue](https://github.com/zealsprince/rox/issues/new/choose). The forms only ask
for the essentials; repro steps, recordings, or a file that triggers the problem are all
welcome extras. If neither form fits, a blank issue is fine too.

## Chat

`#rox` is on `irc.hivecom.net`. Quick questions, workspace show-and-tell, or kicking an
idea around before it's an issue all fit there. No client handy? The [web chat](https://hivecom.net/chat?channel=rox)
works from the browser and opens straight into the channel.

Yes, IRC. You're looking at a Foobar2000 successor, what did you expect.
