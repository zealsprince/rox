# ADR 20: Persistence split by what a file is for, saved workspaces as files

**Status:** Decided

Decision: what the app persists outside the library database splits into five pieces in
the data directory, each holding one kind of thing.

- `settings.json` holds preferences and the library setup. The only file a person is
  meant to open, the only one worth carrying to another machine, and the one the
  settings window hands to the system editor.
- `workspace.json` holds the current look: a `LookState` with the live
  `WorkspaceBundle` plus the dock state being worked on top of it.
- `windows.json` records where this machine's windows are: the main frame and what each
  auxiliary window remembers.
- `session.json` holds what was playing and where the library stood.
- `accounts.json` holds the account connections and their keys.
- `workspaces/` holds the user's saved workspaces, one JSON file per bundle, named after
  the workspace. Shipped bundles stay compiled into the app from `assets/workspaces/`.

**Amended 2026-10-19:** a sixth piece, `presets.json`, holds the global panel presets:
the ones a user saves for every workspace instead of the live one. They can't sit in the
look, since applying a workspace replaces the bundle's presets wholesale, and they don't
belong in `settings.json`, the small hand-editable file. A global preset's shaders are
inlined when it's saved, so the file never names a pool that only resolves in one
workspace. Its list reads leniently like the other preset collections below. It has no
migration: the pre-split file's `panel_presets` belong to the workspace, and reading them
here would copy them into the global tier. It also stays off the list of shards whose
absence means an unsplit install, or every install split before it existed would migrate
again.

**Amendment decided 2026-11-15, with [ADR 31](31-adr-workspace-archives.md):**
`workspaces/` holds `.roxw` archives in place of JSON files, each one a bundle packed with
the asset files it names. The live look gains an `assets/` folder beside `workspace.json`
for the files its bundle names, and `workspace.json` itself stays text. A saved workspace
and an exported one are still the same bytes, and the folder is still the collection.
The five-file split and its reasons stand. ADR 31 holds the move off the JSON files and
the backups it keeps.

The single file had grown to where the preferences were a tenth of it, and everything in
it belonged to a different owner. Two saved workspaces, the live dock dump, and the
preset pool made up most of the bytes, so the file someone might open to check a library
path was 126k of dock dumps pretty-printed around it. But size was only the visible
half. The same file also held window geometry that means nothing on another machine, a
volume and a play position rewritten on every track, and a Last.fm session key stored in
the file the app itself offers to open in a text editor.

Three properties fall out of splitting on what a file is *for* rather than on size.

**Sync.** Copying `settings.json` to another machine now carries the preferences and
nothing else. Window frames from a 4K desktop don't come along to a laptop, `last_scan`
doesn't tell the second machine its library is already current, and credentials stay
behind unless someone brings them.

**Churn.** `volume`, `last_track`, and `last_queue` move constantly while music plays;
`theme` and `library_roots` change a few times a year. `Settings::update` compares each
file's serialized form across the edit and writes only what moved, so a volume nudge
touches a 300-byte file instead of rewriting every dock dump beside it.

**Disposability.** `windows.json` and `session.json` can be deleted with no loss beyond
the obvious: windows reopen at their defaults and playback starts cold. Neither
`settings.json`, `accounts.json`, nor the workspaces can, which is a useful line to be
able to draw when telling someone how to clear a bad state.

Two fields ended up where the shape of the data wouldn't have put them. `last_scan`
describes this machine's disk rather than the library setup, so it's stored in
`session.json` and can't travel with a copied settings file. `queue_view` is a view, not
geometry, but it belongs to the queue window the widget opens, and the simple rule
(anything an auxiliary window remembers goes in `windows.json`) is worth more than the
exception.

Saved workspaces become files because a saved workspace and an exported one were already
the same bytes. Keeping them in an array inside settings meant export wrote a copy of
something the app was holding anyway, and import parsed a file back into that array. As
files, the folder is the collection: drop a shared bundle in and it's in the list, delete
one and it's gone, and the export dialog stays only for putting a copy somewhere else.
The list reads names off the filenames and parses a bundle only when one is applied,
which also takes the per-frame settings parse out of the workspace menu flyouts.

