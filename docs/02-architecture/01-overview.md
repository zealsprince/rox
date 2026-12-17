# Architecture Overview

How rox is structured, where the boundaries are, and the trades each choice makes. This
consumes the [product spec](../01-product/) and hands contracts down to
[implementation](../03-implementation/). It doesn't write the code and it doesn't
sequence the build.

## Constraints inherited from product

The requirements this structure has to honor, from [scope](../01-product/03-scope.md):

- All three desktop platforms first-class (Linux, Mac, Windows).
- Fast on a huge library: tens of thousands of tracks, no felt lag on scan, browse,
  search, or tag edit.
- Deep tag editing over that library, safely and in bulk.
- Composable panels that reorder, split, resize, duplicate with independent configs, and
  pop out into real OS windows.
- Themes as tokens, layouts as shareable artifacts, no scripting layer.
- Visualizers as a first-class surface.
- Local-first and fully offline: playback, browse, search, and tag editing never depend
  on the network. Enrichment (scrobbling, tag lookup, lyrics) is allowed on top. Built
  on gpui.
- Streaming sources are extensions, so track identity is source-qualified and playback
  keeps a command-in, state-out seam a second source engine can implement. See
  [source extensibility](#source-extensibility).
- Broad-format local playback and tagging, with MP3 and FLAC as the core formats and
  contracts that stay format-agnostic.
- Listening history as a durable record: real listens are written to disk as events keyed
  to track identity, off the audio path, never as bare counters.

## System overview

rox is one process with four ownership domains that talk over channels, not shared
locks. The split follows the hard constraint that the audio output callback runs on an
OS real-time thread and must never block, allocate, or touch the database or UI.

```
        ┌─────────────────────────── UI domain (gpui main thread) ───────────────────────────┐
        │  panel shell + dock + pop-out windows   theming   all views (Render)                │
        │  holds Entity handles to shared state, pulls state, never blocks                    │
        └───▲─────────────▲──────────────────▲──────────────────▲──────────────────▲──────────┘
            │ cmd/event    │ query/events     │ read tags/commit │ thumbnail req    │ frames
            │              │                  │                  │                  │
    ┌───────┴──────┐ ┌─────┴────────┐ ┌───────┴───────┐ ┌────────┴───────┐ ┌────────┴────────┐
    │  Playback    │ │  Library     │ │  Metadata     │ │  Artwork       │ │  Visualizer     │
    │  engine      │ │  service     │ │  writer       │ │  service       │ │  subsystem      │
    │              │ │              │ │               │ │                │ │                 │
    │ decode thr.  │ │ SQLite (WAL) │ │ lofty + safe  │ │ thumb SQLite   │ │ FFT analysis    │
    │ + RT output  │ │ + in-mem     │ │ atomic write  │ │ + resize pool  │ │ + waveform      │
    │ callback     │ │ projection   │ │ layer         │ │ + texture LRU  │ │ cache           │
    │ + gapless    │ │ + scanner    │ │               │ │                │ │                 │
    │   queue      │ │ (jwalk+rayon)│ │               │ │                │ │                 │
    └──────┬───────┘ └──────────────┘ └───────┬───────┘ └────────────────┘ └────────▲────────┘
           │ PCM tap (rtrb SPSC ring) ─────────┼──────────────────────────────────────┘
           │                                   │ writes -> reindex request
           └───────────────────────────────────┘
```

The four domains:

- **UI** owns every view and the panel system. It holds gpui `Entity` handles to shared
  state (current track, playback position, library projection) and re-renders when told.
  It runs on the gpui main thread and must stay responsive, so anything slow is a message
  to another domain, never a blocking call.
- **Playback** owns the audio pipeline end to end: a decode thread feeding a real-time
  output callback, the gapless queue, ReplayGain and the processing chain, and the PCM
  tap that drives visualizers. It takes commands (play, pause, seek, enqueue) and emits
  state.
- **Library** owns the catalog: the SQLite store on disk, an in-memory projection for
  instant browse, the filesystem scanner, and search. It answers queries and emits change
  events. The play history record is stored in the same SQLite database, appended from
  playback state and queried for stats ([components](02-components.md#play-history)).
- **Support services** (metadata writer, artwork, visualizer analysis) are narrower and
  attach to the two big domains.

Each component's responsibility, boundary, and contract is in
[Components](02-components.md). The cross-cutting performance, failure, platform, and
cost model is in [Non-functional model](03-non-functional.md).

## Source extensibility

Product delivers streaming sources through plugins rather than core code
([scope](../01-product/03-scope.md)). The structure above already has the seams that
matter, so honoring the constraint costs two calls, not a redesign:

- **Track identity is source-qualified.** The library keys tracks by (source, path, sub),
  and local files are the first source. This is cheap in the initial schema and a painful
  migration to retrofit. It also keeps a unified multi-source library possible.
- **Playback is already a contract.** Commands in, state out, PCM tap out. A source that
  can provide rox decodable audio (files a server serves, audio bytes a plugin streams)
  feeds the existing engine and gets everything: gapless, ReplayGain, visualizers. A
  source that can't gets remote control, with local output capture as a fallback tap so
  visualizers still work when the audio plays on this machine. The visualizer subsystem
  drains the same ring either way.

What a source is, and how the first ones arrive, is [ADR
29](decisions/29-adr-source-contract.md): a catalog synced into library rows under the
source's own id, plus a playable reference on each row that core's transport opens. The
first two, Subsonic and web radio, are written in-process, and the shared trait waits
for a second source client. ADR 29's amendments add what a plugin source needs. A
plugin row stores no URL: the engine opens a stream the plugin serves and decodes its
bytes like a file, with the current and next entries opened ahead of time. And a
plugin's rows come from synced collections and single picks, tracked by membership, so
syncing one collection never prunes another's rows. A pick plays without joining the
library; Add to Library is what keeps a single track.

Plugins are [ADR 30](decisions/30-adr-plugins.md): a folder the user drops in, run as a
subprocess over stdin and stdout, declaring capabilities from a closed set. A plugin can
add a source under `plugin:<id>` that rox browses, searches, syncs, and streams through
it, and list panel presets of core kinds under its name in Add Panel. It never runs code
in the UI, touches the engine, or connects to the control socket. Its timeouts, read
size and buffering come from the #8 prototype's numbers in
[research 04](../0R-research/04-plugin-host.md). [ADR
32](decisions/32-adr-plugin-packages.md) makes a `.roxp` package the shared form,
unpacked into a folder of rox's own before it runs, with the folder kept for authoring.
A renderer is the same package under names of its own, a `.roxr` with a `renderer.json`
([ADR 37](decisions/37-adr-render-targets.md)).

## Decisions (ADRs)

Each ADR records the call, the alternatives weighed, and what it costs. They're in
[decisions/](decisions/), one file each.

| ADR | Call | Status |
|-----|------|--------|
| [1 - gpui](decisions/01-adr-gpui.md) | gpui as the UI framework | Decided |
| [2 - Audio stack](decisions/02-adr-audio-stack.md) | cpal + Symphonia directly, not rodio | Decided |
| [3 - Gapless](decisions/03-adr-gapless.md) | Single-stream, swap-decoder queue | Decided |
| [4 - Tagging](decisions/04-adr-tagging.md) | lofty plus an atomic-write layer we own | Decided |
| [5 - Library store](decisions/05-adr-library-store.md) | SQLite source of truth plus in-memory projection | Decided |
| [6 - Search](decisions/06-adr-search.md) | In-memory substring first, FTS5 next, tantivy only if needed | Decided |
| [7 - Panels](decisions/07-adr-panels.md) | gpui primitives with gpui-component as the widget baseline | Decided |
| [8 - Visualizer rendering](decisions/08-adr-visualizer-rendering.md) | Spectrum and waveform on gpui primitives, generative visuals only as GPU shaders | Decided; shader API added by its amendment, chains by 23 |
| [9 - Audio output](decisions/09-adr-audio-output.md) | Output layer swappable, bit-perfect deferred | Decided; deferral ended by 19 |
| [10 - Theming](decisions/10-adr-theming.md) | Palette as data behind one setter, CPU-baked backdrop | Decided |
| [11 - Play history](decisions/11-adr-play-history.md) | Append-only listen events in the library store | Decided; Unknown rows for unmatched scrobbles and loves added by its amendment |
| [12 - Design tokens](decisions/12-adr-design-tokens.md) | Non-color tokens as consts beside the palette | Decided |
| [13 - Panel theming](decisions/13-adr-panel-theming.md) | Sparse palette override per panel in config | Decided |
| [14 - Online providers](decisions/14-adr-online-providers.md) | Per-domain provider traits for online enrichment | Decided; plugins behind the traits added by its amendment, the Add-ons fetches added with 36, XLRC sheets and saves over the found sheet by its 2026-12-15 amendment |
| [15 - Shared query](decisions/15-adr-global-filter.md) | App-wide search entity panels follow by default, opt out per view | Decided |
| [16 - Play queue](decisions/16-adr-play-queue.md) | Mutable timeline the engine owns, playlists in the library store | Decided |
| [17 - Queue continuation](decisions/17-adr-queue-continuation.md) | Single provider feeding the live timeline | Decided; a context bringing its own provider added by its amendment |
| [18 - Tag editor](decisions/18-adr-tag-editor.md) | Shared batch form plus a per-file table, not foobar's per-field step-in | Decided |
| [19 - Processing chain](decisions/19-adr-processing-chain.md) | DSP chain pre-ring on the decode thread, exclusive output behind the seam | Decided; zero-latency convolution added by its amendment |
| [20 - Settings split](decisions/20-adr-settings-split.md) | Preferences, look, windows, session, accounts, and global panel presets each in a file of their own | Decided; saved workspaces as archives added with 31, icon replacements in the look and shipped looks refreshed on update by its amendments |
| [21 - CUE subsongs](decisions/21-adr-cue-subsongs.md) | Cue tracks as ordinary rows under a subsong id, spans in a side table | Decided |
| [22 - Control surface](decisions/22-adr-control-surface.md) | Machine interface on a local JSON-RPC socket, never a bundled web server | Decided; plugins over the socket, the live look as the edited file, preferences and file paths over the socket, then the acting debug methods in debug builds only, by its amendments; a sandboxed plugin's proxy, for review |
| [23 - Shader pipeline](decisions/23-adr-shader-pipeline.md) | Comment directives split one shader into a pass chain, assets in the bundle | Decided; assets as files added with 31 |
| [24 - Script panels](decisions/24-adr-script-panels.md) | Rhai script panels returning a node tree, behind the shader approval gate | Declined |
| [25 - Shader stacks](decisions/25-adr-shader-stacks.md) | Every shader surface holds an ordered stack, composed into one chain | Proposed |
| [26 - Last.fm sessions](decisions/26-adr-lastfm-sessions.md) | One session per api key, so builds stop invalidating each other | Decided |
| [27 - i18n](decisions/27-adr-i18n.md) | Fluent messages and ICU4X formatting behind one locale static, en-CA as source | Decided |
| [28 - Milkdrop](decisions/28-adr-milkdrop.md) | MilkDrop presets through libprojectM, rendered off-thread and read back | Decided |
| [29 - Source contract](decisions/29-adr-source-contract.md) | Sources as rows under a source id, in-process, trait and host deferred | Decided; plugin streams, rows by membership and picks kept out of the library added by its amendments, host taken up by 30 |
| [30 - Plugins](decisions/30-adr-plugins.md) | Plugins as subprocesses bringing something external in, from a closed capability set, audio as bytes they serve | Decided; one switch opting in and Developer mode, then radio, fields and views, then actions, then chapters and lyrics, then favourites, then search criteria, then providers for the library, then ratings the service holds, then play reports, cover sizes and a refresh on focus, added by its amendments; packages added with 32; renderers added with 37 |
| [31 - Workspace archives](decisions/31-adr-workspace-archives.md) | A workspace is a `.roxw` zip, its assets files named in a table | Decided; the video and model kinds withdrawn, then screenshots and an SVG kind for icons, by its amendments |
| [32 - Plugin packages](decisions/32-adr-plugin-packages.md) | Plugins shared as `.roxp` packages with the folder's hash, folders kept for authoring | Decided; screenshots under the hash, then a renderer's own names, then uninstalling to the system trash, by its amendments |
| [33 - Canvas panel](decisions/33-adr-canvas-panel.md) | A composite panel placing grids, images, text and shaders in depth under one camera, live UI flat, groups and nesting | Decided; renamed Canvas, held to flat items, video and models withdrawn, then item interactivity from a fixed state table with no language, by its amendments |
| [34 - Objects](decisions/34-adr-objects.md) | A `.roxo` carries one canvas item and what it uses, merged in on placing | Decided; an install from outside or a drop offers a place, then screenshots, by its amendments |
| [35 - Package security](decisions/35-adr-package-security.md) | One set of archive, decoder and network rules for every package and every way in | Decided; a place with nothing to review doesn't ask, then the preview rules, then the `.roxr` under the same rules, by its amendments |
| [36 - Add-ons](decisions/36-adr-addons.md) | A reviewed static index on one origin, installs tracked by the hash rox verified | Decided; a record's previews in the package's shape, then renderers as a kind, an address the user sets, and sandboxed packages first with the rest behind a filter, then a package named by kind and id, then objects not listed, then packages linked on their authors' releases, by its amendments |
| [37 - Render targets](decisions/37-adr-render-targets.md) | A surface on a canvas showing frames a program outside rox draws, fed signals and input | Decided; renderers named apart from plugins, then two frame channels and receivers, then a renderer's grants, then the GPU texture on Linux, then a page and a switch of their own, the spectrum, the sandbox, and sizes and settings, then the backdrop as a third host, then a copy of the last frame across a resize on the texture, then `hello` naming the host, then a `.roxr` with a `renderer.json` in a folder of its own, then the GPU texture on Windows, type-checked and never run there, by its amendments; key events and receivers not built |
| [38 - Renderer sandbox](decisions/38-adr-renderer-sandbox.md) | A renderer runs sandboxed by default, asks for the network or folders on its card, or asks to run unconfined | Decided; Linux built, macOS and Windows run with the user's permissions |
| [39 - Plugin sandbox](decisions/39-adr-plugin-sandbox.md) | Plugins run in the renderer's sandbox unless they ask to run unconfined, held by a proxy to the hosts they list | Decided; Linux built, macOS and Windows not |
| [40 - Linked recordings](decisions/40-adr-linked-recordings.md) | Same-recording tracks grouped to share a rating, heart, lyrics sheet and play count; exact ids link on their own, the rest by hand | Decided |
| [41 - Ordering](decisions/41-adr-ordering.md) | One order model for every list that sorts, held per panel, changed through one control | Decided; the hand-arranged order not built |
| [42 - Navigation](decisions/42-adr-navigation.md) | One arrangement that holds views and switches them from a rail, a row of tabs or no strip, keyed by view name | Decided; history, the view commands, pins and subjects not built |
| [43 - Default font](decisions/43-adr-default-font.md) | Inter shipped on every platform for the looks that name it, the system font the default, the fallback keeping weight, and a panel's letter case as a gpui text style | Decided; macOS and Windows read from code, not run |
