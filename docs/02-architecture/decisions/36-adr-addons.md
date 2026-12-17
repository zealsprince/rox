# ADR 36: Add-ons is a static index on one origin

**Status:** Decided 2026-11-15

Proposal: rox reads the add-ons index of workspaces, plugins and objects from one origin,
`https://addons.rox.music`, compiled into the app. Add-ons is a static JSON index plus a
record per package, the package files and their previews. An entry gets into the index
by review: a maintainer merges it, and the site's build computes each file's size and
sha256 from the committed file, so no author supplies a hash. A published file never
changes, and a new version is a new file.

rox browses the index in an Add-ons window, shows each package's card and previews, and
installs from it. An install downloads the file, checks it against the index's size and
hash, and hands it to the same import or install a file from disk takes, with the same
confirms ([ADR 35](35-adr-package-security.md)). An install link on the website is
`rox://install/<id>`, which opens the Add-ons window on that package. A link carries an
add-on id and never a URL, so rox only ever downloads what its own index names.

rox tracks what it installed from Add-ons by the sha256 it verified, and a package
has an update when the index's latest hash differs from that one. No package version is
compared anywhere: a version is the author's own string, shown and never parsed. A file
imported by hand is never tracked. Previews and the oldest rox a package runs on are
kept in the add-ons site's record, so packages carry no Add-ons-only fields.

rox fetches the index when the Add-ons window opens. It also fetches it in the
background alongside the app's own update check, as long as something installed from
Add-ons is on record. The last good index is kept on disk, and a failed fetch leaves it
in place for the window to show as a saved copy.

That shape comes from three things rox already holds to. Every request goes through one
blocking agent run on the background executor ([ADR 14](14-adr-online-providers.md)).
The update check runs at most once a day, only behind its switch, and a failed check
leaves the old cache for the next launch (`rox/src/startup/updates.rs:177-224`). And rox
works fully offline, with the network only adding
([scope](../../01-product/03-scope.md)). Add-ons keeps all three: its index is one
more blocking GET, its background request waits on the same switch and the same
interval, and with no network it degrades to the saved copy or to nothing, with nothing
else in rox depending on it. rox stays a client. The install link is the OS handing rox
a URL, and rox opens no port for it ([ADR 22](22-adr-control-surface.md)).

Alternatives: a dynamic API with accounts. It brings server-side search, ratings and
uploads. It's a service to run and secure, and accounts mean requests that identify the
user, which ADR 35's network rule refuses.

Open submissions, published without review. They take review load off one person, and
they need moderation, takedown and publisher signatures before they're safe to point an
install button at.

GitHub releases as the add-ons site, each package a release in its author's repository. No
site to run. Every author's repository becomes an origin rox talks to, there's no review
between a release and an install, and browsing means an API call per repository.

No in-app browsing, links only, with the website as the whole of Add-ons. It's the smallest
thing rox could do. The update check still needs an index to compare hashes against, and
installing would be a download followed by a file dialog, where an index lets rox verify
before anything reaches the import path.

Costs. A site to run and keep serving the same bytes for as long as a rox that reads its
layout is in use. Review load on one person, since every entry is merged by hand. A
second background request beside the update check for people who installed from
Add-ons. The origin is compiled in, so moving it takes a rox release. And the hash is
only as trustworthy as the origin it came from, which ADR 35 records as the open gap.