`Settings` stays one object in memory with the four states nested under it, so callers
still read and write through `Settings::update` and one lock still serializes the
read-modify-write. The writes aren't atomic across files. A crash partway leaves one an
edit behind the others, which costs a repaint's worth of drift and never a corrupt file.
Each file still goes through the temp-then-rename that kept a truncated write from taking
everything down.

Nesting the live look in the same `WorkspaceBundle` the saved files hold collapses the
two field-by-field transcriptions that used to run between them. Saving a workspace is
now a clone plus the live-dock fold, and applying one is an assignment. Those two
functions used to be the place a new appearance knob got forgotten; there's nothing left
to forget. It also gives the look a name it didn't have, recording which workspace it was
applied from, which is what a "modified" marker in the UI would read.

What stays out of the look is what stayed out of a bundle already: the theme pick, the
app font size, and the icon pack. Theme and font size are per-user choices a shared look
has no business moving, and an icon pack names a folder on one machine.

**Amended 2026-09-15:** the icon pack is gone, and its setting with it. A pack was a
folder of SVGs shadowing the built-in names, it only took effect on the next launch, and
nothing suggested anyone had built one. The folder-on-one-machine reasoning above stays as
the record of why it stayed outside the look while it existed. An old `settings.json` that
still carries `icon_pack` loads as before and drops the key on its next write, and the
`icons/` folder under the data dir is left alone: anyone who did make a pack keeps the
files.

Migration reads every piece out of the pre-split file's flat map. Each state's fields
kept their names through the move, so three of the four deserialize straight out of it
with no field list to keep in sync. The look needs its own pass only because its
appearance knobs went from flat siblings to a nested object, and the three window fields
that were renamed have a serde alias for their old names. The saved workspaces drain to
their own files once. The drain leaves alone any name that already has a file, and tells
a replay apart from two names that fold to one filename so neither is dropped.

The old file is copied to `settings.json.bak-presplit` on the way through, and a migrated
load force-writes every file. The shards are all absent, so they'd write themselves
anyway. `settings.json` is already on disk in the old shape, though, and a no-op edit
serializes to the same bytes either way, so without the force the stale flat keys would
never be stripped.

There's no migration in the other direction. An older build reading the new
`settings.json` sees defaults for everything that moved out, which reads as a fresh look
and a cold playback state over an intact library. Recovery is copying the backup back.

Alternatives: split on size alone, moving only the look and the saved workspaces, which
shrinks the file but leaves geometry, credentials, and per-track churn sharing it. Keep
`Settings` flat in memory and partition a `serde_json::Map` on the way to disk, which
needs no callsite changes but leaves the transcription functions in place and makes the
split a property of the writer rather than of the type. Keep one file and write it
compactly, which buys bytes and none of the three properties above.

Splitting the file five ways contains what a parse failure costs, and the fields inside
each piece narrow it further still. They have to, because serde is all or nothing by
default. One preset whose layout dump went missing fails the preset list,
which fails the look that holds it, which resets the whole of `workspace.json` over a
single bad entry.

So two kinds of field read leniently. Collections holding independent things, meaning
layout presets, the working copies, and the signal pool, drop the entries that don't
parse and keep the rest. Optional fields holding a single remembered thing, meaning each
window's shape, the last track, and the queue, read as `None` on their own instead of
taking the file down around them.

Which of the two a field gets is decided by the data rather than by preference. A queue's
`cursor` is an index into its `entries`, so dropping one bad entry shifts every index
after it and the app resumes on the wrong track. A partial queue is worse than no queue,
so that one fails whole or not at all. A list of presets has no such coupling between its
entries, so losing one costs exactly that one. Both paths log what they dropped, because
a preset or a queue that vanishes silently leaves nobody a thread back to why.

