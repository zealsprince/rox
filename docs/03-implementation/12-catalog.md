# Catalog

The client side of the catalog: what rox reads from the catalog's origin, where it keeps
it, how an install runs, how a look names what it needs from it, and how the user points
rox at another catalog. The decisions are [ADR 36](../02-architecture/decisions/36-adr-catalog.md)
and its amendments, with [ADR 35](../02-architecture/decisions/35-adr-package-security.md)
for what an install may do. The site that serves a catalog isn't part of rox and isn't
described here.

> **Version-sensitive.** Read against the wire in `rox-net/src/sources/catalog.rs` and
> `rox-net/src/download.rs` on `ureq` 2. The layout below is `/v1/`.

## The index

rox reads `<origin>/v1/index.json`, at most 4 MiB, with no redirect followed and ten
seconds for the whole request (`fetch_index_text`). It has to say `"version": 1`. Each
entry in `packages` is read on its own, and one that doesn't read costs only itself,
with a line in the log (`parse_index`).

```json
{
  "id": "bars",
  "kind": "renderer",
  "name": "Bars",
  "author": "someone",
  "summary": "One line of plain text.",
  "latest": {
    "version": "1.0",
    "file": "files/bars-1.0.roxp",
    "bytes": 12345,
    "sha256": "64 lowercase hex characters",
    "min_rox": "2.0.0"
  }
}
```

`kind` is `workspace`, `renderer`, `plugin` or `object`, and an entry of any other kind
is dropped. A catalog lists a package whose manifest declares `renderer` as `renderer`.
The kind only decides the tab it lists under. Once installed, the package's manifest
says what it is: a `.roxp` lands on the Renderers page when its manifest declares a
renderer and on the Plugins page when it doesn't, whichever kind the index gave it
(`store`, `rox/src/catalog.rs`). A `renderer` and a `plugin` both download as `.roxp`,
and both have to hold a manifest whose `id` is the entry's.

`requires` lists the ids a workspace or an object uses: each a plain id, and an entry
naming one that isn't is dropped.

## Where it's kept

Under the data folder's `catalog/`:

| Path | What |
|---|---|
| `index.json` | The last index rox's own catalog served, byte for byte |
| `previews/` | Pictures its window fetched, each under a hash of its URL |
| `elsewhere/<hash>/index.json`, `elsewhere/<hash>/previews/` | The same for another catalog, one folder per origin, named by a hash of the origin |
| `installed.json` | What was installed from any catalog, by the sha256 rox verified |
| `incoming/` | A download in flight, removed whatever the install answers |

A record in `installed.json` has the package's `id`, `kind`, `sha256` and `file`, and
`origin` when it came from a catalog other than rox's own. A record without `origin` is
rox's own catalog's. An update is offered only by the origin a package came from: the
index's `latest.sha256` for the id differs from the record's, and the record's origin is
the one in use (`updates_in`).

The index read last is also kept in memory with the origin it came from (`keep` and
`listed`), read at startup off the main thread (`prime`) and on every refresh. The lines
that name a required package read only that, so a line drawn every frame never fetches.

## What a look needs

A workspace's apply confirm, an object's place confirm, a stopped render target, the
Renderer panel and the Catalog's Needs row all word a required id the same way
(`need`, `rox/src/needs.rs`). An installed package is named from its manifest, and one
that isn't from the index in memory. Nothing else is asked.

| Here | Line | Offers |
|---|---|---|
| Not installed, listed | Bars (Renderer) isn't installed | Find in Catalog, which opens the Catalog on it. In the Catalog's own Needs row, Install |
| Not installed, not listed | roxr-old isn't installed, and the catalog doesn't list it | Nothing on a confirm. A stopped target offers Open Renderers Settings |
| Not installed, no index read | roxr-old isn't installed | Find in Catalog |
| Installed and off, or changed since its approval | Bars (Renderer) is switched off | Switch On..., which opens its settings page with its enable card up |
| A renderer whose declared programs aren't found | Bars (Renderer) needs a program that isn't found | Open Renderers Settings |
| A plugin switched on that isn't running | Tones (Plugin) isn't running | Open Plugins Settings |
| Doesn't load | Bars (Renderer) doesn't load | Its settings page |

Install from a Needs row runs the install the entry's own card runs. Switch On... only
raises the card (`switch_on` and `requested_card`), and only the card's Switch On
approves. A renderer installed and switched on reaches a target that names it without a
restart or a re-apply: the rescan after an install and the apply after a switch both
tell every target resting on a refusal to try again (`renderers_moved`,
`rox/src/canvas/target.rs`).

