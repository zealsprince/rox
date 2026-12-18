# Add-ons

The client side of Add-ons: what rox reads from the Add-ons origin, where it keeps
it, how an install runs, how a look names what it needs from it, and how the user points
rox at another Add-ons address. The decisions are [ADR 36](../02-architecture/decisions/36-adr-addons.md)
and its amendments, with [ADR 35](../02-architecture/decisions/35-adr-package-security.md)
for what an install may do. The site that serves Add-ons isn't part of rox and isn't
described here.

> **Version-sensitive.** Read against the wire in `rox-net/src/sources/addons.rs` and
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
    "file": "files/bars-1.0.roxr",
    "bytes": 12345,
    "sha256": "64 lowercase hex characters",
    "min_rox": "2.0.0"
  }
}
```

`kind` is `workspace`, `renderer` or `plugin`, and an entry of any other kind, `object`
included, is dropped. An id is unique within its kind, so two entries may share an `id` when their
`kind` differs: the pair is the key, written `<kind>/<id>` (`name` and `parse_name`), and
a second entry with the same pair is dropped. The kind decides the tab an entry lists under and the extension its file has
to carry, and the download is stored under that extension (`Kind::ext`,
`rox-net/src/sources/addons.rs`):

| `kind` | The file | What it has to hold |
|---|---|---|
| `workspace` | `.roxw` | `workspace.json` |
| `renderer` | `.roxr` | `renderer.json`, declaring `capabilities.renderer` |
| `plugin` | `.roxp` | `plugin.json`, declaring no renderer |

An entry whose file has another extension is dropped with a line naming the one its kind
ships as (`check_summary`). A download that holds the other kind's package is refused at
the store step with the line a file from disk gets, "This is a renderer. A renderer ships
as a .roxr file with a renderer.json manifest." or the plugin's, and the window shows it
in the user's language (`store`, `rox/src/addons.rs`; `why`,
`rox/src/addons_window.rs`). A renderer and a plugin both have to hold a manifest whose
`id` is the entry's.

`file` is a plain path under `<origin>/v1/`, or an https link to a plain host with no query,
fragment or credentials (`file_host`). A path is fetched with no redirect followed. A link
may take five, each https with no credentials (`hop`, `rox-net/src/download.rs`). Both are
held to `bytes` and `sha256`. The details name a linked file's host
beside its size, under Install.

`requires` lists what a package uses, each as `<kind>/<id>` of a kind Add-ons lists, and an
entry naming anything else is dropped. A package's record is `packages/<kind>/<id>.json`
(`record_path`), and holds the `id` alone.

The fields that say where a package comes from, how it runs and where it has builds are
read after the rest, each on its own (`extras`). One that doesn't read is left out with a
line in the log and the entry still lists, and `rox --check-addons` names it, since
those lines land in `dropped` too.

```json
{
  "id": "radio",
  "kind": "plugin",
  "source": "forge:someone/radio",
  "source_url": "https://forge.example/someone/radio",
  "sandbox": "sandboxed",
  "asks": { "network": true, "hosts": ["api.example.org"], "read": ["music"] },
  "programs": ["ffmpeg"],
  "platforms": ["linux-x86_64", "macos-aarch64"]
}
```

| Field | Read as | When it doesn't read |
|---|---|---|
| `source` | `<forge>:<owner>/<repo>`: a slug, then letters, digits, dots, hyphens and underscores. Shown as text | Left out |
| `source_url` | A link held to the homepage rule (`link`): `https://`, a plain host and port, nothing non-ASCII | Left out, and no link shows |
| `downloads`, `stars` | Whole numbers, zero or more. Both show in the details, and downloads on a cozy card | Left out |
| `sandbox` | `sandboxed` or `unconfined`, for a renderer or a plugin only | `Tier::Unknown` |
| `asks` | Beside `sandboxed`: `network`, a bool; `hosts`, plain hosts and only with `network`; `read`, folder slugs. All of it or nothing | `Tier::Unknown`: a host or a folder left out would make the entry look as if it reached less |
| `programs` | Plain program names, no path | Left out |
| `platforms` | `<os>-<arch>` keys, as `platform()` makes them | An empty list, so no build here |