**Amended 2026-11-27: a record's previews take the package's shape.** An entry in a
record's `previews` is a path, as before, or the shape a package's card uses ([ADR
32](32-adr-plugin-packages.md)'s amendment) with `file` a plain path on the origin, so
one set of pictures serves Add-ons and the package. They're fetched only while the
Add-ons window is open and held to [ADR 35](35-adr-package-security.md)'s preview rules
like a package's own.

**Amended 2026-11-28: renderers are a kind of their own.** Following [ADR 37](37-adr-render-targets.md)'s amendment of 2026-11-16, which made renderers their own thing to the user. An index entry's `kind` is `workspace`, `renderer`, `plugin` or `object`, and the Add-ons window lists renderers under a tab of their own. The kind decides only where an entry lists. Once installed, the package's manifest says what it is: a renderer listed as a plugin, or the other way round, installs the same way and lands on the settings page its manifest belongs on. A look's or an object's `requires` is named from the index where it's shown, with the entry's name and kind, and offers to open Add-ons on that entry. Each package keeps its own install and its own enable card.

**Amended 2026-11-28: the user can point rox at another add-ons site.** Andrew's call, so Add-ons can outlive one person's hosting. A setting holds the address of one other origin, empty for rox's own, which stays the default. It's held to the rules the compiled-in origin is, plus a homepage's: https only in a release, a plain host and port, no path, no credentials, no redirects. One origin at a time, never two listings merged, since two add-ons sites mix ids and mean different things by reviewed. Only the Settings field sets it: no link, package, plugin or control-socket verb can. The window names the host while it isn't rox's own. The saved index and previews are kept per origin, each install records the origin it came from, and only that origin offers it an update. Changing the address removes or switches off nothing.

**Amended 2026-11-28: sandboxed by default, the rest behind a filter.** Andrew's call, answering [ADR 38](38-adr-renderer-sandbox.md)'s and [ADR 39](39-adr-plugin-sandbox.md)'s open question on what Add-ons lists. The Renderers and Plugins tabs list sandboxed packages, with network access shown on the entry. A package that runs with the user's permissions, one whose index entry says nothing about its tier, and every one on a system rox can't sandbox appear only behind a visible filter on that tab, which counts them and is off at every open. A link or a need that names one opens it, and Updates shows every update for what's installed whatever its tier, saying when it reaches more than the installed one. The index carries the tier and its asks; that's the add-ons index's word, so the window says so, and the package's own enable card stays the only approval.

**Amended 2026-11-30: a package is named by kind and id.** Andrew's call: "Why is the catalogue holding plugins and renderers under the same ID space? that makes no sense." An id is unique within its kind, and the pair names a package, written `<kind>/<id>`: two index entries may share an id when their kinds differ, a record is `packages/<kind>/<id>.json`, and `requires` lists `<kind>/<id>` strings. An install link is `rox://install/<kind>/<id>`. A link in the old form selects nothing, as any link rox can't read does. The record of installs and of dismissed updates is kept by kind and id. Nothing here was released, so no old shape is read. This supersedes `rox://install/<id>` in the decision above.

**Amended 2026-12-11: objects are not listed.** Andrew's call: "Can we take object publishing out of addons. I don't really think they should be a part of it." An index entry's `kind` is `workspace`, `renderer` or `plugin`. An entry of kind `object` is dropped as any kind rox doesn't know is, a `rox://install/object/<id>` link selects nothing, and an entry whose `requires` names an `object/<id>` is dropped. The Add-ons window has no Objects tab, and nothing it installs is offered to a canvas. A record of an object installed from Add-ons before this reads as a kind rox doesn't know, so it's never offered an update. The file itself stays in the objects folder. Objects are otherwise unchanged: Export Object, opening a `.roxo` from disk, a canvas's objects list, the approval of an object's shaders and `rox --check` work as [ADR 34](34-adr-objects.md) describes. This supersedes `object` in the list of kinds in the amendment of 2026-11-28.

**Amended 2026-12-16: packages stay on their authors' releases.** Andrew's call. The add-ons site holds the index, the records, rox's reports and the previews, and no package. The index's `file` is a path on the origin, as before, or an https link to another host, and the site's build writes the link. rox follows up to five https redirects for a linked file, since a forge hands a download to its storage host, and holds what arrives to the size and sha256 the index states. A GitHub release has to be immutable to be listed. A release that's deleted can't be installed, and nothing covers for it. An install shows its author's forge the user's address, so the window names the host beside the size. An entry may carry `downloads` and `stars`, two numbers the site's weekly job reads from GitHub. rox reads a path or a link, a size, a hash and two counts, and knows no forge, so another add-ons site can keep its files wherever it likes.