An install's confirm is drawn in the workspace's window, which comes in front of the
Catalog window the user pressed Install in (`offer`, `rox/src/catalog.rs`).

## Another catalog

Settings, Application, Catalog has one field, Catalog Address. Empty is rox's own
catalog. The field takes `https://` and a plain host with an optional port, held to the
rules the Catalog holds a homepage link to: letters, digits, dots and hyphens, not
starting or ending with a dot or a hyphen, one trailing slash dropped, and no path,
query, fragment, credentials or bracketed address (`Origin::user`,
`rox-net/src/sources/catalog.rs`). Anything else shows "An https address with only a
host, like https://catalog.example.org" under the field and isn't saved. A debug build
also takes `http://127.0.0.1` with a port, as `ROX_CATALOG_ORIGIN` does; a release build
compiles neither in.

The address is saved when the edit ends. It moves the Catalog to the new origin at
once: an open window drops what it showed and fetches the new index, and the saved
index and previews for that origin are read in their place (`moved`). Nothing installed
is removed or switched off.

While the address isn't rox's own, the Catalog window says "The catalog at
catalog.example.org, set in Settings" under its search box, and an install's progress and
its failure line name the host. The enable card doesn't: it's about what a package gets,
and the same card shows for a file installed by hand.

Only the field writes the address (`set_address`). An install link carries an id and is
resolved against whatever catalog is set. A workspace, an object and a package carry no
settings. Plugins can't write settings, and the control socket's `settings.set` reaches
only the keys it lists, which this isn't.

## Checking without the app

A catalog's build has to refuse what rox would refuse, and it runs where no rox is
running. The `rox` binary does that on its own when its first argument asks, before it
claims the single instance, reads a setting or opens a window (`from_args`,
`rox/src/check.rs`):

```sh
rox --check <file> [--since <older file>] [--previews <folder>]
rox --check-catalog <site folder>
```

Each prints one JSON report on stdout and exits 0 when everything passes, 1 when rox
refuses something and 2 on a usage error. The text is always English (`en-CA`).

`--check` pins the data folder to a scratch folder under the system's temp folder first
(`use_data_dir`, `rox-core/src/settings.rs`), so the user's settings, approvals and
installs are never read or written, and removes it after. Then it runs the path a file
from disk takes:

| File | What runs |
|---|---|
| `.roxw` | The workspace import into the scratch folder (`import_file_in`), then the card's previews through `roxw::read_preview`. Its shaders are the ones the apply confirm would ask about (`unapproved_shaders`) |
| `.roxo` | The object install into the scratch folder (`install_in`), every file in its table read against its hash as a place does (`roxo::read_asset`), then its previews |
| `.roxp` | `package::peek`, a copy into a scratch plugins folder under the name install gives it, and a scan of that folder (`loader::scan`). It passes only when the scan loads it, as Pack requires |

For a plugin or a renderer the report carries the enable card's `Model`, both as data
and as text in the order every host draws it (`ORDER`). The tier the card words is the
one the manifest gives on a system that holds the whole sandbox (`declared_tier`), with
no interpreter path and every declared program marked not found, so two machines give
the same report. `--since` builds the card with a record approved for the older file,
so the change list is the one someone updating sees. Building the card approves
nothing: approval is still only `EnableCard::accept`.

`--check-catalog` reads `<site folder>/v1/` the way the client does: the index and every
record through `parse_index` and `parse_record` under their caps, nothing dropped, each
record's newest version equal to the index's `latest`, every `min_rox` readable by
`runs_here`, and every file and preview present at its stated size and hash, each
preview a picture rox decodes under the preview cap.

A scan resolves a `python3` interpreter by running each candidate with `--version`. A
candidate inside the package's own folder is taken as found and never run, so neither
checking nor installing runs a file the package ships.

## Reference

| File | What it holds |
|---|---|
| `rox-net/src/sources/catalog.rs` | The wire: `Origin`, `Origin::user`, `Kind`, the index and the record |
| `rox/src/catalog.rs` | The client: the origin in use, the saved index, the record of installs, the install |
| `rox/src/catalog_window.rs` | The window: tabs by kind, the card, the Needs row |
| `rox/src/needs.rs` | A required id's words and what it offers |
| `rox/src/settings/window/application_page.rs` | The Catalog Address field |
| `rox/src/check.rs` | `rox --check` and `rox --check-catalog` |