A renderer or a plugin with no `sandbox` is `Tier::Unknown` and lists with the unconfined
ones. A workspace has no tier.

## Where it's kept

Under the data folder's `addons/`:

| Path | What |
|---|---|
| `index.json` | The last index rox's own address served, byte for byte |
| `previews/` | Pictures its window fetched, each under a hash of its URL |
| `elsewhere/<hash>/index.json`, `elsewhere/<hash>/previews/` | The same for another address, one folder per origin, named by a hash of the origin |
| `installed.json` | What was installed from any address, by the sha256 rox verified |
| `incoming/` | A download in flight, removed whatever the install answers |

A record in `installed.json` has the package's `id`, `kind`, `sha256` and `file`, and
`origin` when it came from an address other than rox's own, and it's found by its kind and
id together. A record without `origin` came from rox's own. An update is offered only
by the origin a package came from: the index's `latest.sha256` for the kind and id
differs from the record's, and the record's origin is the one in use (`updates_in`). A
dismissed update is kept by its kind, id and sha256. A workspace update goes over the
file its record names and keeps its name (`written_over`). A record naming anything but
a plain file in `workspaces/`, or one whose file is gone, keeps both instead, and the
log says why.

Uninstalling a plugin or a renderer in Settings drops its record once its file is in the
system trash, so Add-ons offers Install again (`forget`). Removing a plugin that stays
installed keeps the record, so its updates still show. Removing one whose file is already
gone drops it.

The index read last is also kept in memory with the origin it came from (`keep` and
`listed`), read at startup off the main thread (`prime`) and on every refresh. The lines
that name a required package read only that, so a line drawn every frame never fetches.

## How an entry runs, and what Add-ons lists first

The tier is the index's word for how a package runs. The enable card, built from the
package's own manifest once it's installed, is what's true, and only its Switch On
approves. The card in Add-ons says so once, under its banner: "Its own card says
what it gets on this computer before you switch it on."

With the Sandboxed only filter on, an entry that runs code is held back on its tab when its
tier isn't sandboxed, when it's `Unknown`, or when this system can't sandbox at all
(`support`), since there everything runs with the user's permissions (`loose`,
`rox/src/addons_window.rs`). Workspaces and the Updates tab hold nothing back.

On a system rox has no sandbox for, that filter would hold back every renderer and plugin
there is. The view menu has no Sandboxed only there and lists them all
(`never_sandboxes`). Each row keeps its tier's icon, and the enable card says what the
package can reach before anything runs.

| Where | What it does |
|---|---|
| All, Renderers, Plugins | Everything of that kind, and every workspace in All. All is the tab the window opens on. It sorts by name, and its rows name their kind. The view menu beside the tabs holds three filters as checked items: Sandboxed only, Runs on this computer, and Hide what's only on this computer. None is on until the user picks it (`Shows`). Under the Name sort, what isn't sandboxed or doesn't run here lists after the rest. A line under the list counts the matches the filters hide |
| A link or Find in Add-ons | The entry it names lists and opens whatever the filters say, with its tier on the card |
| The Add-ons Needs row | Names the tier beside Install when the need isn't sandboxed |
| Updates | Every update for something installed. One for a package that runs code is held against the installed one's tier (`installed_tier`): its manifest's asks, or the tier its approval recorded when its file is gone. The install record holds no tier. What it reaches that the installed one doesn't is listed under "This update asks for more than the version you have", and the row says "Asks for more". When nothing on this computer says, the card says rox can't tell |

The Needs row and the card word a tier as the enable card's banner does, with its icon and
tone. A row in the list has the icon and tone, and the banner's words on hover:

| Tier | Needs row | Card's banner |
|---|---|---|
| Sandboxed | Sandboxed | Sandboxed: it can't read your files or use the network. |
| Sandboxed, asking | Sandboxed, uses the network (or reads your folders) | The enable card's first line for those asks (`sandboxed_line`), one clause for files and one for the network, with a host list this system can't hold read as any computer. Then each ask as the card words it under "It asks for", hosts folded after three with the count kept |
| Unconfined | Runs with your permissions | Not sandboxed: it runs with your permissions... |
| Unknown | Doesn't say whether it's sandboxed | Add-ons doesn't say whether it runs in the sandbox... |
| Any, on a system rox can't sandbox | Runs with your permissions here | Not sandboxed, then the card's own reason for this system |

