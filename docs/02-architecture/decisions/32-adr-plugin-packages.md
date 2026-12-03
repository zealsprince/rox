# ADR 32: Plugins ship as packages, folders stay for authoring

**Status:** Decided 2026-11-15

Proposal: a plugin is shared and installed as a `.roxp` file, a zip with `plugin.json`
at its root and everything else the plugin folder holds around it. Install takes a
package, copies it into the plugins directory and lists it. A plain folder in the
plugins directory still loads, for authors working on one and for every install made
before packages existed. A plugin's trust identity stays [ADR 30](30-adr-plugins.md)'s
content hash, computed so a folder and the package made from it hash the same.

rox unpacks a package into a folder of its own before it runs it, because a subprocess
needs a real directory. The host starts a plugin with its folder as the working
directory and `<folder>/bin` on its PATH (`rox-plugins/src/process.rs:35-52`), and the
entry is a file path inside the folder (`rox-plugins/src/manifest.rs:465-481`). None of
that works against a zip. The unpacked copy is kept in a cache under the package's hash,
so a new version unpacks beside the old one. A running native plugin's files are never
replaced in place, which Windows wouldn't allow anyway while the plugin holds them. The
copy is rox's own: it's rehashed when plugins are scanned, a copy that no longer matches
its package is unpacked again, and stale copies are swept.

The hash is the folder hash run over the archive's entries: every file's relative path
and contents in sorted order, the same framing and the same skipped names
(`rox-plugins/src/hash.rs`). So packing a folder and installing the result never asks
for approval again, and an update is a new hash that takes the Changed and re-approval
path ADR 30 already has. No version compare is added. The manifest is unchanged and
`api` stays 1: `Manifest` rejects unknown keys, and a 1.x folder has to stay loadable.

`plugin.json` is at the root of a package. A package whose files are wrapped in one
top-level folder is refused, with a message that says so. When a folder and a package
share an id, the folder wins, so an author's working copy shadows the release they
installed. A second package with an id already taken fails to load and names the file
that holds it.

Nothing about the gate changes. Installing lists a plugin and never switches it on. The
user's switch is still the approving act, the enable card still says the plugin runs as
a program with the user's permissions, and nothing runs before that switch.

Alternatives: packages only, with every 1.x folder converted on first launch. One shape
is simpler for the loader, and it breaks the authoring loop. An author edits files in a
folder and saves, and Developer mode (ADR 30's amendment) approves those saves while the
manifest's diff is empty. With packages only, every save would be a repack.

Hashing the archive's bytes as they sit on disk is the cheaper identity, one digest over
one file. It would make packing a folder a new identity, so an author's own approval
wouldn't carry over to the package they ship, and two zips of the same files could hash
differently on compression level or timestamps alone. Hashing what's inside ties the
identity to what runs.

Running straight out of the archive, with no unpacked copy, was ruled out by the spawn
contract above.

Costs. Every installed package is on disk twice, once as the `.roxp` and once unpacked.
Installing is now an action in rox where it used to be a folder someone dropped in,
though dropping a folder still works. Remove deletes a package and its unpacked copies,
and a folder stays on disk as it does today.

**Amended 2026-11-27: screenshots.** Andrew's product call. A package can carry
pictures of itself: `meta.previews` lists files under `previews/` in the folder, each
with an optional caption and the theme it was taken in. `meta` already ignores keys a
host doesn't know, so the manifest stays readable by every rox and `api` stays 1. The
pictures are folder files like any other and the hash covers them, so changing one is a
new hash that takes the re-approval path. Keeping them out of the hash would spare an
author a re-approval for a new screenshot, and it would let anything that can write the
folder swap a picture after approval and show it at the next card. ADR 30's threat model
already concedes local software, but the card is the one place a user reads before
approving, and a preview shown there should be the one approved. Pack checks every
picture and refuses the package with the reason; a reader skips a bad one. [ADR
35](35-adr-package-security.md)'s amendment of the same date holds the rules.

**Amended 2026-11-29: a renderer's names.** With [ADR 37](37-adr-render-targets.md)'s amendment of the same date. A renderer is this record's package under names of its own: a `.roxr` with `renderer.json` at its root, installed into a renderers folder beside the plugins folder. Everything else here holds for it: the hash over the entries, the unpacked copy under its hash in the one cache, a folder shadowing a package, a wrapped folder refused, and an update taking the Changed path. A `.roxp` that holds a renderer, or a `.roxr` that holds a plugin, is refused with a line saying how that kind ships. An id is one package's across both folders, since one approval record holds it.

**Amended 2026-11-30: an id is one package's within its kind.** Andrew's call, with [ADR 30](30-adr-plugins.md)'s amendment of the same date: "You should totally be able to have a roxr and a roxw under the same name. They're completely different types." A plugin and a renderer may share an id, since each now has its own approval record. Within a kind an id is still one package's, a folder ahead of a package and the file that sorts first among packages. Unpacked copies sit under their kind in the cache, so removing one kind's package never touches the other's. This supersedes "An id is one package's across both folders, since one approval record holds it" in the amendment of 2026-11-29.

**Amended 2026-12-03: removing and uninstalling.** Andrew's call, on pressing Remove on a renderer's row: "What does the X here even do? - it doesn't delete things?" Remove took rox's record of a package and left a folder where it was, so the row stayed and the file manager was the only way to be rid of it. Uninstalling is now a control of its own, a trash can on the row. It stops the package the way its switch does, moves its `.roxp`, `.roxr` or folder to the system trash, then takes its record, approval and cache, and the Catalog's record of its install. A folder goes too, since the trash keeps an author's work recoverable where deleting it outright wouldn't. Only an entry directly in the plugins or renderers folder is moved, and a link goes as the link. When the trash can't take it, the package stays installed and switched off, its record and approval kept, and the row says why. Installing the same package again asks for consent as a new install does. A plugin keeps Remove beside it, which takes its tracks, synced collections, settings and approval and leaves it installed, because what it put in the library is worth dropping on its own. A renderer puts nothing in the library and has only Uninstall, unless its folder is already gone. The data folder a plugin saves into stays either way, as [ADR 39](39-adr-plugin-sandbox.md)'s decision 5 has it. This supersedes "Remove deletes a package and its unpacked copies, and a folder stays on disk as it does today" under Costs.
