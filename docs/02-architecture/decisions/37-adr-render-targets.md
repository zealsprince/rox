# ADR 37: A render target shows frames another program draws

**Status:** Decided 2026-11-16; the shared-memory channel is built, with renderer packages, the target item and its editor, signals, the pointer, two examples and [the guide](../../03-implementation/11-renderers.md). The shared GPU texture is built on Linux. Receivers and key events aren't built.

Decision: rox grows a render target, a surface whose picture is drawn by a program
outside rox. rox starts the program, sends it the signal pool's values and the input
that reaches the surface, and paints the frames it sends back. A render target is a
canvas item ([ADR 33](33-adr-canvas-panel.md), as amended), so rox composites its own
items over and under it in painter's order, and one canvas can hold several. The program
is called a renderer. It ships, is approved and is supervised the way a plugin is
([ADR 30](30-adr-plugins.md)), under a new capability. rox publishes the contract and a
neutral example renderer. It builds no 3D renderer of its own.

**Why.** ADR 33's amendment holds the canvas to flat items in painter's order with no
depth buffer. That covers composing a window. It doesn't cover a visualization made of
meshes, particles and lights, which needs a depth-tested render pass, materials and
asset import. Building that in core means a second GPU pipeline and everything on top
of it, maintained inside a music player. Andrew's call on 2026-11-15 was that this
isn't rox's place, and that people should still be able to take a visualization as far
as they want. A render target gives them a surface and the music's signals, and leaves
the drawing to a program they choose.

**What crosses the boundary.** Outward, rox sends the values of the signal pool every
route already reads (`rox-viz/src/signal.rs`), the surface's size and scale, and
pointer and key events in the surface's own coordinates while it has focus. gpui
delivers those events to the item as it does to any element, so the renderer never
touches the window. A target on a tilted item needs the pointer mapped back through the
canvas projection first.

Inward, the renderer sends frames. The path from a frame to the screen exists: a
caller-owned texture on an item's quad (`rox/src/canvas/texture.rs`), fed the way
Milkdrop's worker feeds its panel ([ADR 28](28-adr-milkdrop.md)). The plugin wire can't
transport the frames. It's newline-delimited JSON with frames capped at 1 MiB
(ADR 30, `rox-ipc/src/server.rs:21-22`), and one 1920x1080 RGBA frame is about 8 MB.
Frames need a second channel beside the wire.

**What a render target can't do.** A rox item can't be placed inside one, and two
targets never share a world. A rox item is wholly in front of a target or wholly behind
it. The editor sees one opaque item, with no handles on anything the renderer draws.
What a click inside the surface does is up to the renderer.

**How the existing records hold.** This record reverses a line in ADR 30 and narrows a
refusal in the scope doc. Both are product decisions, and Andrew made them with this
one.

ADR 30 says a plugin "never changes how rox itself behaves", and gives the example: "A
visualizer is the clearest case of what's out, since rendering is something rox does
rather than something it fetches." A renderer is that visualizer. The mechanism behind
ADR 30's line still holds: the picture is drawn in another process and arrives as
pixels, the way a source's audio arrives as bytes. Nothing a renderer supplies executes
in rox's process, joins the element tree or touches the engine. The capability set is
closed and "adding a capability is a product decision", so ADR 30 has an amendment for
it, decided with this record.

The [scope doc](../../01-product/03-scope.md) puts "Scripted theming or UI extensions"
out of scope, on the fragility of scripted panels, and promises that a layout is an
artifact a person can hand to someone else and have work. A renderer is third-party
code that decides what a region of the window shows. Its failure is contained where a
scripted panel's wasn't: a renderer that crashes leaves an empty surface, as a plugin
that crashes ends its own track (ADR 30). The promise about layouts weakens. A workspace
holding a render target works only where its renderer is installed. The apply card can
name the renderer through `requires`, as it does for plugin panels (ADR 30).

ADR 30 and [ADR 22](22-adr-control-surface.md) keep plugins off the control socket, and
that stands. A renderer that wants a click to skip a track needs a verb into rox. ADR 30
already reserved the route for one: "a typed allowlist in front of the socket's route
arms." Whether renderers get verbs, and which, is open below.