A program the entry names is looked up on the search path a package gets
(`find_program`), found or not, and nothing is run. An entry whose `platforms` don't
hold this computer's key is left out by that filter and counted under the list. Listed, its
row has a red mark and its Install is off, both naming the platforms it runs on.
The install refuses it too (`builds_here`, `rox/src/addons.rs`), so a script gets the same
answer as the window.

A row is a card with a picture and three lines as tall as the picture: the name beside the
download and star counts, the summary, then the author beside the marks. A count the index
leaves out isn't shown. Installed, and installed from a file, are a check among the marks
that says which on hover. An update keeps its words. The button next to the search switches
to compact, two lines with no card and no counts (`addons_compact` in `settings.json`).

### Order

The view menu's Sort items order every tab, and the menu's button names the one picked,
adding "filtered" when a filter is on. Name orders by name under All and by the index's own
order elsewhere, with what isn't sandboxed or doesn't run here after the rest. Downloads
and Stars rank by the count, ties by name. A count ranks on its own there: what doesn't
build here or isn't sandboxed sits where its count puts it, with its mark.

Ascending and Descending under the sorts turn the order round. Picking a sort sets the way
it usually runs: names from A, counts from the most. What has no count lists after
everything that has one either way round, so an entry from this computer lists after the
index's.

The sort, its direction and the filters are saved in `settings.json` (`addons_sort`,
`addons_descending`, `addons_sandboxed_only`, `addons_runs_here_only`,
`addons_hide_local`), so the window opens as it was left. The marks are icons that say themselves on hover. The tier's has the first lines of the enable card and
what the entry asks for. A mark shows for each system in `platforms`, once whatever its
processors, and the details name each platform. An entry without the field shows none.

The source shows as text with Copy beside it, and its `source_url` as a link labelled
with its host. rox holds no table of forges: the index builds the URL, and rox only
checks it.

## What's on this computer

A renderer or a plugin on this computer that the index doesn't list is listed beside the
index's entries, under All and its kind's tab, and search finds it (`add_local`,
`rox/src/addons_window.rs`). Its row says "Installed from a file". The packages are the ones
the Renderers and Plugins pages show, packed files and loose folders both
(`plugins::loaded`). One that doesn't load far enough to have a manifest isn't listed, and
one the index lists shows as the index's entry.

Everything on its row and its details comes from its own manifest, held to the caps an
index entry's text is held to (`local_entry`): the name, author, version, license,
description, homepage (`meta.website`) and previews. The previews are read from the package
the way its enable card reads them (`previews::Set::of_plugin`), and never fetched from the
Add-ons address. Its tier is the one its manifest declares (`declared`, `rox/src/addons.rs`),
hosts included. A native entry's platforms are the keys it has builds under, and a script
entry has none. The Sandboxed only and Runs on this computer filters treat it as they treat
an index entry with the same tier and platforms. Hide what's only on this computer leaves
these out and counts them under the list. One that's selected or that a link names still
lists.

It has no Install or Update. In their place the details offer Open Renderers Settings or
Open Plugins Settings, which opens that page and switches nothing on. The size under it is
the packed file's, and a folder shows none. Showing it loads and runs nothing.

The "Installed from a file" line in the details has two buttons. They show for this
computer's packages and for an index entry whose file on disk matches the index's, since
both draw that line. An entry installed through Add-ons doesn't draw it and has neither.

| Button | What it does |
|---|---|
| Reveal | Shows the package's `.roxr` or `.roxp` in the system file browser, or its folder for a loose one (`reveal_path`) |
| Remove | Asks first, in the words of the Renderers and Plugins pages' Uninstall: what goes, and for a plugin the folder of files it saved, which stays. Cancel is the default, and Escape or Enter is a no. Remove is the uninstall those pages run (`plugins::uninstall` with the same trash): it switches the package off, stops a running plugin, moves the file or folder to the system trash, removes its cached copy, then drops its record, approval, cache and library rows, and forgets its Add-ons install record. The entry leaves the list and the details close. When the move fails nothing is removed, and the line under the buttons says why |

## Keeping the list current

