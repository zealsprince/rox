# ADR 35: One security model for every package and every way in

**Status:** Decided 2026-11-15

Proposal: the three rox packages, a workspace (`.roxw`, [ADR
31](31-adr-workspace-archives.md)), a plugin (`.roxp`, [ADR
32](32-adr-plugin-packages.md)) and an object (`.roxo`, [ADR 34](34-adr-objects.md)),
follow one set of rules, and so does every route a file can take into rox. The archive
checks live in one leaf crate and nowhere else, so a format can't grow a laxer copy of
them.

**What counts as code.** Two things a package can carry are code: shader source, gated
by [ADR 23](23-adr-shader-pipeline.md)'s approval, and a plugin's entry, gated by [ADR
30](30-adr-plugins.md)'s switch. Everything else is data, and data never gates. No
package can switch its own code on. Import, install and place store the thing, list what
it holds and ask. Approval stays where it is today, one gate and one habit, with no
second dialog added anywhere.

**One way in.** A file dialog, a drop on the window, a double-click, a second launch, a
control-socket verb and an install link all end in the same three paths, one each for
importing a workspace, installing a plugin and installing an object, and they show the
same confirms. No route applies a workspace, places an object or switches a plugin on
without the confirm the menu shows. The socket verbs store and list and stop there, so
[ADR 22](22-adr-control-surface.md)'s machine surface can bring a file in and can't
approve it.

**Archives.** A name in an archive is UTF-8, relative and forward-slashed, and every
component is a plain name. Absolute paths, `..`, backslashes, empty components, symlink
entries and duplicate names are refused. So are two names that differ only by case,
because Windows and a default macOS volume fold them onto one file. A component Windows
reserves (`CON`, `NUL`, `COM1` and the rest, or one ending in a dot or a space) is
refused on every platform, so a package made on Linux opens the same on Windows. Counts
and sizes are enforced on the bytes actually read, never on what a header states. An
archive whose unpacked bytes pass a fixed multiple of its own size is refused, which is
the bomb check for the two formats that have no hard size cap. Unpacking goes to a fresh
folder that's renamed into place, so a failed unpack leaves nothing behind. Only a
plugin keeps an executable bit. A workspace or an object extracts every file as plain
data.

A workspace holds its manifest and flat assets, and an object the same. Anything else in
either is ignored and never extracted, and an asset's extension has to match a kind rox
recognizes. Names under `_rox/` are reserved in all three formats for signatures: rox
never extracts them and never writes them, and a plugin folder holding a `_rox/`
directory fails to load. That folder would be outside the trust hash, readable by code
the user approved without it.

**Decoders read untrusted bytes.** Images decode off the UI thread and are refused past
a pixel count before anything is allocated. Fonts are capped in count and bytes, and one
that fails to load is skipped. Manifests are read with a byte cap. A decoder for video
or 3D models comes with its record on hostile input before rox adopts it.

**The network.** rox talks to one Add-ons origin, compiled in, over https ([ADR
36](36-adr-addons.md)). A redirect off that origin is refused. A package the index links
on another host is fetched from there, over https and at most five redirects. A download is capped at
the size its index record states, and its sha256 is checked before the file moves into
place. Add-ons text is shown as plain text, never rendered. A request carries nothing
that identifies the user or what they have installed.

**What the hash proves.** The index's sha256 proves a file is the one that was reviewed.
A file linked on its author's release comes from another host than its hash, so changing one
doesn't change the other. A file on the origin itself comes from the same place as its
hash. Either way the index is the origin's word, and it proves nothing once that origin is
compromised. rox already says as much about its model downloads, where the checksum is
compiled in because one downloaded beside its file isn't a boundary
(`rox-acoustic/src/models.rs:22-23`). Add-ons can't compile its hashes in, since
packages are published after rox ships. The slot for closing the gap is a detached
signature over the index, checked against a key compiled into rox, and the name it would
use is reserved in the add-ons site's layout. It isn't part of this record.

**Exports leak nothing.** A workspace and an object pass through the same path scrub a
workspace export runs today (`rox-core/src/settings.rs:2976`) before they're written.

Alternatives: publisher signatures from the start, each author signing their own
packages. It proves who made a package, and it needs key management for every author, a
revocation story and an authority that vouches for keys. ADR 30 turned signing down for
plugin trust because it needs an authority rox has chosen not to be, and that holds. A
signature over the add-ons index is a different thing: one key, held by whoever
merges, proving where the index came from. It would approve nothing. The switch would
still be the only approval.

Signing the index now. It closes the compromised-origin case. It costs key custody, a
signing step on every publish and a rotation plan, all before there's an add-ons site worth
attacking. The reserved name means it can arrive later without changing any format.

Sandboxing plugin processes. ADR 30 decided this: a plugin runs as a subprocess with the
user's permissions and its own network, unsandboxed, and the enable card says so. WASM
was weighed there and lost. A package changes how a plugin arrives and nothing about how
it runs, so this record leaves that call where it is.

**Amended 2026-11-16: a place with nothing to review doesn't ask.** Andrew's product
call. "Import, install and place store the thing, list what it holds and ask" holds for
import and install as written. Placing an object asks only when there is something to
review: a shader that isn't approved, a plugin it needs that isn't running, a size past
the warning threshold, or a weight warning. An object with none of those is data and
nothing else, and it is placed at once. Undo takes it back out. A confirm with nothing
to review teaches people to click through the one that has something.