[ADR 8](08-adr-visualizer-rendering.md) refused a CPU readback as a standing tax and
ADR 28 accepted one for what it bought. A render target pays the same tax for the same
kind of reason: the shader path can't draw the picture. Milkdrop's measured readback is
1.7 ms a frame at 1920x1080 and 60 fps (`docs/03-implementation/05-visualizer.md`). A
render target adds a process boundary to that, unmeasured.

[ADR 2](02-adr-audio-stack.md) keeps decode in core free of C. A renderer that plays
video holds its decoder in its own process, so core takes no video decoder.

[ADR 35](35-adr-package-security.md) treats a plugin as code behind the approval gate,
and a renderer is gated the same way. A frame is bytes from a program rox doesn't trust,
so its size is checked against the dimensions rox asked for before it's uploaded.

**Alternatives.** A renderer in core. Either a mesh pipeline and a depth attachment
patched into gpui's main pass on blade and DirectX 11, or a separate offscreen pass on
a second GPU device (`wgpu` isn't in `Cargo.lock`). Both give per-pixel occlusion
between rox's own items, which a render target never will. Both are an engine rox would
own: lighting, materials, mesh import, instancing and post effects, written and kept
working on three platforms.

3D models as items, each rendered into its own plane. The 2.0 plans pinned this shape
before ADR 33's amendment withdrew it. A model drawn into a texture and then tilted with
its item is projected twice, and two models can't occlude each other, so it reads as a
picture of a model. It would have cost a renderer and delivered less than a render
target does.

An in-process native library. ADR 30 turned this down for plugins: Rust has no stable
ABI, and a crash takes the audio engine with it. Zero-copy frames change neither point.

A window of the renderer's own. It needs nothing from rox beyond the signals. It can't
dock, tab or sit under rox's items, and those are the reasons to want a surface.

Nothing. WGSL shader items stay the ceiling. Raymarching in a fragment shader still
reaches some 3D looks under the existing approval gate.

**Costs.** Every frame crosses the CPU twice, once out of the renderer's GPU and once
into rox's, until the two share a GPU texture. Sharing one is a gpui patch on each
backend.

A workspace with a render target isn't self-contained, and sharing a visualization
means sharing a program that runs with the user's permissions. A WGSL shader can't
touch the system, and a renderer can.

Key events go to a third-party program while its surface has focus. The enable card
has to say so.

A renderer's author builds for each platform or relies on an interpreter the user has,
as any plugin author does (ADR 30, Platforms).

The editor can't see inside a target. The inspector can only show what a renderer
declares about itself.

**Open.**

- Where the capability goes in the manifest.
- Whether a render target is only a canvas item or also a panel of its own.
- Parameters a renderer declares, shown as inspector rows and usable as route targets.
- Verbs into rox through ADR 30's allowlist.
- What a hidden or idle window tells the renderer. Milkdrop's worker takes a pause
  command (`rox-milkdrop/src/worker.rs`), and a renderer needs the same.
- The example renderer. One idea on record: media playback, a looping clip whose
  timeline signals can move or jump between cue points, with the clip a file the
  renderer brings or the user points it at, since a workspace carries no video
  ([ADR 31](31-adr-workspace-archives.md)).

**Amended 2026-11-16: renderers are their own thing.** Andrew's product call. To the
user there are plugins and there are renderers. A plugin brings music in. A renderer
draws a render target. rox lists renderers apart from plugins and calls the surface a
render target and the program a renderer. Underneath nothing differs from
[ADR 30](30-adr-plugins.md): the same package, the same folder hash, the same approval
gate and the same switch.

**Amended 2026-11-23: two ways in for frames, and receivers.** Andrew's product call,
after the frame channel was measured. A render target takes frames two ways, and
neither is exclusive.

The first is shared memory, and it is rox's own channel. rox makes a block of memory,
seals it against resizing, maps it read-only and hands it to the renderer, which writes
pixels into one of two slots and says so with a short line on its standard output. Any
language can do that on every platform with no library, which is what makes it the way
in for a third party. It is built first. Measured on Linux at 1920x1080 and 60 frames a
second, it costs rox 0.66 ms of UI thread a frame for the upload, beside 0.53 ms for
Milkdrop's, and 0.77 ms off the UI thread for the copy. The cost grows with pixels: 2.66
ms of UI thread at 3840x2160, and about 0.8 ms more for each further 1920x1080 target. A
pipe carrying whole frames was measured too and lost at every size.

The second is a GPU texture the two programs share, so a frame never reaches the CPU.
It is the fast way at high resolutions and with several targets, and it is added per
platform after the first. On Windows and macOS it is Spout and Syphon, the frameworks
creative tools already send through. On Linux it is a dmabuf.

This supersedes two sentences under Costs. "Every frame crosses the CPU twice"
understates the shared-memory channel: rox itself copies each frame twice, and the
second copy is on the UI thread. "Sharing one is a gpui patch on each backend" leaves
out Linux, where blade can't import a dmabuf as it stands and would have to be vendored
and patched as well. A shared texture also brings a hazard the CPU channel doesn't: if
rox's GPU work waits on a fence the renderer controls, a renderer can stall it. The
renderer has to finish its GPU work before it says a frame is ready.

Three rules for the shared-memory channel join the size check this record already
asks for. rox makes and seals the mapping and never maps one a renderer made, since a
renderer that shrinks the file would crash rox's next read. rox caps how often a
renderer may announce a frame, since a flood costs a core. And rox shares no lock with
the renderer, so one that dies mid-frame leaves nothing held.

The announce line is the renderer speaking first, which [ADR 30](30-adr-plugins.md)'s
wire doesn't allow a plugin. A renderer doesn't use that wire. It has a small protocol
of its own and answers no requests.

A render target has two kinds of source. A renderer is a package rox starts and
supervises, over either channel. A receiver is a render target pointed at a Spout or
Syphon sender by name: rox starts nothing, and there is nothing to install or approve,
because nothing of the sender's runs under rox. Receivers arrive with the GPU way.

**Amended 2026-11-25: what a renderer can ask for.** Andrew's product call. A renderer's manifest can ask for three things past the signals and pointer every renderer gets. The first is signals it follows, which rox offers to add to the user's pool when a render target for it is placed in design mode. The second is the theme's colours. The third is the playing track's cover as pixels. Each is a grant: the enable card names it, a session gets it only when the manifest the gate approved asks for it, and a manifest that gains one is a changed manifest that switches the renderer off until the user approves it again. Nothing enters the pool without the user's click. Signals are matched by kind and band, never by name, and a renderer can suggest only Response and Threshold for what it adds. The cover travels through a second block of shared memory with the trust direction reversed: rox makes it and writes it, and lends the renderer a handle that can only read where the platform allows, never a path and never any word about the track. With song theming on, the colours change with each cover, which tells a renderer when the album changes though not which album.

**Amended 2026-11-25: a GPU texture, Linux first.** Andrew's call after spike GF-S, built the same day. A render target can lend a renderer a GPU texture beside the frame mapping. rox allocates it in the window that shows the target, exports its memory as an opaque fd, and lends it at spawn to a renderer whose manifest says `gpu`. The frame mapping stays the default and the fallback: rox makes and lends it every time, and a renderer that can't import the texture writes slots as before. A frame drawn in the texture is announced with a word of its own, `t`, and rox copies nothing for it. rox never imports a renderer's memory, since a driver was seen to crash in the importing process on a lying import, and never waits on a fence, semaphore or lock the renderer controls. It is Linux first, on Vulkan. Elsewhere gpui answers unsupported and every target stays on shared memory. This supersedes "On Linux it is a dmabuf" in the amendment of 2026-11-23: both sides run one Vulkan driver on one device, where an opaque fd needs no format modifier, and a renderer on another GPU falls back to slots. `gpu` is not a grant, and the enable card says nothing of it. The renderer already draws its target's pixels, and the texture tells it nothing about the user. The one thing it changes is that rox can't check a counter on GPU memory, so such a renderer can change what its target shows at any time, announced or not. That stays inside its own target and is only ever pixels. The spec's queue-family acquire on rox's side before each sample isn't done: it would need a hook in gpui's draw, and the driver it was built on doesn't need it. Other drivers are unverified.

**Amended 2026-11-26: renderers have a page and a switch of their own.** Andrew's call after using a v2 build on his own desktop, where a render target he placed said it was stopped because Enable Plugins was off on the Plugins page. The amendment of 2026-11-16 made renderers their own thing to the user, and what was built still listed them on the Plugins page and gated them behind the plugins' master switch. Renderers now have a settings page of their own, Renderers, beside Plugins, and each renderer runs on its own switch and its approval at its exact hash, nothing else. Enable Plugins no longer reaches a renderer: with it off a renderer is still found in the plugins folder, listed, switched on and run, and turning it off stops every plugin and leaves renderers running. No plugin runs with it off. The package format, the folder on disk, the hash and the approval stay shared underneath, and the user doesn't meet them as plugins. A renderer that isn't switched on can be switched on where it's picked: the same enable card the settings page shows is raised in the window the user is in, and its Switch On is still the only thing that approves. This also settles the open question of whether a render target is only a canvas item: a Renderer panel shows one renderer filling a panel that docks, tabs and pops out like any other, through the same session as a canvas target. This supersedes "and the one switch" in ADR 30's amendment of 2026-11-16 for renderers.

**Amended 2026-11-26: a renderer may ask for the music's spectrum.** Andrew's call. A renderer's manifest can ask for the spectrum, and it's a grant like the palette and the cover: the enable card names it, a session gets it only when the manifest the gate approved asks for it, and a manifest that gains it switches the renderer off until the user approves it again. The spectrum is frequency magnitudes only, never samples and never phase. A full-rate waveform is the audio itself, and a renderer holding it could record what the user plays; magnitudes with no phase can't give the recording back, though a renderer could still synthesize a rough, vocoder-like sketch of the music from them, and could fingerprint a known track. It travels through a third block of shared memory with the cover's trust direction: rox makes it and writes it, and lends a handle that can only read where the platform allows. There's one block for the app, lent to every granted renderer, since none of them can write it. rox writes it from the player's pump at the signal hub's own rate rather than on a line with the canvas's paints, so a renderer gets it whatever its frame rate and parses nothing, and rox writes nothing when no granted renderer runs or no music plays. The audio callback is untouched: the magnitudes come from the FFT the hub already takes on the UI thread.

**Amended 2026-11-26: a renderer runs in a sandbox.** Andrew's call after spike LL-S, decided in [ADR 38](38-adr-renderer-sandbox.md). On Linux a renderer runs confined unless its manifest asks to run unconfined: its package read-only, a cache folder of its own, the system's libraries and the GPU, and the network or the user's folders only when it asks and the card names it. The approval records the tier the card read out. This supersedes "sharing a visualization means sharing a program that runs with the user's permissions" in Costs, for a sandboxed renderer on Linux. On macOS and Windows it still holds, and the card says so.

**Amended 2026-11-26: a target's size follows its box, and a renderer has settings.** Andrew's call, after targets squeezed their picture into every box that wasn't 16:9 and a renderer with modes could only be set through an environment variable. A target's size is its box's on screen at rest times a render scale, with a fixed size kept for exact pixels, and a resize never restarts a renderer, since a renderer loses what it built up. A renderer that says `resizes` in its manifest is resized in place, by the handshake under the next amendment, and nothing past what it drew reaches the screen. This supersedes the size check under "How the existing records hold": a frame is checked against the sizes rox asked for, inside the mapping, rather than against the mapping's own size. A renderer that doesn't say `resizes` gets one size for its session, the box's when it starts, and the target fits it by Contain, Cover or Stretch. A target saved before this keeps its pixels and its stretch. A manifest can declare settings, an enum, a bool or a number each, which a target stores with itself and rox sends in `hello` and on a `settings` line, or applies by starting the session again for one the renderer reads only at its start. rox holds every value to the declaration and never sends an undeclared key. Neither `resizes` nor a setting is a grant, and the card says nothing of them: a size is the target's own and a value is the user's pick among the renderer's own choices. This settles the open question of parameters shown as inspector rows. Using a setting as a route target stays open.

**Amended 2026-11-27: a renderer can draw the backdrop.** Andrew's call after testing a v2 build: "Similar to shaders and milkdrop, would it be possible to set a renderer as the backdrop?" A renderer can draw rox's window background behind every panel, over the blurred cover and the Milkdrop backdrop and under the backdrop shader. It's a third host for the session a canvas target and a Renderer panel run, so the gate, the grants, both frame channels, the limits and the exit rules are a target's, and nothing a renderer is sent widens. Each window that shows the backdrop runs a session of its own, sized to the window times a render scale and always fitted by cover, and a window that isn't drawn pauses its session as a hidden target does. Two things differ because the backdrop sits under the panels. A backdrop session is sent no pointer, since the pointer over the window belongs to the panels, which keeps the card's pointer line true for every host. And its palette's stage is the window's own background. The enable card now names the backdrop among the places a renderer draws, and only its Switch On approves, wherever it's raised. A look can carry a renderer backdrop with its settings and lists the renderer in `requires`; applying the look never switches a renderer on.

**Amended 2026-11-27: a resize on the GPU texture shows a copy of the last frame.** Measured from Andrew's report after using a v2 build, "if I fullscreen a renderer for a moment there's a tiny single frame of it glitching"; the call to keep it is his. The texture is one image that rox samples whenever the window paints, and a renderer told a new size draws it over the frame on show before rox has read the new size off its announce, so a paint between the two showed the old rectangle over the new picture: cropped when the size grew, small in its corner beside the old frame's leftovers when it shrank. rox now holds a copy of the frame on show across the resize, steps 3 and 6 below. On the texture this supersedes the amendment of 2026-11-26's fitting of a frame drawn at the old size. Nothing a renderer is sent changes and rox waits on nothing a renderer controls, only on its own frames.

The resize handshake, for a renderer that says `resizes`, as these two amendments leave it:

1. At spawn rox makes the frame mapping, and the GPU texture when it lends one, once at a ceiling: the largest display's pixels times the render scale, at most 3840 by 2160. `hello` gives the size to draw at.
2. The target's box settles at another size on screen, which times the render scale is the new size.
3. On the texture, rox copies the frame on show out of it on its own GPU and waits for that copy to run. The slots skip this step, since a slot's frame is whole by its counter.
4. rox writes a `size` line with the new size.
5. The renderer draws into the start of a slot or the corner of the texture and names the size of each frame it announces: a slot's size words, or `t <n> <w> <h>` on the texture.
6. rox shows a frame only at a size it told that session, the newest or the one before it. In a slot, a frame at the old size is shown at its own size and fitted. On the texture, rox paints the copy from step 3 until a frame at the new size is announced.
7. A renderer that hasn't announced the new size a second after the line has its frames shown again as they come.

**Amended 2026-11-27: what the code does and doesn't do.** "Pointer and key events in the surface's own coordinates while it has focus" holds for the pointer only, and the line under Costs that the enable card has to name key events applies once keys are sent. Three questions under Open are settled. The capability goes under `capabilities.renderer` in the manifest. A hidden or idle target sends its renderer a `pause` line and stops reading its frames until it's shown again. The examples are renderers, and the media playback idea isn't one of them. Verbs into rox stay open.

**Amended 2026-11-27: a renderer is told where its picture is shown.** Andrew's call, after a renderer drawing the backdrop couldn't tell that it sat behind the panels' text. `hello` names the host: a Renderer panel, a canvas target or the backdrop. A session never moves between hosts, since each starts sessions of its own, so `hello` says it once. It's additive: a renderer that doesn't read it draws as before, and one that meets a host it doesn't know takes it for a panel. It isn't a grant, and the card says nothing of it: where its own picture is shown tells a renderer nothing about the user, the music or the theme.

**Amended 2026-11-29: a renderer has a file and a manifest name of its own.** Andrew's call, on finding that renderers still shipped as a `.roxp` with a `plugin.json`: "Why are we using roxp for renderers when we decided they are not plugins and don't function the same?" The amendment of 2026-11-16 made renderers their own thing to the user, and every surface followed but the names on disk. A renderer ships as a `.roxr` whose manifest is `renderer.json`, kept in a renderers folder beside the plugins folder, and a plugin stays a `.roxp` with a `plugin.json`. Nothing underneath forks: one archive reader under [ADR 35](35-adr-package-security.md)'s rules, one loader, one folder hash, one approval record per id across both kinds, one sandbox and one enable card. Only the names an author and a user meet differ. The extension, the manifest's name and what the manifest declares have to agree, and a package where they don't is refused at every way in with a line saying how its kind ships. An Add-ons entry whose file isn't its kind's extension is dropped. Keeping `.roxp` for both with the manifest deciding was free to keep, and it kept handing authors and users a plugin's names for a thing rox tells them isn't one. Keeping installed renderers in the plugins folder would have spared a move and left a folder named for plugins holding them. A renderer found in the plugins folder at startup is moved across with its manifest renamed. The folder hash covers file names, so the move is a new hash, and the renderer comes up switched off until the user approves it again, once. Nothing is switched on, and nothing that can't be moved is deleted. This supersedes "The package format, the folder on disk, the hash and the approval stay shared underneath" in the amendment of 2026-11-26 for the format's names and the folder, and "a renderer listed as a plugin, or the other way round, installs the same way" in [ADR 36](36-adr-addons.md)'s amendment of 2026-11-28.

**Amended 2026-11-30: two readers removed before release.** Andrew's call, before 2.0 ships: "For v2, I want to strip out a bunch of migrations and other things that have happened so far that are bloating code." No release ever kept a renderer in the plugins folder or saved a target without a size, so the startup move in the amendment of 2026-11-29 and the reading of a target saved before the amendment of 2026-11-26 as fixed and stretched are gone. A renderer left in the plugins folder lists on the Renderers page with the line that refuses it. A target always writes its size and fit, and one saved without them reads as a new target does, following its box and covered.

**Amended 2026-11-30: a renderer's id is its own.** Andrew's call, with [ADR 30](30-adr-plugins.md)'s amendment of the same date. A renderer and a plugin may share an id. A target's, the Renderer panel's and the backdrop's `owner` keeps its `plugin:<id>` shape, since the place names the kind, and every lookup from it is among renderers only, so a plugin with that id is never started, approved or offered for it. A look or an object lists the renderer it needs as `renderer/<id>` in `requires`, and the apply card names it by kind and id.

**Amended 2026-11-30: the spectrum grant carries the tempo.** Andrew's call: "Tempo on the spectrum grant is fine, build it". A renderer granted the spectrum is also told the playing track's tempo, as the library holds it from a tag or rox's own analysis, or that rox has none, on a line of its own when its session starts, when the track changes and when that track's tempo becomes known. No other grant, manifest key or card row comes with it: the spectrum already lets a renderer work the tempo out, so the number tells it little the grant didn't. The spectrum's card row names the tempo, so the card still says everything the grant sends. Nothing else about the track goes on the line. An approval records the package's hash, its manifest as approved and the sandbox tier the card read out, and asks again when one of those changes, so an approval given before this stands, as approvals did when the palette line gained `stage`. A renderer that doesn't know the line skips it, as the wire already asks, so the API stays 1.

**Amended 2026-12-02: a renderer is told rox's language, and translates its settings.** Andrew's call, with [ADR 30](30-adr-plugins.md)'s amendment of the same date. `hello` carries `locale`, the interface language as the same BCP 47 tag a plugin's `hello` carries, taken when the session starts. A language switch doesn't restart a session, so the new tag reaches a renderer at its next start. It's additive: a renderer that doesn't read it draws as before. It isn't a grant, and the card says nothing of it. Unlike `host` it says something about the user, but little, and the card's line on what a networked package could send already leaves a plugin's `locale` off for that reason. A renderer's `translations` carry its settings' titles and its choices' labels. The inspector, a Renderer panel's settings and the Appearance page draw them in rox's language as they draw, and the renderer is sent the same values in every language.

**Amended 2026-12-12: the GPU texture on Windows.** Andrew's call: "I want to obviously have renderers work cross platform as easily as possible." Asked when the Windows half should start, he chose to have it written now, type-checked from Linux, and run on his Windows machine later. On Windows the texture is a Direct3D 11 texture rox makes in the window that shows the target. It's created with `D3D11_RESOURCE_MISC_SHARED | D3D11_RESOURCE_MISC_SHARED_NTHANDLE` and no keyed mutex, exported once through `IDXGIResource1::CreateSharedHandle` with no name and no inheritance, and duplicated into the renderer at spawn beside the frame mapping, as the mappings already are. It's typeless, so rox samples it through an sRGB view and a renderer can store into it through a plain one, as on Linux, and rox makes it only where the driver reports the extended resource sharing that needs. `hello` names the handle, the texture's Direct3D numbers and the adapter's LUID, and a renderer opens it with `OpenSharedResource1` or imports it in Vulkan as a D3D11 texture handle. The Linux rules carry over. rox makes and exports, and never opens a texture a renderer made. rox shares no fence, semaphore or lock: Microsoft's page for `CreateSharedHandle` names a keyed mutex as required and its flag reference names it as recommended, and the texture is made without one, the flag pair Chromium ships. A renderer finishes its GPU work before it announces `t`, and rox samples whatever the memory holds when it paints, so a frame written mid-sample shows torn in that target alone. Nothing in the documentation says a finished write on one device is visible to another's later read without a mutex or a shared fence, so that rests on the same ground as the Linux path's skipped acquire. The handle is an NT handle in the renderer's process alone, where a legacy shared handle is a value any process in the session can open, which keeps "the copy lands in that one process" true. The frame mapping is made and lent every time and stays the fallback. The copy of the frame on show across a resize is kept: rox makes it on its own device and waits on its own query for it. One thing differs. gpui on Windows replaces a lost device in place where Linux restarts rox, and the texture goes with the old device, so rox lets it go and starts the renderer again with a new one, as after a move to another window. This supersedes "Elsewhere gpui answers unsupported and every target stays on shared memory" in the amendment of 2026-11-25, which now holds for macOS alone, and "On Windows and macOS it is Spout and Syphon" in the amendment of 2026-11-23 for the texture rox lends on Windows: Spout passes a legacy shared handle by a sender's name. Spout stays the plan for receivers, which aren't built. This type-checks for Windows and has never run on Windows.

**Amended 2026-12-12: a renderer may ask for the playing track's tags.** Andrew's call: "another piece for renderers: I think a renderer should receive metadata about the playing song so it can visualize things too. This would open up a lot of exciting things for renderers." A renderer's manifest can ask for `tags`, and it's a grant like the cover and the spectrum: the enable card names it, a session gets it only when the manifest the gate approved asks for it, and a manifest that gains it switches the renderer off until the user approves it again, with the card marking it New. A granted renderer gets a `tags` line when its session starts, when the playing track changes, when the library's tags for that track change and when a stream's live title changes. The line holds the title, artist, album, album artist, genre, date, year, track and disc numbers and length, each left out when the library has nothing for it, and `{}` with nothing playing, so one shape covers both. The names are the ones the socket's `library.now_playing` already uses. Nothing that locates the file or names an account goes on it: no path, file name, URL, id or key, so a file's name never stands in for a missing title. The text comes from files, plugins and stations' servers, so each field is held to one line and cut at 256 bytes on a character boundary, and the serializer escapes it, which keeps the line under 4 KiB. The tags are the user's listening history, track by track. A renderer without the network can only draw them, and the card's line on what a renderer with the network could send names them. The cover still comes with no word about the track: the tags are a grant of their own, and a renderer granted the cover alone learns no more than before. A renderer that doesn't know the line skips it, as the wire already asks, so the API stays 1.

**Amended 2026-12-17: Spout both ways, and sending a panel.** Andrew's call. On Windows rox speaks Spout itself, with no SDK, in a crate of its own that keeps each system's code in a module of its own, so Syphon on macOS can come in behind the same interface. Elsewhere there's no backend, and nothing about sending or receiving shows.

Receiving. A canvas target, the Renderer panel and the backdrop can show a Spout sender picked from the live list, beside the renderers. Its `owner` is `share:` and the sender's program and name as a JSON pair, which a saved workspace keeps. rox opens the other program's texture inside its own process, Andrew's decision, and these rules contain it. The texture is opened only on a Direct3D 11 device made for that purpose, on a thread of its own, on the adapter rox draws on. It's never opened on gpui's device. Only pixels copied off that device reach gpui. rox never waits on another program's mutex, semaphore or keyed mutex: it tries once and skips the frame. Every read of a shared map is bounded by the region's size and its committed state. The opened texture's own description is trusted, never the info map, and a side past 8192 is refused. On another adapter the texture isn't opened at all, other adapters aren't tried, and the target says why. A device that's lost or stops answering leaves the target in a stopped state, and rox carries on. This supersedes "there is nothing to install or approve" and "Receivers arrive with the GPU way" in the amendment of 2026-11-23. Picking a sender from the list is the user's agreement to show it. A workspace from elsewhere that names a sender shows it only after the user presses Show It on that target, and the agreement is kept on this computer by the sender's name pair. The copy is pixels, about 8 MB a frame at 1920x1080. The receiver's device copies the texture to a staging texture and rox reads it back, and gpui uploads it again, as for a renderer's frame mapping.

Sending. Any panel that can be sent goes to Spout as a sender of its own: lyrics, the cover, the spectrum, the queue widget and the like. The switch, the name, the size in pixels and a scale from 100 to 400 percent sit in that panel's settings. They're kept on this computer, never in a workspace or a layout, behind a random key the panel carries. The key is made when sending is first switched on, a copy of the panel gets none, and an export, a share, a layout or a preset leaves it out. The panel is drawn as a second instance of its own in a window that's never shown, with a transparent background, at the size asked for. It keeps sending while rox is minimised or covered and while its tab is hidden. The second instance asks nothing twice: no lookup, no request, no scrobble and no settings write. It never appears in rox's window lists. Panels that would fetch, decode or start a program of their own can't be sent. The sender copies each frame on the GPU, on a device and thread of its own, from the window's texture into the one Spout's receivers open. It only ever tries the window's keyed mutex and Spout's access mutex, and skips the frame when either is held. rox publishes the program's name without its folder, since an install path can hold the user's name. It never reads its own sender back.

**Amended 2026-12-17: Syphon on macOS.** Syphon ships in the release that brings Spout. On macOS rox speaks Syphon on its wire, with no framework to ship or sign: a global IOSurface, the distributed notifications that announce a server, and a message port each way. Everything above holds, with these differences. A server is named by its program and a name, so a target's `owner` keeps both, the name may be empty, and two servers under one pair are both listed while a saved pair opens the first. Syphon's clients read a server as straight alpha with the bottom row first, so the macOS side turns rox's premultiplied, top-first picture into that on the way out and turns a server's picture top first on the way in. Nothing else in rox knows either convention. Receiving makes no GPU object from another program's surface: rox looks the surface up, checks that it's one plane of BGRA no larger than 8192 a side whose rows fit its allocation, and copies the bytes under the surface's lock. A message from a server or a client is one keyed archive, held to 4 KiB and decoded with secure coding as the one class it should be. Sending draws on the GPU: the window that's never shown draws each finished frame into the global surface clients read, and the sender's thread only tells clients when a frame is new. That surface exists only while a panel is sent. A global surface can be read and written by any program of the user's. rox draws into it and never reads it back, so a stranger's writing changes what clients see and nothing rox shows. rox retires its servers when a sender stops and when rox exits. A rox that's killed can't, and clients drop the name when its port stops answering. A confined renderer can't look up any of these surfaces ([ADR 38](38-adr-renderer-sandbox.md)).