Trade: five files can disagree by one edit after a crash, and a file that fails to parse
outright still resets to its defaults rather than falling back to a stale copy elsewhere.
Both are accepted for the same reason: everything disposable is rebuildable, and the two
files that aren't are the two that almost never get written.

**Amended 2026-12-12: a shipped workspace can carry more layouts than its two roles.**
Andrew's call. The shipped Default holds a third layout, Cinema, beside Default and
Default Mini: his arrangement with a Milkdrop panel in its middle. It names no plugin, so
it opens the same on every install. It carries no `size`, so applying it swaps the panels
and leaves the window as it is, where the two role layouts resize it.

The live look is a copy of the bundle taken when it was applied, and nothing merges a
shipped bundle's later layouts into it. A new shipped layout reaches a data folder when
that workspace is applied: from the welcome window on a first run, or from Settings >
Workspace afterwards. Applying again replaces the look's layouts and drops their working
copies, so a layout someone saved into their Default goes with it, and the previous look
stays one restore away.

**Amended 2026-12-12: a layout says whether it carries the window's size, and a control
can switch to any layout.** Andrew's calls. On sizes he chose "A switch per layout
(Recommended)". A layout's `size` is the switch: set, the layout resizes the window to
where it was last left; unset, it swaps the panels and leaves the window alone. A layout
with no size never gains one, whether from its working copy, Save Layout or the Layout
page's overwrite, and the Layout page turns it on or off per layout. Turning it off drops
the working copy's size too. The alternative was one size flag for the whole look, which
can't hold a resizing mini beside a Cinema that leaves the window be.

On the control he chose "Any layout, by name (Recommended)". The `switch_layout` command
takes a layout's name as an argument stored after a colon in the command string, so
buttons, canvas items and keymap entries keep their one `action` field and every file
written before reads the same. The alternative was a separate argument field beside
`action` in each host, which changes the canvas schema and three serializers for one
command.

**Amended 2026-12-13: a workspace can replace built-in icons.** Andrew's calls, after he
asked how a workspace with its own icons ships and found that nothing could. On scope he
chose "Replace built-in icons (Recommended)": "A workspace carries SVGs that replace
built-in icons by name, everywhere they're drawn. This is what makes a skin like Aero or
Ember look like its own thing." On a switch he chose "Yes, a per-user switch
(Recommended)": "A setting outside the workspace, like the theme pick: "Use this
workspace's icons", on by default." On editing he chose "Settings page section
(Recommended)": "An Icons section on the workspace page: replace and reset per icon,
saved with the workspace. Anyone can make an icon set without tools." On timing he chose
"Build it for v2": "Go ahead after the spike without checking back, restart-only if live
switching turns out expensive."

The look gains `icons`, a map from a built-in icon's name to an asset in its table, and
the table gains a third kind, `svg` ([ADR 31](31-adr-workspace-archives.md)). That
answers what kept the icon pack outside the look. A pack named a folder of SVGs on one
machine. A replacement is a file inside the workspace, so it saves, exports, imports and
applies with the rest of the look, the way Critters carries its frame. It also shows as
soon as the look is applied, where the pack waited for the next launch: the switch is
live, through a gpui patch that resolves an icon's path when it's painted.

Whether to wear a look's icons stays with the user, as the theme pick does. The switch,
on by default, lives in `settings.json` and a workspace can't move it. Icons are data, so
applying a look that replaces them asks nothing, the way an image asks nothing. Each
replacement is held to the rules a plugin's icon meets, a size cap of 64 KiB and no tag
that reads a file, and to a parse by the renderer's own parser. One that fails is dropped
alone and the built-in shows. Two guards keep a look from swapping shapes to mislead:
confirm and consent cards and the shader approval buttons always draw the built-in icons,
and the warning triangle and the unconfined mark can't be replaced at all.