Costs. Review is the only thing standing between a hostile plugin and a user who
approves it. The enable card shows what a plugin declares, and nothing in rox checks
what its code does. A compromised Add-ons origin isn't defended against while the index
is unsigned. The name rules refuse files that would be legal on the platform that made
them: a Linux author can't ship two files that differ only by case, or one named `aux`.

**Amended 2026-11-27: previews.** A package's screenshots are data and never gate, and
they follow one set of rules in every format, kept in the same leaf crate as the archive
rules: PNG, JPEG or WebP whose content matches its name, at most 2 MiB and 3840 by 2160
pixels, six to a card, each named as a plain file under `previews/`. A packer refuses a
package that breaks one. A reader skips the picture with a line in the log and shows the
rest, since a file from elsewhere can skip the packer. They decode off the UI thread
through the decoder rox already runs on cover art from arbitrary music files, with the
header checked against the caps before the body is read.

A preview is the package's claim about itself and can show anything, a fake of rox's own
card included. So rox draws one only at a fixed small size inside a frame of its own,
under a label naming whose picture it is, never over rox's words, and a click on one
only opens a viewer window whose header, count and buttons are rox's. A renderer's
pictures are read by rox and never reach the renderer.

**Amended 2026-11-29: a fourth file, the same rules.** A renderer ships as a `.roxr` under [ADR 37](37-adr-render-targets.md)'s amendment of the same date: the plugin's format under its own extension and manifest name. It's read by the same archive checks, the same peek and the same unpack, and none of the rules above forks for it. It keeps an executable bit as a plugin does, and a renderer's folder holding `_rox/` fails to load. Install takes either kind down the one install path and puts each in its own folder. A package under the other kind's names is refused on every route with the same line, before its manifest is read further.

**Amended 2026-12-02: a package's translations.** Text a package carries in other languages under [ADR 30](30-adr-plugins.md)'s amendment of the same date is untrusted in every language. Each translation is held to the rule of the string it replaces when the manifest is read, and cleaned the same way where that string is cleaned: the same caps, and no control character, bidi mark or zero-width character. One that breaks a rule is dropped for that string and the plain one shows, with the reason on the package's row. It never stops the package loading, but `rox --check` refuses it, so Add-ons doesn't list it. Nothing that says who a package is or what it's granted is translated, and the consent card reads only the plain strings, so no language can make the card read differently. The folder hash covers the manifest, translations included, so a package whose translations change asks for approval again like any other manifest change, and Developer mode doesn't approve it on its own.

**Amended 2026-12-03: previews share the author's row.** In a card's author panel, two or more previews share the row's width edge to edge instead of sitting at the fixed small size, each keeping the strip's shape. Andrew's reason: "can we have the images fill the line? With 4 for instance there's still a gap". One tile never grows past a bound, 256 pixels wide, so a picture stays a picture of the package and never becomes the card. The rest of the rule holds: each is still in rox's frame, under the label naming whose pictures they are, never over rox's words, and a click still opens only rox's viewer. A lone preview keeps its small place beside the description, and the rows in rox's lists keep their fixed size.

**Amended 2026-12-03: a click is the only yes.** Approvals landed about three seconds after launch on Andrew's machine, probably from an Enter meant for something else reaching a card that had just taken focus. Asked whether Enter should stop accepting it, he chose "Click only". No key accepts a card that grants a package the right to run: Enter does nothing on it, and a focused Switch On ignores Enter and Space. A pointer click on Switch On is the only way to say yes. Escape still cancels, and Tab still moves through the card for reading. This holds for a renderer's card, a plugin's, and the one that asks again after a package's files changed, on every surface that raises them. No keymap action, socket verb or MCP tool accepts one either. The cost: someone who drives rox from the keyboard alone can't switch a package on. Other confirms, delete, remove and uninstall among them, keep their keys.

**Amended 2026-12-03: every line of a card can be reached.** Andrew's report: "On a small window, you can't scroll the actual info". The consent card is the one look a user gets at what they're agreeing to, so a card that cuts off its own list fails the rule above that it lists what a package holds. A card's body scrolls as one piece, head, author's panel, banner and lists together, above a footer whose buttons stay where they are. Nothing in this record asks for the banner to stay in view while the lists move, so it scrolls with them. A body that's cut off shows a scrollbar for as long as it is, so a user can tell at a glance that it goes on. The rule holds for every card built on the shared dialog, the apply and remove confirms included. Reading to the end isn't required to switch a package on.

**Amended 2026-12-03: the banner says only what holds.** Andrew, on a plugin that asks for the whole network: "This message is also a bit weird when it does request network". The banner opened "Sandboxed: it can't read your files or use the network, except for what it asks for below.", which states a limit and takes it back. Its first line is now built from what the package asks for, one clause for files and one for the network, so a plugin with the network reads "Sandboxed: it can't read your files. It can reach any computer on the network." A host list reads as one only where this system can hold it, and the lines for a system rox can't sandbox are unchanged. The line under the network ask said what the user "browses" and "searches for", and Andrew: "Also 'what you browse' could give people the impression that it can access the browser. Same as search." It now names the plugin, "what you open, search for, play and keep in" its name, with the songs rox looks for in it as an item of their own. Its settings are the ones on the Plugins page and its menu items the ones it adds, so no item reads wider or narrower than what rox hands over. Tiers, keys and change lists are unchanged.