The window lists the folders when it opens, and Retry rescans them (`plugins::rescan`),
which reads the folders and runs nothing. It also watches the host's plugin generation, the
number the Renderers and Plugins pages watch (`plugins::generation`). An install from any
door (the window's Install, a dropped file, `roxctl`, the Settings pages) and a removal from
either side rescan, which moves that number, and the window lists again from the saved index
and the folders (`relist`). A package that left takes the selection with it.

## The details' pictures

How the pictures are laid out depends on how many there are (`banner`):

| Pictures | Layout |
|---|---|
| One | Across the width |
| Two | Side by side, sharing the width |
| Three or more | The first across the width, the rest in one row under it |

The row grows to fill the width when its pictures fit, and keeps to 88 pixels and scrolls
sideways when they don't (`strip_height`). A wheel over a row that scrolls moves it
sideways, and moves the page once the row is at its end. The row and the page are each
held to their own axis, because gpui otherwise gives each the other's axis and the two
move at once.

Heights are in pixels from the pane, measured the frame before. The first picture takes the
height its own shape gives at its width (a shape narrower than 1.2:1 counts as 1.2:1), up
to a share of the pane's height, and a pane too short for the shape crops it.

From 800 pixels of pane the pictures sit beside the words (`beside`): the words take 38% of
the width, between 340 and 520 pixels, and the pictures the rest. Narrower than that the
pictures are above the words, both across the pane. A package with no pictures keeps its
words to 720 pixels (`PAGE_MAX_W`). Widths are set in pixels once the pane is measured.
Under a `max_w` alone, a paragraph was laid out for the pane's width and drawn at the cap,
which left it one line taller than its box and over the block below.

These list with no index at all. When the window has no saved index and the fetch fails,
what's on this computer still lists, and the line under the tabs says "Couldn't reach
Add-ons. This list has only what's on this computer." in place of the saved-copy line.
"Nothing here yet" shows only when a tab has nothing from either.

Workspaces and objects aren't listed this way. A workspace imported from a file is stored
in `workspaces/` beside the user's own, with nothing that tells them apart, and Add-ons lists
no objects.

## What a look needs

A workspace's apply confirm, an object's place confirm, a stopped render target, the
Renderer panel and the Add-ons Needs row all word a required `<kind>/<id>` the same way,
and look the package up by both (`need`, `rox/src/needs.rs`). An installed package is named from its manifest, and one
that isn't from the index in memory. Nothing else is asked. A workspace's or an object's
own layouts are read again for what they use, so a plain id its file lists names nothing
(`required`, `rox/src/workspaces.rs` and `rox/src/objects.rs`).

| Here | Line | Offers |
|---|---|---|
| Not installed, listed | Bars (Renderer) isn't installed | Find in Add-ons, which opens Add-ons on it. In the Add-ons window's own Needs row, Install |
| Not installed, not listed | renderer/old isn't installed, and Add-ons doesn't list it | Nothing on a confirm. A stopped target offers Open Renderers Settings |
| Not installed, no index read | renderer/old isn't installed | Find in Add-ons |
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
Add-ons window the user pressed Install in (`offer`, `rox/src/addons.rs`).

## Another address

Settings, Application, Add-ons has one field, Add-ons Address. Empty is rox's own
address. The field takes `https://` and a plain host with an optional port, held to the
rules Add-ons holds a homepage link to: letters, digits, dots and hyphens, not
starting or ending with a dot or a hyphen, one trailing slash dropped, and no path,
query, fragment, credentials or bracketed address (`Origin::user`,
`rox-net/src/sources/addons.rs`). Anything else shows "An https address with only a
host, like https://addons.example.org" under the field and isn't saved. A debug build
also takes `http://127.0.0.1` with a port, as `ROX_ADDONS_ORIGIN` does; a release build
compiles neither in.

The address is saved when the edit ends. It moves Add-ons to the new origin at
once: an open window drops what it showed and fetches the new index, and the saved
index and previews for that origin are read in their place (`moved`). Nothing installed
is removed or switched off.

While the address isn't rox's own, the Add-ons window says "Add-ons at
addons.example.org, set in Settings" under its search box, and an install's progress and
its failure line name the host. The enable card doesn't: it's about what a package gets,
and the same card shows for a file installed by hand.

Only the field writes the address (`set_address`). An install link is
`rox://install/<kind>/<id>` and is resolved against whatever address is set
(`install_name`, `rox/src/addons_window.rs`). A link without the kind, the old form,
selects nothing and leaves a line in the log, as any other link rox can't read does. A workspace, an object and a package carry no
settings. Plugins can't write settings, and the control socket's `settings.set` reaches
only the keys it lists, which this isn't.

## Checking without the app

The Add-ons site's build has to refuse what rox would refuse, and it runs where no rox is
running. The `rox` binary does that on its own when its first argument asks, before it
claims the single instance, reads a setting or opens a window (`from_args`,
`rox/src/check.rs`):

```sh
rox --check <file> [--since <older file>] [--previews <folder>]
rox --check-addons <site folder>
```

Each prints one JSON report on stdout and exits 0 when everything passes, 1 when rox
refuses something and 2 on a usage error. The text is always English (`en-CA`).

`--check` pins the data folder to a scratch folder under the system's temp folder first
(`use_data_dir`, `rox-core/src/settings.rs`), so the user's settings, approvals and
installs are never read or written, and removes it after. Then it runs the path a file
from disk takes:

| File | What runs |
|---|---|
| `.roxw` | The workspace import into the scratch folder (`import_file_in`), then the card's previews through `roxw::read_preview`. Its shaders are the ones the apply confirm would ask about (`unapproved_shaders`), and its `requires` the `<kind>/<id>`s the apply confirm would name (`required`) |
| `.roxo` | The object install into the scratch folder (`install_in`), every file in its table read against its hash as a place does (`roxo::read_asset`), then its previews. Its `requires` are the `<kind>/<id>`s the place confirm would name (`required`) |
| `.roxp`, `.roxr` | `package::peek`, a copy into a scratch folder of its kind under the name install gives it, and a scan of that folder (`loader::scan`). It passes only when the scan loads it, as Pack requires. One under the other kind's names is refused with the line install gives. `"format"` is the extension, `roxp` or `roxr` |

For a plugin or a renderer the report carries the enable card's `Model`, both as data
and as text in the order every host draws it (`ORDER`). The tier the card words is the
one the manifest gives on a system that holds the whole sandbox (`declared_tier`), with
no interpreter path and every declared program marked not found, so two machines give
the same report. `--since` builds the card with a record approved for the older file,
so the change list is the one someone updating sees. Building the card approves
nothing: approval is still only `EnableCard::accept`.

What the machine running the check has installed doesn't decide whether a package
passes. A scan that stops only because the interpreter a script names isn't on this
machine, or because a native package has no build for this platform, still passes
(`not_here`). The report's `here` is `{"runs": true}`, or `{"runs": false, "why": ...}`
with the loader's line. The loader stops at that point, so the check makes the ones that
come after it itself: every entry the manifest names is in the package, each platform's
build included (`entries_present`, `rox-plugins/src/manifest.rs`), and its icons read. A
site's build runs on one machine for every platform, so it needs no interpreter
installed and a package with no Linux build can be listed.

`--check-addons` reads `<site folder>/v1/` the way the client does: the index and every
record, at `packages/<kind>/<id>.json`, through `parse_index` and `parse_record` under their caps, nothing dropped, each
record's newest version equal to the index's `latest`, every `min_rox` readable by
`runs_here`, and every file and preview present at its stated size and hash, each
preview a picture rox decodes under the preview cap.

A scan resolves a `python3` interpreter by running each candidate with `--version`. A
candidate inside the package's own folder is taken as found and never run, so neither
checking nor installing runs a file the package ships.

## Reference

| File | What it holds |
|---|---|
| `rox-net/src/sources/addons.rs` | The wire: `Origin`, `Origin::user`, `Kind`, the index and the record |
| `rox/src/addons.rs` | The client: the origin in use, the saved index, the record of installs, the install |
| `rox/src/addons_window.rs` | The window: tabs by kind, the view menu's sort and filters, the card, the Needs row, what's on this computer, Reveal and Remove, relisting on the host's generation |
| `rox/src/needs.rs` | A required id's words and what it offers |
| `rox/src/settings/window/application_page.rs` | The Add-ons Address field |
| `rox/src/check.rs` | `rox --check` and `rox --check-addons` |