**Amended 2026-12-13: a look from a shipped workspace takes in that workspace's newer
layouts.** Andrew's call, after asking for the old Cinema and any other old panels from
1.36.5 to come across. He chose "Refresh shipped layouts": "On upgrade, a live layout from
a shipped workspace takes the new shipped version of anything you haven't edited. Missing
layouts like Cinema get added, and old ones like the pre-canvas Cinema get replaced.
Panels you changed keep your changes." This replaces the line in the first 2026-12-12
amendment that nothing merges a shipped bundle's later layouts into the look.

Whether a layout is untouched is decided against every version that shipped. rox carries
a fingerprint of each version of each shipped workspace's layouts, built from the git
history of the shipped files. The look's saved copy of a layout is the shipped one byte
for byte until the user saves over it, so one that matches a version takes the current
version, and one that matches none stays. A layout the look lacks is added, unless the
version it last took had it, which makes it one the user deleted.

The working copy can't be held to the same test, because a dump writes out every panel's
whole config and an untouched copy already differs from the shipped file. It's merged
three ways instead, with the saved layout it came from as the base. A value the user left
takes the update and a value the user changed stays. A part of the dock the user
rearranged stays as they left it. A part the update rearranged takes the new
arrangement, with each panel's settings carried over from the panel of its kind at the
same place, and the new split sizes. Elsewhere a split the user resized keeps its sizes.

A look applied from a saved or imported workspace, one saved under a shipped name
included, is never refreshed. The session records the version taken in per workspace, so
the refresh runs once per change, a layout deleted after one stays deleted, and a look
brought back from the look history isn't refreshed over again. Only layouts move:
palettes, shaders, files and appearance stay as the look holds them.

Alternatives: record a baseline when a workspace is applied and compare against it. That
says nothing about a 1.36.5 look or a look from the builds that carried the first Cinema,
since neither recorded one. Ship every past version's dumps and merge against the exact
base, which puts a copy of each old layout in the binary when the user's own saved layout
already is that base. Replace an untouched layout whole and drop its working copy, which
loses every panel setting changed and never saved into the layout.

Cost: a change to a shipped workspace needs its history rebuilt from git, and a test
fails until it is.

**Amended 2026-12-13: the refresh covers the whole look, has a switch and an undo, and
leaves windows alone.** Andrew's calls, after the layouts refresh above. He chose "Extend to
everything", and then: "Let's make this a feature that can be configured in application
settings next to updates. If it applies, the user should receive a toast with a button to
undo. We also need to make sure it doesn't modify window sizes." This replaces the line
above that only layouts move.

Palettes, appearance, pool shaders, files, icons, signals, panel presets, the backdrop and
screen shaders and the primary and mini layout names go by the layouts' rule one entry at a
time. A palette role, an appearance field or a pool shader still as a shipped version had it
takes the current one, and one the user changed stays. Fingerprints stand in for the old
values again, so no old version's look is carried in the binary. The base is the version the
look last took when a refresh recorded it, and any shipped version for a look no refresh has
marked, since a 1.36.5 look can't say which build it came from.

Window sizes are the user's. A layout's size is its switch for resizing the window
(78c20828), so a refresh keeps each layout's own size, none included, and never touches a
working copy's size or `windows.json`. A layout whose only change is its size still counts as
untouched.

Update Shipped Workspaces sits beside the update switches on the Application page, on by
default. Off, the launch passes the refresh over and records nothing, so turning it back on
brings the waiting version in at the next launch. When a refresh changes anything, the first
window shows a pinned toast naming what was added, updated and removed, with Undo. It's
pinned because it arrives at launch, when nobody may be looking. Undo puts back the look and
files kept just before the refresh and records that version as declined, and only a later
shipped version is brought in.

The approval gate stays where it was. A refresh writes no approval, and the only code it
brings in is the shipped workspace's own, which installing rox already trusts. A shader the
user edited is kept as theirs.

Alternatives: one fingerprint per field, which a single changed colour would take out of
the refresh with every other colour beside it. A timed toast like the others, which a
launch behind other windows would miss. A durable backup folder for each refresh, which
would sit beside the adoption's go-back set under `backup/`.

Cost: the history file grows with each shipped change, by the entries that changed.

