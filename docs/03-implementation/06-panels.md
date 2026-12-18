# Panels

How the panel system is built: the layout tree and how it serializes, the panel config
model, the customize windows, and pop-out into OS windows. This makes the UI shell
contract from
[components](../02-architecture/02-components.md#ui-shell-and-panel-system) concrete: a
duplicated panel is a second view with its own config over the same entities, a
popped-out panel is a second OS window over those same entities, and a layout serializes
to disk as a shareable artifact. Version-sensitive: the dock is the vendored
`rox-dock` crate, layouts serialize as JSON with serde, saved workspaces are zip archives
written through `rox-package` on `zip` 9, and the whole thing is gpui entities and
windows.

## The layout tree

rox runs one dock tree rather than the usual center-plus-side-docks arrangement. The root
is a vertical `StackPanel`: the center `TabPanel` over a horizontal transport row
(`StackPanel`) holding the info, playback, seek, and volume panels, the row pinned at
`TRANSPORT_ROW_H` = 120 px. One tree means closing or moving everything in one region
collapses the rest up into the space. It's built in
`crates/rox/src/workspace.rs` with `DockItem::split_with_sizes` and `DockItem::tabs`.

The live tree is `DockItem` nodes (Split, Tabs, Panel, Tiles); `StackPanel` is a
resizable split, `TabPanel` a tab group, and the leaves are the panels themselves.
Split ratios are dragged at the split level, tabs are dragged between groups, and a
middle-drag out of the window pops a panel into its own OS window (see below).

A right-click in a panel opens the panel's menu, the one its tab opens, wherever nothing
inside the panel opens a menu of its own: an empty state, a loading face, the space under
the last row. One press opens one menu. Every menu under the pointer offers itself while the
press bubbles, innermost first. Once the press is dispatched, the first offer that opens a
menu with items takes it (`offer_menu`, from the `c6-context-menu-one-per-press` patch to
gpui-component). A row's menu, a text field's and a canvas's sit inside the panel, so they
win. A content menu with nothing for the spot, such as the library table's off its rows,
passes the press on. The tab group makes its offer through `TabPanel::offer_panel_menu`, and
`PopoutHost` makes the same one for a popped-out panel. A press that something inside stops
from propagating reaches no offer outside it, which is how a volume slider keeps the
panel's menu shut.

A middle-button or Alt drag of a panel is the dock's own, held in `DockArea::middle_drag`
from the moment `TabPanel::armed_move` starts it. A tab dragged with the left button is
gpui's active drag. Escape ends either while it's in flight and leaves the panel where it
was, with nothing moved, popped out or recorded: a keystroke interceptor set up in
`rox_dock::init` calls `rox_dock::cancel_panel_drag`, which drops the drag and repaints
its previews away before any binding sees the key. With no drag in flight the key goes
where it always did. The release that follows finds no drag and does nothing.

## Design mode

Design mode is one app-wide flag, `rox_dock::design_mode`, set through
`rox_core::settings::set_design_mode`. Every way of flipping it goes there: the toggle
at the left end of the menubar, the Window menu's Design Mode row, the keymap's
`toggle_design_mode` (Ctrl+Shift+D, Cmd+Shift+D on macOS), the socket's
`rox::ToggleDesignMode`, and the Appearance page's switch. Off, the layout is
furniture. `TabPanel::is_locked` reports every group locked, so tabs don't drag and
nothing drops in, and `can_close_panel` refuses every close. A panel's own menu drops
its Add Panel flyout, Save As Preset, Rename, Replace, Duplicate, Pop Out and Close, and a
container hides the controls it floats over its slots. A fresh install starts with it off.

While it's on, a hint floats at the foot of the dock with the welcome tour's words: drag a
tab, or hold the middle button or Alt and the left button anywhere in a panel, to move it
(`Workspace::design_hint`, `workspace/launcher.rs`). Only its close button takes a hitbox,
so a press on the words lands on the panel beneath. It hides while a panel drag is in flight
(`rox_dock::panel_drag_in_flight`). The first drop that moves a panel, in any window, runs
the app's `rox_dock::on_panel_dropped` hook, which saves `panel_dragged` (a declared setting
with no row), and the close button saves the same setting. Once that's set, no window shows
the hint again. A fresh install and a
settings file without the key both start unset. An empty window has its own launcher, so it
shows none. The Keymap page lists the same drags
under Dragging Panels, with Escape to cancel one (`drag_rows`,
`settings/window/keymap_page.rs`). They're fixed in the dock, so the rows show them and
can't rebind them.

The menubar's Panels menu only shows while it's on, since every row in it but the first
puts a panel into the layout. It comes last, after Workspace, on the in-window bar, in
the menu panel and on the macOS bar (`MENUS`, `bar_menus` and `menu_shows` in
`workspace.rs`), so the menus ahead of it don't move when it shows. The macOS
bar can't add and drop a menu by state or grey a row, so there the Panels menu stays and,
with design mode off, holds only Composition and a row that turns design mode on
(`gated_items`, `workspace/native_menu.rs`). An empty window keeps its own panel list in
either state, since an empty window has nothing else to do. Opening one turns design
mode on, so its buttons are there to build with (`Workspace::run`, `workspace/menubar.rs`).

Below Composition the menu runs in three headed parts. Built-in Panels holds the
catalog's groups. Add-on Panels holds Plugins and Renderers and shows only while one of
them does (`MenuEntry::AddonSection`, `addons_show`). Saved holds Presets. Renderers shows
once a renderer is approved and switched on, with a row for each such renderer that opens a
panel set to it (`renderer_entries`, `panel_catalog::renderer_preset`). A renderer that
isn't approved yet is switched on from the Renderers settings page, a canvas's Render
Target row in Add to Canvas or the backdrop, each through its consent card. Add Panel, a composite's slot
picker, Replace and New Window from Panel run under the same three headings, less
Composition, which opens a window rather than placing a panel (`panel_presets::built_in_heading`,
`add_ons_and_saved`, `panel_window_rows`). They and the empty window's list carry the same Renderers group,
and none of them lists the renderer panel under Visualizers (`VISUALIZERS_IN_MENUS`,
`panel_catalog::menu_sections`, `panel_presets::renderers_submenu`, `renderers_group`). The
panel kind stays in the catalog, so a saved layout or preset holding one with nothing
picked restores it, and it offers Pick a Renderer. The macOS bar draws each heading as a
separator.

The Panels menu's first row opens the Composition window (`composition_window.rs`): the
window's dock as a tree of splits, tab groups and panels, with arrows to reorder a row,
a lock and a gear on each panel, and Convert to Canvas (see Canvases below). The
Layout settings page's Composition section embeds the same `CompositionView`, so the
two always show the same thing.

Each row carries an icon (a split's by direction, a tab group's, a panel's from the Add
Panel catalogue) and a rail per level. A split is named by its direction and its place in
its parent ("Rows" at the root, then "Top: columns", "Middle: columns", "Row 2: columns"
past three children), and a tab group names the tab that's showing. Any row with children
folds from its chevron or name. Fold state is keyed by the container's entity, so it lasts
through a reorder, a lock and a removal while the view lives, and a rebuilt layout opens
again. A folded row lists the panels under it, cut with "+N", and an open one shows its
child count. A split holding one child draws exactly that child, so the tree shows the
child in the split's place and its arrows move and lift the split. Hovering a row outlines
the node in the main window (`composition_window/outline.rs`): the row hands over its path
from the dock down, and the workspace paints one quad over the deepest step that is
showing, from bounds the dock wrote in that frame's prepaint (`StackPanel::bounds` and
`cell_bounds`, `TabPanel::content_bounds`). An inactive tab or a closed drawer outlines
what holds it. An arrangement's cell is measured by `outline::probe`, which each
arrangement places in its cells and which exists only while that cell is on a hovered
path. Nothing is outlined and nothing is measured while no row is hovered. A panel row in a tab group also has a cross that
removes the panel through the same `TabPanel::remove_panel` a close runs. Like the
arrows, it works with design mode off as well. A locked panel asks first, and Undo
brings a removed one back (see the next section). Splits and groups have
no cross: the dock has no close for them, and a group goes on its own once its last panel
does. A panel hosted in a container's slot has none either; the container's own slot
menu removes it.

## Closing a panel and bringing it back

Every way a panel leaves a tab group for good ends in `TabPanel::remove_panel`: a
middle-click on its tab, the keymap's `close_panel` (`rox_dock::ClosePanel` on the
focused group), Close in its menu (after the confirm, for a locked panel) and the
layout tree's cross. Before it detaches the panel, `remove_panel` captures a
`rox_dock::Closed` (`rox-dock/src/closed.rs`): the panel's dump, its window, its dock,
its group and tab index, and a seat for each split above it that empties along with it,
holding that split's axis, the branch's index and every share (weight and size). Moves
capture nothing. `move_panel_out` runs the removal under `panel_moving`, which covers Pop
Out, a middle-drag out of the window and docking at the root's edge, and a preset
swapping in a new panel runs it under `rox_dock::unrecorded`. Two more removals report
on their own. A child that leaves an arrangement for good goes through
`composite::close_hosted`, whichever way it leaves: Remove in the slot's menu, Remove in
the child's own menu, or Close there. It's recorded with a refill that puts a panel back
into the slot it left (`composite::Slots::refill_child`). Pop Out on a child is a move
and records nothing. The other is closing a pop-out window, which reports the hosted
panel's dump from the `PopoutHost` release unless Dock Back took it home first.

The app keeps the last ten in `workspace/closed.rs`, in memory for the session and never
saved. The keymap's `reopen_closed_panel` (Ctrl+Z, Cmd+Z on macOS) puts the newest back.
It binds in `Workspace || LayoutTree`: the workspace and pop-out windows, and the layout
tree, which sets `LayoutTree` and takes focus when its cross is pressed, since neither
window around it is a workspace. Every context that keeps its own undo on the chord is
deeper than those, so gpui's deepest-context rule leaves the chord with it: a text field
(`Input`), a canvas in design mode (`Canvas`), the queue (`QueueUndo`) and the playlists
(`PlaylistsUndo`). A panel closed while one of those has focus comes back once focus
moves off it. A canvas outside design mode sets no context, so the chord restores a
panel there. A closed panel that held the focus hands it to its group's shown tab. When
the group went with it, `remove_panel` drops the focus and the workspace takes it back on
the next frame, since a window with nothing focused matches no `Workspace` binding and the
chord would do nothing right after the close.

A restore rebuilds the panel from its dump through the panel registry, as a layout load
does, so whatever gates a panel still decides: a Renderer panel comes back with its
renderer still waiting on its own approval. It goes back as close to its seat as the
tree allows. A group still in the tree takes it back at its old index, clamped to the
tabs it has now. A group that went with the panel is rebuilt in the nearest seat whose
split is still in the tree, along with any split between them, and that split gets its
old shares back when it holds as many panels as it did. Anything short of the old index
or the old shares is reported as nearby, with a toast. With nothing of the seat left in
the tree, or the window gone, the panel goes where Dock Back sends a panel with no live
group (`dock_back_home`), with a toast saying so. A container whose slot has been filled
since, or that has gone, sends it the same way. A closed pop-out comes back in a pop-out
window of its own. There's no redo: the list holds closes, not a history of layout
edits, and closing the panel again is the redo.

## Layout serialization

A layout dumps to `DockAreaState` (`rox-dock/src/state.rs`), serialized as JSON. rox uses
the `center` field only; `left_dock` / `right_dock` / `bottom_dock` stay `None` and are
skipped:

```rust
pub struct DockAreaState {
    pub version: Option<usize>,
    pub center: PanelState,
    pub left_dock: Option<DockState>,
    pub right_dock: Option<DockState>,
    pub bottom_dock: Option<DockState>,
}
```

`PanelState` is the recursive tree node:

```rust
pub struct PanelState {
    pub panel_name: String,       // "StackPanel", "TabPanel", or a leaf's name
    pub children: Vec<PanelState>,
    pub info: PanelInfo,
}

pub enum PanelInfo {
    #[serde(rename = "stack")] Stack { sizes: Vec<Pixels>, axis: usize }, // axis 0 = horizontal
    #[serde(rename = "tabs")]  Tabs { active_index: usize },
    #[serde(rename = "panel")] Panel(serde_json::Value),                  // the leaf's config
    #[serde(rename = "tiles")] Tiles { metas: Vec<TileMeta> },
}
```

Container nodes set `panel_name` to `"StackPanel"` or `"TabPanel"` and store their split
sizes or active tab in `info`; leaf nodes store the panel's own name (`"library"`,
`"spectrum"`, `"seek"`) and its config as a raw JSON blob in `PanelInfo::Panel`.
Restoring walks the tree: containers rebuild from their `Stack` / `Tabs` info, and a
leaf routes its name through the `PanelRegistry` to build the panel, feeding the config
blob back in. An unknown name comes back as an invalid-panel placeholder rather than
failing the whole restore.

The dump is stored raw, in `workspace.json` rather than the settings file
([ADR 20](../02-architecture/decisions/20-adr-settings-split.md)). The live working
layout is `LookState::layout` (`serde_json::Value`); saved presets are
`LookState::bundle.layouts`, a `Vec<NamedLayout>` (a `name`, a raw `dump`, and an
optional window `size`); unsaved edits per preset are `LookState::layout_edits`. The dump
stays raw JSON so the file still reads after a layout-schema move, and the workspace
validates it against `LAYOUT_VERSION` = 1 on apply, falling back to the default layout
when the version doesn't match.

Persistence is debounced. `save_layout_soon` waits out `SAVE_DEBOUNCE` = 500 ms of quiet,
then `persist` writes `to_value(dock.dump())` into `LookState::layout`, along with the
window frame, the last track, and the queue, which are written to their own files. With
several windows open the last writer wins.

## The panel config model

A panel is anything implementing the `Panel` trait (`rox-dock/src/panel.rs`). Its
identity is `panel_name() -> &'static str`, an immutable string; the `PanelRegistry`
maps that name to a builder, so the whole system identifies panels by string, never a
type or id enum. The trait also declares the tab title, min/max size, lock and close
policy, and `dump`, which produces the panel's `PanelState`.

Per-view config is per panel. Each panel owns a config struct that serializes into its
`PanelInfo::Panel` blob. The shared frame knobs are in `PanelChrome`
(`crates/rox-panel-api/src/panel.rs`), flattened into every config with `#[serde(flatten)]`:

```rust
pub struct PanelChrome {
    pub title: Option<String>,   // the rename shown as tab and title
    pub theme: PanelTheme,        // palette and frame override
    pub locked: bool,             // pin against drag and rearrange
    pub anchor: bool,             // turn the body into a window-move handle
    pub max_width: Option<f32>,   // dock size caps, px
    pub max_height: Option<f32>,
    pub min_width: Option<f32>,
    pub min_height: Option<f32>,
    pub owner: String,            // plugin:<id> for a panel from a plugin's entry
}
```

A cap sizes the panel's own content. A tab group takes the most permissive cap of its
tabs, so a capped panel tabbed with an uncapped one leaves the group free. With two or
more tabs the strip draws above the content, and a capped group adds the strip's height
to its cap (`TabPanel::max_size`, which measures the strip at paint). Otherwise two capped
panels in one group would give the strip all of the cap, with no seam drag able to open it.

Panel-specific fields go on the panel's own struct beside the flattened chrome, so a
spectrum's bands or a grid's tile size end up next to the rename and theme in one flat
JSON object. `dump` writes `to_value(config)` into the leaf node; restore reads it back
with `config_from_info`, which deserializes the blob and falls back to `Default` on any
mismatch, so a config from an older shape still opens.

A composable strip's `items` list (track info's pieces, for one) names each item. An item
whose catalog declares variants writes its bare name while it's on the default variant,
and `{ "item": ..., "variant": ... }` on any other, so a list saved before the item had
variants reads unchanged:

```json
"items": ["title", { "item": "artistscrobbles", "variant": "badge" }, "trackscrobbles"]
```

`SavedItem` and `serialize_items` (`crates/rox-panel-api/src/panel/arrange.rs`) do the
reshaping for any panel whose item enum implements `ArrangeItem`. An unknown item or
variant name fails the decode, which puts the panel back on its default config.

Spacers and dividers offer the same choices in every strip that arranges pieces: the
transport strips, Track Info, Status, the window controls, Custom Controls, and the
library and playlist headings. A spacer carries a `GapLength`: `stretch` (the default,
sharing the row's free width with every other stretching piece), or a fixed `small`,
`medium` or `large` run of 12, 24 or 48 px. A divider carries a `DividerStyle`: a hairline
across any of those four lengths, or `bar`, a short upright rule as tall as the text
beside it. Both live in `arrange.rs` with the shared catalog entries (`spacer_spec!`,
`divider_spec!`) and the one drawing path (`panel::spacer`, `panel::divider`), so a
panel adds them by naming its own enum variant:

```json
"items": ["elapsed", "strip", { "item": "spacer", "variant": "small" }, "ending",
          "divider", { "item": "divider", "variant": "bar" }, "duration"]
```

Custom Controls saves its well as button ids with furniture between them, and the
furniture takes the same bare-or-rich shape: `[3, "spacer", { "item": "divider",
"variant": "bar" }, 7]`.

A button's `action` is a command id, and a command that takes an argument carries it after
a colon: `switch_layout:Cinema`. No command id holds a colon, so every stored action reads
as it did. Canvas items and the keymap file use the same form (`keymap::split`,
`keymap::with_arg`), and a command runs only with exactly the argument it takes. The
button editor and the canvas inspector show a layout picker under a command that takes a
layout, and a view picker under `show_view:<name>`, which takes a Navigation's view (see
Navigation). The `app.layout` state reads the button's own argument: `active` while that layout
shows, `inactive` while it doesn't, and `missing` when the look has no layout by that
name, which also sets the button's tip to say so. The shipped Default carries one such
button, Cinema, left of the window controls in both Default and Cinema:

```json
{ "id": 1, "action": "switch_layout:Cinema", "state": "app.layout",
  "cases": [{ "when": "inactive", "icon": "icons/monitor-play.svg", "color": "text", "tip": "" },
            { "when": "active", "icon": "icons/monitor-play.svg", "color": "accent", "tip": "" },
            { "when": "missing", "icon": "icons/triangle-alert.svg", "color": "text_faint", "tip": "" }] }
```

A key binds to a layout the same way, by hand in the keymap file:
`"switch_layout:Cinema": ["ctrl-alt-c"]`, and to a view as `"show_view:Lyrics": ["ctrl-alt-l"]`. The Keymap page lists only the commands that take
no argument, so it neither shows nor checks clashes for these, and its Reset All clears
them with the rest.

Text fields copy on Ctrl+Insert and paste on Shift+Insert beside Ctrl+C and Ctrl+V, on
Windows and Linux (`keymap::clipboard_keys`, in the fixed layer under the commands). They
bind in `Input`, the read-only `TextView` and the console's `Console`, so a command never
sees them. A Mac keyboard has no Insert key, so macOS binds none.

A panel that sorts implements `Ordered` (`crates/rox-panel-api/src/order.rs`) and owns an
`OrderControl`. Its config holds an `Order`, written when it isn't base order, and
`sort_button`, written when it's off. The button is in the tab strip beside the search
box when the strip carries the panel, as a tab or as an arrangement's strip lead
(Arrangements, below), and in the panel's own header row otherwise. With
the button off, the keymap command opens the list at the panel's top right corner. The
customize window's Behavior page has the same list in its Sorting section
(`order::section`). One control serves both places, and its list opens in the one it was opened
from.

The list has a label over each block: Group By over the row of groupings, which the
library table has, and over the orders Sort Groups By while the table shows groups, Sort
Tracks By while it shows none, and Sort By in a panel with no groupings. A row is an
order's name and, on the order in use, its arrow. Beside the list a preview shows the
first things of the library under the row the pointer or the keyboard is on
(`Units::head`, or `head_rows` for tracks), each with its name and its value under the
order's keys. A rating there draws the way the panels draw one (`rating_ui::shown`,
through `order::PreviewValue`): stars in the stars style, half stars in the half stars
style and the number in the numeric one. Both star styles round up, to the fewest stars
or half stars that cover the rating (`rating::stars`, `rating::halves`), so 0.5 shows as
one whole star and 9.1 as five. The preview reads that one order when the cursor reaches
the row, and it has as many lines as the list is tall. A window narrower than the list
and the preview together gets the list alone. The entry at the foot of a panel's list
opens the customize window on the Behavior page, scrolled to the Sorting section
(`panel_settings::open_section`). The list on that page has no such entry.

While the panel is off its base order, the foot also has Reset Order, above Sorting
Settings where the list has that entry. An order by hand, a sort by likeness and base
order run the other way all count as off it. Reset Order takes the panel back to base
order ascending, or for a filter column to its name order. It is the last row of the
orders for the keyboard, so Down reaches it before the settings entry. A list that keeps
its place as listed has no reset, since its first row, As Listed, is the base
(`Picker::resetting`).

The button is in two halves. The arrow turns the order round, the way Left and Right do
in the open list, and the label with its caret opens the list. Each half has its own
hover and tooltip. An order by hand and a place as listed run one way, so their button
stays whole and only opens the list. On a sort by likeness the arrow turns that sort
(`Ordered::turn_outside`), as its column header does. On its base order, either way
round, the button is the arrow and the caret with no label, unless a saved order of the
same sorts gives it a name (`names_order`). A filter column's base is its name order.

`order::key_label` and `order::group_label` name the keys and the groupings. The album
artist is "Album Artist" wherever it's the one meant: an album's orders, an artist grid
of album artists, and the grouping that gathers by it. "Artist" alone is a track's own,
which a list of tracks offers after Album Artist and a grid of track artists sorts by.

Track Number is a choice of every list of tracks, after Album. Its one key, `TrackNo`,
compares the disc and then the track number, and a track with no number goes last
whichever way it runs (`Projection::level`). The preview shows the number, with the disc
before it from the second disc on, so a one-disc album reads as plain numbers. The
library table's "#" header sorts by the same key. A jump rail marks nothing under it,
since numbers that start again on every album name no place in a list. In the source
browser it is the wire's `track_number`: a place that declares it is asked for it, and
elsewhere rox sorts by it wherever a loaded track has a number. A place's order offers
it once either way (`ordering::offer`). A remembered `{"own": "track_number"}` level
reads as the wire's key (`ordering::Level`).

The library table keeps an order per kind in `orders` and sorts the one its list shows:
the groups' order under headings, the tracks' with the headings off. The headings gather
by `group_by` unless `headers` is `off`. A click on a column header writes the groups'
order when the groups have a value under the column's key, and the tracks' order
otherwise, which under headings sorts each group's own tracks (`columns::click_target`).
A config that holds `sort_key` and `sort_desc` is read by `fold_sorting`: a column that
keeps each group whole becomes that kind's order, and any other column becomes the
tracks' order with the headings off.

The History panel keeps one order, of tracks, for its never-played list. Recent and Most
Played are each defined by an order of their own, so the button, the keymap command, the
panel menu's switch and the Sorting section show in the Never Played view only. The read
runs off the UI thread (`Ask::read`, `crates/rox-panels/src/history/rows.rs`):
`listens::never_played` takes the ids of the local tracks with no listen from SQLite,
sorts their rows in the projection by the order (`Projection::first_rows`), and reads the
first 500 back as the list's rows. A config that names one of the eight fixed sorts under
`never_sort`, with `never_desc` for its direction, reads as the order that sort gave
(`named_order`, `crates/rox-panels/src/history.rs`). Every never-played track is the same
under Last played and under Plays, so the control leaves both out of its list
(`OrderControl::leaving_out`). The read hands back the row of every never-played track
with the projection generation it read (`Unheard::rows`, `order::Among`), and the list's
preview sorts those rows in place of the whole library (`OrderControl::read_among`). Rows
of a generation the library has replaced give an empty preview until the next read lands.

A Filter panel keeps an order for each kind of column in `orders`, keyed by the column's
kind, so a column taken out and put back has the order it had
(`crates/rox-panels/src/filter.rs`). The Artist, Album Artist, Album, Genre, Year and
Composer columns have one, and Source and Comment list by name. Each of those columns has
a button in its head with its own `OrderControl` (`order::column_button`), whose list
holds the kind's orders and saved orders and has no foot. Artist and Album Artist offer
the Artists orders, Album the Albums orders, Genre, Year and Composer their own. A column
on its name order writes nothing and reads no units. The Album column's name order is by
album name, where the Albums base order goes by album artist. A config with no `orders`
loads every column on its name order. Any other order runs after the counts, off the UI
thread: each value takes the place of the first unit of its name in the canonical units of
the column's cut, sorted by the order (`order_columns`, with `Units::sort_by`). The cuts
are `TrackArtist`, `Artist`, `Album`, `GenreTerm`, `Year` and `Composer`, so the values
and the units are named alike. A value with no unit goes last. An album name some artists
share takes the place of its first album. A column counts the tracks the search and the
columns before it leave, and a unit counts the whole library, so an order led by Tracks
goes by the column's own counts and the units break ties. While an order leads with a
figure, anything but a name or Tracks, each value shows its first unit's figure under the
leading key in place of its count (`Units::sort_by_figure`, `Units::figure`), drawn as the
order list's preview draws a value, with "-" for unrated and "?" for nothing. The count
still decides what a click filters. The button names the order when
the columns are at least 170 pixels wide on average, and shows only its arrow below that
(`NAMED_ORDER_W`) or while the column is on its name order, as every button does on
its base.

The folder tree keeps one order, of tracks, for the songs inside its folders, and its
folders stay in name order (`crates/rox-panels/src/folder_tree.rs`). Its button sits
with the search box, in the tab strip or the panel's own header row the way a grid's
does, and the panel menu's Sort Button switch hides it. Each count sorts every
folder's songs (`sorted_songs`): the order's sorts on the projection
(`Projection::sort_levels`), then album artist, album, disc and track number with an
unnumbered track last on its disc, then the file name. A cue image's tracks gather under
the image at its first track's place, in their own order, and the rows the tree draws
and the order a folder plays in come from the one sorted list. File Name reads the
projection's `file_name` column through a place among the folded, number-aware names
that is built the first time something sorts by it (`Projection::file_name_ranks`). A
tree opens by File Name ascending: a new one, and any config that holds no `order`, which
covers the shipped workspaces and every 1.x layout whatever its `song_order` says. The
config always writes `order`, base order as `[]`, so a tree put on base order keeps it.
A layout a v2 build saved before `order` was always written, with the tree on base
order, holds no `order` either, and opens by File Name. An order led by plays or a listen sorts again when
the plays are read again (`LibraryEvent::PlaysReloaded`). The sort list's preview reads
one open folder's songs (`OrderControl::read_among` with `Among::shown` set to
`folder_head`): the cursor's folder, then the playing track's, then the first open folder
with songs, or the whole library when none has any. `folder_head` sorts through
`sorted_songs` and names each song or cue image once by its file name. The tree reads it
again when the cursor, the playing track or its rows change.

The source browser keeps an order for each place it lists, a node's listing or a search
in one view, under `orders` in its config: the source, the node or the search text, the
view, and the order's levels as the plugin wire spells them
(`crates/rox-panels/src/source_browser/ordering.rs`). It remembers the last 24 places
sorted, the oldest going first, and As Listed forgets a place. An entry this build can't
read is dropped alone. The entries name what was browsed and searched for, so they stay on
the machine. A saved workspace and the look kept to restore hold them, and switching away
and back finds them. Every file an export writes leaves them out: a workspace export, with
or without pictures and from a saved or a shipped workspace, drops them from each layout
and panel preset it holds, and an object export drops them from the item
(`scrub_dump_places` in `crates/rox-core/src/settings/bundle.rs`, called from
`workspaces::export_to` and `roxo::scrub`). A saved workspace that holds none is still
copied out as it is. A panel preset never holds them, since `panel_presets::save_to` drops
them. A workspace file copied by hand out of the data folder does carry them. The button
sits in the panel's header row before the Library toggle, with its own `OrderControl`
opened through `order::place_button`, which has no
foot and no preview. Its list comes from `order::Offer`: As Listed first, the service's
own order, then the track choices whose every key the place can be sorted by, then the
place's fields under a Fields label, then the saved orders of tracks whose every key it
can be sorted by. A key counts where the place's first page offers it or where rox holds
a value for it on a loaded row: the tags for any track, and plays, last played and date
added for a track the library has a row of (`Library::heard_for`). A field's heading and
the field's row in the list are one state. A heading click sorts by that field alone,
counts, percents and dates largest first, and a click on the heading in use goes back to
As Listed. Home, the root with Show Home on, and the library's own pages keep no order and
show no button, and their headings sort what's loaded as before. Apply to All doesn't
reach the panel, since `orders::reordered` doesn't name it.

A place with a remembered order is asked for with it. The services send the levels the
place's first page said it takes (`plugins::sorting`), and the page says which levels the
service applied. rox sorts the rest itself. With nothing applied it sorts the whole of
each section, reading on up to `SORT_CAP` rows with the capped note, as a heading sort
always has. With some levels applied it sorts only within runs of rows that tie under
those levels, so rows the service put apart stay apart, and a run cut off at the end of
what's loaded is sorted again as more of it lands (`ordering::finished`). A row with
nothing under a level goes last whichever way the level runs. After a restart rox
doesn't know what a place takes, so its first page comes back unsorted: the panel holds
it, asks again with the order and shows the second answer, or the held page with the
failure if the second ask fails (`Listing::short`). A later page that says it applied
other levels than the first page did lists the place again from the top. A second drift
on the same place sorts the whole place in rox from then on.

A node played without opening it plays in the order it would open in, when the panel
remembers one for the node's place. That covers Play, Play Next and Add to Queue on a
node's row, where the place is the node in its default view, and the same three on the
open place while it has pages left to read, where the place keeps the view it shows.
`plugins::node_sorted` reads the node the way the panel asks for it: the first page as
listed where rox doesn't know yet what the place takes, the node again from the top when
the answer applied fewer levels than the place takes, the node again once on a drift, and
the whole order sorted in rox on a second drift. It reads on to `SORT_CAP` tracks, or to
`SORT_CAP` rows where rox sorts the whole order, which is as far as the panel reads before
it shows the place. The panel finishes the levels the service didn't apply
(`tracks_in_order`, through `ordering::finished`) and plays the first `SORT_CAP` tracks.
For a longer node sorted whole in rox, that's the first rows the panel shows once it has
read to its cap. A node with no remembered order plays as listed (`plugins::node_tracks`
sends no order), and so does a radio started from a node.

Under a kind's own orders the list has the saved orders of that kind, under a Saved
Orders label. A saved order is a name, a kind and either a list of sorts or, for an order
by hand, a list of names, kept in `saved_orders` in settings.json
(`rox_core::settings::orders`). Picking one made of sorts copies them into the panel's
config, which holds no name. The button shows a saved order's name while the
panel's order runs the same sorts (`orders::name_of`), and the order's keys otherwise.
Picking the saved row in use takes the order again as it was saved, with no turn. The
arrow of the order in use is on the saved row while the panel runs a saved order's sorts,
and on the kind's own row of those keys otherwise. Tab
moves the keyboard to the block under the one it's in and Shift+Tab to the block above.
While the keyboard is off the rows of orders the preview is of the order in use. The
preview shows where the window is at least as wide as the list drew and the preview
together.

An order by hand puts artists in a sequence of the user's own. It is a saved order of the
Artists kind (`orders::hand_ordered`) whose `by_hand` is the artists' names in that
sequence. An artist grid on one holds the order's name in `by_hand` in its config, beside
a base `order`, and reads the names from settings each time it builds its tiles
(`Units::sort_by_hand`). The artists the names place come first, in the names' sequence,
and every other artist follows in name order. Names compare folded, so case and accents
don't count. A grid whose order by hand isn't saved shows name order and writes no
`by_hand` again. `orders::SavedChanged` is the global every grid on an order by hand
watches, so a change made in one grid or in settings shows in the others.

In a grid on an order by hand a drag that starts on a tile moves that artist
(`ArtistGridPanel::place`). Dropped on a placed tile it goes in front of it, and dropped on
an unplaced tile or on the grid's empty area it goes after the last placed one. When that
place is out of view the grid goes to it the way it goes to the playing artist
(`show_dropped`, `GridCore::glide_to_cell`), so the tile stays in sight. Taking a tile
out through its menu leaves the view where it is. A drag that starts between tiles
scrolls the grid. A dragged tile held near an edge the grid
scrolls along scrolls it toward that edge (`EdgeScroll`,
`crates/rox-panel-kit/src/edge_scroll.rs`). The scroll starts 56 pixels in from the edge,
or a third of the way in a list shorter than 168 pixels, and quickens with the square of
the depth to 1,800 pixels a second at the edge. `on_drag_move` aims it from where the
pointer is, with no speed outside the list, and the panel's render steps it once a frame
while it has a speed and the drag is held. A placed tile shows its number, and its menu
has an entry that takes it out of the order. The grid has no jump rail while it's on
one. The grid's list has a By Hand row under the kind's own orders while no order by hand
is saved: picking it saves an empty one (`orders::save_by_hand`) and puts the grid on it.
A saved one is a row under Saved Orders, marked with the move icon when it's in use, and
the button shows its name beside that icon. It runs one way, so Left and Right do nothing
on its row. The preview of its row is the names it places and then the artists after
them (`order::preview_by_hand`). Only the artist grid offers these rows
(`OrderControl::offering_by_hand`).

Settings > Library has the Saved Orders section
(`crates/rox/src/settings/window/saved_orders.rs`): the saved orders, and a builder that
holds a kind, that kind's keys in turn with a direction on each, the first rows of the
library under those keys, and a name. The keys are edited in the arrange editor under its
own captions (`arrange_editor_captioned`, with `order::sort_entries` for the chips). The
plus on an unused key puts it last, since the sequence of the keys is the order. Start
From loads one of the kind's own orders.
Save stores the order and empties the builder for a new one of the same kind. A saved
order's pencil loads it into the builder, where Save writes it back under the name in the
box and Done leaves it as it was. Its delete button asks first (`Pending::DeleteOrder`),
and Enter in that confirm is Cancel.

A new Artists order is built By Fields or By Hand. By Hand saves a name with no artists
in it. The builder on a saved order by hand lists its names in sequence, each with a
remove button and a tag when no artist in the library has that name. Dragging a name onto
another moves it there, and a name held near the top or the bottom of the list scrolls it
as a tile scrolls the grid. Those changes are written as they're made
(`orders::edit_by_hand`), and Save is for the order's name. Saving it under a new name
renames it in the open grids and in the live look's saved layouts and working copies
(`workspace::rename_by_hand`). Other saved workspaces keep the old name.

Apply to All writes the builder's order into every panel that keeps an order for the
builder's kind (`workspace::order_all`). The open panels in every window take it through
`order::set_all`, which reaches each panel that called `order::enlist` when it was built.
The panels in the live look's saved layouts take it in their saved dumps and in the
working copies the look holds (`rox_panels::orders::reordered`, which reads and writes a
saved config the way the panel does). No working copy is made. A grid keeps an order for
its own kind. A History panel keeps one for tracks and takes it whichever of its lists
is on show. A table keeps one for every kind in `orders`, so every table takes the
order, whatever its list shows (`Ordered::keep_order`). A Filter panel takes it for
each of its columns of the kind and counts once, however many it has. It holds no one
order, so it comes within reach through `order::enlist_holding` and the `Holding` trait.
A table sorted by likeness to a track goes back to its groups only when the order
written is for the kind it's showing. An artist grid on an order by hand goes onto the
order written. The confirm gives two counts from `workspace::order_reach`: the open
panels, and the panels in layouts no window is on, read from a layout's working copy
where it has one. With both at zero the button is inert and its tooltip says why. Other
saved workspaces are not written. Apply to All isn't offered for an order by hand.

The album, artist and genre grids and the art view can show a jump rail along the wall's
edge (`panel::letter_rail`, behind each panel's `letters` setting). Its marks come from
`Units::marks` (`crates/rox-library/src/order/marks.rs`), which reads the key the order
leads with over the tiles' units as the tiles run and gives each mark with its first
tile. A name is marked by the initial of its sort name. A nameless tile is under "#" when
it comes first and under the letter before it anywhere else. A release date is marked by
year, and by decade once the tiles hold more than 30 years. A date added or last played
is marked by year in local time (`rox_core::fmt::year_month`). Tiles within two years are
marked by month, each year's first month under the year, so the rail reads 2024, 11, 10,
2023, 12. A rating is marked by whole stars, counted as the stars style shows them. Tiles
with no date come last under "?" and unrated ones under "-". An order led by plays, a
count or a length has no rail, and neither has an order by hand. `grid_core::rail` turns
the marks into the rail's labels.
The rail drops no mark that doesn't fit: it wraps onto further lines, or scrolls on one
line in its compact form. The library table has no rail.

A smart playlist's definition holds an `Order` (`SmartDef::sort`,
`crates/rox-library/src/playlists.rs`), and its matched tracks run in it. The editor
(`crates/rox/src/smart_playlist.rs`) builds the order in the arrange editor the Saved
Orders builder uses, from the Tracks keys, the genre and any other key the order has
(`sort_keys`). Start From loads one of the Tracks choices or a saved Tracks order, and
its first entry empties the order, which leaves the library's own. A matched row shows
the track's values under the order's keys, as many of them as the window has room for
(`values_shown`), a rating drawn as the list's preview draws one. `stored_sort` writes
no order as `null`, one sort as the pair
`["Rating", true]` and several as a list of sorts. It reads all three and refuses a key
it doesn't know, so `Stored::of` takes such a definition for one from a newer rox, and
the editor shows its rules and saves only its name. No panel keeps an order for a smart
playlist: the Playlists panel lists its tracks in the definition's order, backwards when
the playlist is reversed, and queueing reads the same order.

The Sorting section of a panel's Behavior page has a Saved Orders button on its header
row, which opens Settings > Library at that section (`panel_settings::open_app_section`),
and a line saying what Apply to All writes.

The Greeting panel (`crates/rox-panels/src/greeting.rs`, registry name `greeting`, under
Widgets) draws a line that follows the time of day, and under it an optional line of library
totals. The hour comes from this computer's clock (`rox_core::fmt::local_hour`) and is read
again every minute. The config holds the hour each of the four greetings starts at, and
`GreetingConfig::period_at` picks the one whose start the hour passed most recently, wrapping
at midnight, so the four starts need no order. Two greetings set to one hour leave the earlier
one out. The totals count the projection the way the Status panel does: browsable rows only,
an album by album artist and title, an artist by album artist. Total time reads in whole hours
from an hour up and in minutes below. The count runs off the UI thread on every library update.

```json
{ "show_totals": true, "align": "left", "text_size": 28.0,
  "morning_from": 5, "afternoon_from": 12, "evening_from": 17, "night_from": 22 }
```

The stats widget has two layouts. `compact`, the default, is the icon and the count on one
line. `cards` draws each stat in `cards` as a card in a row that wraps: the value large, its
label small, and an icon beside the label while `card_icons` is on. The cards are Plays, Top
Artist and Top Album, all over the widget's range, and Plays carries the change chip when Show
the Change is on. The top artist and album come from `listens::rollup` with a limit of one, read
through `LibraryRead` only while a card shows them. `layout`, `cards` and `card_icons` are
written only off their defaults, so a widget saved before the cards existed loads compact and
saves the same bytes:

```json
{ "range": "week", "show_count": true, "show_change": true, "open_on_click": true,
  "layout": "cards", "cards": ["plays", "top_album"], "card_icons": false }
```

`PanelTheme` (`crates/rox-design/src/palette.rs`) is the per-panel look override: a
`colors` map of role name to `#rrggbb`, plus optional `surface_opacity`, `margin`,
`padding`, `rounding`, `border`, `font`, `font_scale` and `letter_case`. Empty means
inherit the app palette, so a panel only stores what it overrides.

`letter_case` is `as_written` or `upper`, shown as Letter Case in the Font section of a
panel's Appearance page. `panel::themed` sets it on the panel's frame as gpui's
`TextStyle::text_case` (`patches/gpui/g5-text-case.patch`, [ADR
43](../02-architecture/decisions/43-adr-default-font.md)). Unset leaves the text style
alone, so the children of a Group, Drawer or Navigation take the arrangement's case and a
child's own setting wins. Every text element applies the case when it lays out, before
measuring and shaping, and maps offsets back to the string as written, so link ranges and
selections still fit. Text shaped straight through the text system keeps its case, which
leaves what's typed in an input as typed. rox's own direct shaping, a canvas text item and
the Navigation strip's width measure, applies `window.text_style().text_case` itself.
A tooltip lays out outside the panel and keeps its case. `Upper` is Unicode's full
mapping: `ß` draws as `SS`, and digits and scripts without case don't change.

A theme saved before `letter_case` existed loads and saves the same bytes, since the field
is written only when set:

```json
{ "font": "Noto Sans", "font_scale": 1.25, "letter_case": "upper" }
```

## Frame rate limits and High DPI

Settings > Appearance > Visuals holds three core settings (`rox-core/src/settings.rs`, read
through `settings/visuals.rs`). Maximum Frame Rate is `limit_frame_rate` and `max_fps`, off
by default, 10 to 240 when on. Lower in the Background is `lower_in_background` and
`background_fps`, off by default with a rate of 15, in force while no rox window is active.
High DPI is `high_dpi`, off by default. A settings file from before them loads with the
defaults, and all five go over the socket.

They cover Milkdrop in a panel and as the backdrop, renderers in all three hosts (the
Renderer panel, a canvas render target and the backdrop renderer), the Shader panel, a
panel's shader backdrop, the screen shader, and the spectrum, oscilloscope, spectrogram and
VU panels. Interface motion stays uncapped: fades, eases, the art backdrop and the
waveform's playhead.

Each covered panel has its own Maximum Frame Rate, `max_fps` in its config, written only
when set. Milkdrop keeps its `fps` key and its 60 default under the new name. A canvas
render target stores `max_fps` on its `Content::Target` and the backdrop renderer on
`BackdropRendererConfig`. The panel shader backdrop and the screen shader have no row of
their own and follow the application's limits. A panel's limit can sit above the
application's and is kept. `visuals::lowest` takes the lowest of the panel's limit, the
application's and, while rox is in the background, the background rate, and says which one
holds. On a tie the panel's holds, then the application's.

`pace::Pace` (`rox-panel-api/src/pace.rs`) stands in for `request_animation_frame` and
`cx.notify()`. With no limit it makes exactly that call and nothing more. Under a limit a
request inside the current frame's slot becomes one timer that notifies the view when the
slot comes, so the frame a visual settles on is never dropped. Each slot follows the last by
one frame length, so a late timer doesn't drift the rate down. Milkdrop's engine takes the
rate itself through `Command::SetFps`, and its paint paces only under an application limit.
A renderer is told the rate (`max_fps` on the wire), and rox takes its newest frame no more
often than the limit as well.

`rox-panel-api/src/windows.rs` `follow_foreground` watches every window's `Root` for
activation. A change waits 150 ms before it reads whether any rox window is active, so
moving between two rox windows doesn't count as leaving rox.

The limit shows in four places. A Maximum Frame Rate row has a note under it while the
application's limit is lower or the background rate would cut in. A frame rate chip adds a
third line naming the limit that holds. The menubar shows a gauge icon with the background
rate in its tooltip while that rate holds and a covered visual drew in the last two
seconds. The Visuals section ends with what's in force.

With High DPI off, a display past 1x has Milkdrop and renderers draw at one pixel per
logical pixel, times their render scale. `visuals::density` gives the pixels per logical
pixel and every one of those hosts reads it where it read `window.scale_factor()`. A canvas
target's `Key` carries the density, so turning the switch starts a follow-size session
again at a ceiling to match, the way a render scale change does. A fixed-size target isn't
affected. Placement on screen stays in logical pixels and the pointer goes as a fraction of
the box, so neither moves. Shaders always draw at full resolution: gpui runs the last pass
of a user shader chain at the window's device resolution. A Render Scale row has a note
under it while the picture draws below the display's resolution.

## Customize windows

Settings split by scope. The app settings window edits the app-wide state, which is
itself split across files by what each one is for
([ADR 20](../02-architecture/decisions/20-adr-settings-split.md)): preferences and
library folders in `settings.json`, the look in `workspace.json`, window shapes in
`windows.json`, playback state in `session.json`, connections in `accounts.json`, and
global panel presets in `presets.json`.

A per-panel customize window edits that one panel's config: `panel_settings::open`
(`crates/rox/src/panel_settings.rs`) opens an OS window keyed to the panel's entity id,
reusing the existing one if already open, sized around 640x480. It shows the panel's own
pages (from `PanelSettings::pages`) then a shared Appearance page editing the chrome's
palette and frame override. Edits apply live to the
panel and are written into its next layout dump.

The window redraws for its panel's changes at most ten times a second, and at once for a
quarter second after a press, drag or key in it (`Follow`). An animated panel notifies
itself with every frame, and gpui redraws any window whose frame read a changed entity,
so a settings window open on a renderer is otherwise laid out again sixty times a second.
That measured 40% of a core against 15% in a debug build, and it holds the UI thread back
for the panel's own window. The window drops the panel from what its frame read
(`App::forget_read`, `patches/gpui/h1-forgotten-reads.patch`) and follows it through an
observer.

The sidebar opens with the Presets row (see [Panel presets](#panel-presets)) and a
search box. A query runs against every page's setting labels, descriptions, and keywords
at once and lists the pages with hits under their own headings. Picking a page clears
the search, the way the app settings window's does.

## Pop-out and entity sharing

A panel pops out into its own OS window without duplicating any state. `pop_out`
(`crates/rox-panel-api/src/panel.rs`) detaches the panel from its tab group, then
`pop_out_view` opens a new window, around 900x600, hosting a `PopoutHost`:

```rust
struct PopoutHost {
    panel_view: Arc<dyn PanelView>,  // the same entity, type-erased
    state: AppState,                  // the shared player, library, selection
    backdrop: WindowBackdrop,
    context_menu: Option<...>,
    focus: FocusHandle,
    _backdrop_changed: Subscription,
}
```

The panel is the same gpui entity, moved into the new window's host, so its views point
at the same underlying state as the main window. `AppState` is a bundle of shared
entities (player, library, selection), cloned by handle, so playback, library, and
selection stay shared with no cross-window messaging. The host tracks focus under the
`"Workspace"` key context so the playback keybindings dispatch in the popout the same as
the main window, and it observes the now-playing art so its backdrop redraws on a new
bake (a popped-out window pumps its own frames).

Coming back is symmetric. The host's context menu offers Dock Back, which re-adds the
panel to the last live tab host and removes the window; the dock's middle-drag-out hook
sends a panel dragged out of the window straight into `pop_out_view`.

## Sending a panel to another program

A panel can be shown in another program on the same computer, such as OBS or Resolume, with a transparent background. On Windows it goes out through Spout as a sender of its own, and on macOS through Syphon as a server of its own. On Linux there's no backend yet, and the Sending section doesn't appear in a panel's settings.

The panel's Behavior page has the switch, the sender name, the size in pixels and a scale. The size starts at the panel's own size in rox when sending is first switched on. The scale runs from 100 to 400 percent and draws everything in the panel larger inside the same picture, as a display with more scale would, so a 1920 by 1080 picture of lyrics isn't tiny. A change to the panel's settings reaches the sent picture without a blank frame: the rebuilt instance draws unseen for a moment, then replaces the old one.

Sending starts when the switch goes on and again each time rox starts. It stops when the panel closes or its workspace is replaced. A small cast mark beside the panel's tab name says whether it's starting, sending or stopped, and the settings show the name the sender went out under. When another program already sends under that name, Spout's own rule applies and rox sends as `name_1`, `name_2` and so on. Syphon tells servers apart by their program as well as their name, so on macOS rox sends under the name as given.

### Where the switch lives

The switch and its settings are kept in `send.json` in rox's data folder, never in a workspace, a layout or a preset. The panel carries only a random key, `send` in its config, that points there. The key is made when sending is first switched on, and a duplicated panel gets none. Every way a panel's config leaves the computer drops it: workspace export, sharing through Add-ons, layout export and import, saving a panel preset, and workspace import, so a workspace from somewhere else can never start sending.

### The second instance

The sent picture is a second instance of the panel, built in a window that's never shown, with every surface's opacity at zero. Cover art and a panel's own shader surface still draw. The window draws on a timer of its own while it's hidden, so the picture keeps coming while rox is minimised or covered and while the panel's tab isn't the one showing. It follows Maximum Frame Rate and the panel's own limit, and ignores Lower in the Background. It never shows in rox's window lists, the Composition window, toasts or window switching, and it doesn't count toward quitting on the last window.

On both systems the frame goes out on the GPU. On macOS the window draws each finished frame into the surface Syphon's clients read, in one pass that also turns it bottom row first and makes its alpha straight, so no pixel passes through the CPU and the cost doesn't follow the picture's size. What sending costs is the panel drawn a second time, in a window of its own. On an M1 Pro with rox's own window off screen, one spectrum panel sent at 60 frames a second took between 22% and 38% of a core over eight runs at 640 by 360, 1280 by 720 and 1920 by 1080, with no trend by size and none by whether a client was reading. About 10 points of that was the spectrum's own analysis. With sending off the same rox took 4%.

A panel that's sent has to do nothing twice. `rox_panel_api::share::mirrored(cx.entity_id())` is true in the second instance, and anything that fetches, writes or reports checks it: lyrics don't search on their own, the cover takes the thumbnail and asks for no full-size art, and track info reads the scrobble counts the original fetched. A visual panel takes its frame rate from `rox_panel_api::share::fps` instead of `pace::fps`, so a sent panel ignores the background limit.

Only panels on the sendable list in `crates/rox/src/share/send.rs` can be sent: lyrics, cover art, track info, seek, status, playback, volume, spectrum, spectrogram, oscilloscope, VU meter, shader, greeting and the queue widget. Metadata and biography look things up, the waveform decodes the track itself, the canvas, the Renderer panel and Milkdrop start programs and sessions of their own, and the library and list panels hold selection and focus, so none of them can be sent.

### In OBS and elsewhere

On Windows the picture is premultiplied: each pixel's colour is already multiplied by its alpha. In OBS, add a Spout2 Capture source and set its Composite mode to Premultiplied Alpha. Its default, Opaque, drops the transparency. In another program, pick the setting that treats the input as premultiplied where it has one. A program that takes it as straight alpha shows the edges of text and soft shapes slightly darker than they should be.

On macOS the picture is straight alpha, which is how Syphon's clients read a server, and its rows run bottom first as Syphon's do. In OBS, add a Syphon Client source, pick rox's server and tick Allow Transparency. With that box clear, which is how it starts, OBS ignores the alpha.

## Library panels before their first rows

The panels that list the library (Library, Album Grid, Album Carousel, Artist Grid, Genre
Grid, Folder Tree) and Quick Play pick what to show without rows from one function,
`library_wait::face`. It reads `Library::phase` (see the library doc), whether the panel
has rows, and whether a search or filter narrows it:

- Loading, or scanning with nothing in the projection yet: a spinner and a line where
  the empty line sits. The line is "Loading the library", "Looking for music files"
  while the walk lists files, "Read 300 of 2,000 files" while it reads them, and
  "Stopping the scan" after Stop. The Library list shows it under its column headers.
- Loaded and idle with no tracks: the folder prompt. It's "Open a music folder" with no
  folder set and "The library is empty" when the set folders held nothing, and a click
  opens the folder picker.
- Tracks in the projection: rows, "No matches" under a search, and the panel's own empty
  line when none of the tracks are its to show.

Rows replace the spinner at a scan's first interim swap. `LibraryWait` steps the spinner
on a 60 ms timer rather than every frame, and only a drawn spinner books its next step, so
a hidden tab or a panel that has rows stops it within one step. Under Reduce Motion it
holds still and steps every 500 ms only to refresh the count.

Measured 2026-12-03, debug build, the Default layout without its Biography tab in a
headless sway at 1170x910, nothing playing, no compiler running. A first scan was held
before its first batch landed, which shows the spinner in three panels at once. Each row
is `debug.frames` over 3 s, then three 10 s CPU readings taken 150 s after the scan began:

| Build | Frames in 3 s | Main thread | Whole process |
|---|---|---|---|
| Before, "The library is empty" | 30 | 2.5% to 2.6% of a core | 64% to 74% |
| Spinner moving | 61 | 8.4% to 8.5% | 74% to 82% |
| Spinner, Reduce Motion on | 34 | 3.3% to 3.4% | 70% to 77% |

The 30 frames are the scan's own progress poll redrawing the window ten times a second.
Most of the process figure is off the main thread and the same in both builds. Once rows arrived the frames fell back to
30 while the scan ran on, and to none when it ended.

## Library columns that fill

The library list's columns have fixed widths, saved in `column_layout`. A column with
`"fill": true` also takes a share of the room the columns leave, in proportion to its own
width, so the list meets the panel's edge at any window size
(`columns::filled_widths`). Its saved `width` is the least it draws at, and the list
scrolls sideways only when the own widths don't fit. Dragging a filling column's edge moves
its own width by as much as it moved the drawn one. A header's menu turns it on and off as
Fill Width. A layout without `fill` draws as before.

```json
"column_layout": [
  { "key": "track", "width": 36.0 },
  { "key": "cover", "width": 44.0, "label": " " },
  { "key": "title", "width": 200.0, "fill": true },
  { "key": "album", "width": 160.0, "fill": true }
]
```

A `label` of a single space leaves a header blank, as the Rename dialog does.

A list with `"query_source": "selection"` shows the tracks of whatever another panel has
selected. With nothing selected it says so in the middle of the panel
(`library-selection-empty`) rather than drawing an empty list. Evergreen pairs one with the
album grid and one with the artist grid, so a tile's songs show beside it.

A group head draws the artist bright and a step larger and the album in the secondary ink
when the artist comes first across its lines, as every stock head has it. When the album
comes first, the two swap and the album leads (`group_head::album_leads`). Evergreen's
lists put the album on the first line and the artist and year under it.

An album's tile in the Album Grid and the Album Carousel, and its head in the library
list, wear its first track's art. The bucket of tracks with neither an album nor an album
artist keeps the placeholder, since its tracks share nothing, unless it holds a single
track (`RowView::wears_art`). The album heads in the queue, history and playlists go by
the album tag alone: a run of tracks with no album keeps the placeholder unless it's one
track long (`AlbumGroup::wears_art`).

## Selecting the playing item

The album grid, the artist grid and the library list each have Select Playing
(`"select_playing": true`), off by default, in the panel's menu and in its settings under
Tracking. On a track change it selects the playing track's album, artist or row and
scrolls to it, so a list following the selection shows what's playing. Follow Playing only
scrolls, and the two are separate switches. A panel's own render picks the new item
(`GridCore::pick_playing`, `LibraryPanel::select_playing`), so a view that isn't showing
picks nothing until it's shown and then catches up without a jump. A panel shown for the
first time picks the playing item the same way. A pick waits for the library to place the
playing track, and with nothing playing the selection stays as it is.

The user picks freely between track changes. A scroll, press or key in the panel drops a
pick still waiting, and when it came within the last 3 seconds (`grid_core::HANDS_ON`) a
track change selects without scrolling, so the view stays where the user put it. A pin's
click selects its own item and drops a waiting pick, so the pin's choice holds until the
next track change. The artist grid publishes the pick to the shared selection only and
leaves the query alone, as a pin does. When a Navigation shows a view whose list follows
the selection, the grid there picks the playing item first if one is waiting
(`restate_selection`), so the list never shows a stale pick in between. Evergreen turns it
on for Albums, Artists and Songs.

## The search panel's Quick Play mode

The search panel types into the shared query (ADR 15). With `"quick_play": true` it
doesn't: focusing its box raises Quick Play over the window, and any text already typed
is handed over as Quick Play's query and cleared from the box. The box stays empty while
the shared query changes elsewhere. The panel's menu turns it on and off as Opens Quick
Play, and the call goes up through `openers::quick_play`, which opens the prompt if it's
closed rather than toggling it. A config without the key writes none, so the box filters
as before.

## Workspaces

A layout is one arrangement of panels and their configs. A workspace is the wider
shareable unit: a `WorkspaceBundle` (`crates/rox-core/src/settings.rs`) holding a set of
named layout presets with their mini-player roles, the palette and appearance applied
over them, the signal and shader pools, and a table of the files the look carries.

```rust
pub struct WorkspaceBundle {
    pub version: u32,
    pub name: String,
    pub layouts: Vec<NamedLayout>,
    pub panel_presets: Vec<PanelPreset>,          // saved single panels
    pub primary_layout: Option<String>,
    pub mini_layout: Option<String>,
    pub palette_dark: BTreeMap<String, String>,  // role name -> #rrggbb
    pub palette_light: BTreeMap<String, String>,
    pub signals: Vec<Signal>,                     // the pool the looks route from
    pub shaders: Vec<NamedShader>,                // the shader pool
    pub assets: Vec<Asset>,                       // id, file, kind, sha256, bytes
    pub icons: BTreeMap<String, String>,          // built-in icon name -> svg asset id
    pub meta: WorkspaceMeta,                      // the card: author, description, ...
    pub post_shader: Option<PostShaderConfig>,
    pub backdrop_shader: Option<PostShaderConfig>,
    pub backdrop_renderer: Option<BackdropRendererConfig>, // a renderer as the backdrop
    pub appearance: AppearanceBundle,             // opacity, frame, fonts, rating style, ...
    pub requires: Vec<String>,                    // plugin ids the panels and the backdrop came from
}
```

`WORKSPACE_VERSION` = 2, independent of the dock `LAYOUT_VERSION` the dumps inside use,
so a reader can refuse a bundle from a newer format while the layouts still validate on
their own version. The bundle is pure look: applying it replaces the palettes, signals,
shaders, appearance, files, and both kinds of preset wholesale and leaves machine- and
account-bound state (library folders, Last.fm, window frames) untouched, so a bundle
travels between installs without dragging along another machine's setup.

A light and dark switch fades every window (`palette::set_mode`). Each window's art tint,
and the base palette a window with no tint draws, eases from where it visibly is to the new
theme, and the 16 ms palette pump projects the widget theme and refreshes every window
until they land. So every panel fades together, docked in the window or inside a canvas
grid, whether a cover tints it or not. The switch takes 350 ms, the app's one pace
(`tokens::EASE_SECS`), unless the look's `theme_ease` names another length in
milliseconds, held to 5000. A look that leaves it out writes nothing new:

```json
"appearance": { "keep_theme": true, "theme_ease": 600 }
```

The ground and the ink fade on two curves (`palette::Tint`). The ground, every surface and
tint role, eases the whole length with a smoothstep. The ink is every other role: the text
ladder, the gridline, the borders, the accent and its hover, the highlight and the text on
accent. It holds its old color while the ground moves toward it, then turns over in one
short span centred where the moving panel reads as well under the new body text as under
the old (`ink_turn`). The span is 120 ms (`INK_SPAN`), stretched to 6% of a slow switch so
the text doesn't flick against a ground that has barely moved (300 ms of a 5 s fade,
`INK_SLOW_SHARE`), and held to two fifths of a short one (`INK_SHARE`).
Easing both on one curve would walk dark text on a light ground and light text on a dark
one into each other: on the stock pair a title spends 94 ms of a 350 ms switch under 3:1
and 161 ms of a 600 ms one. With the turn it's 49 ms and 57 ms, every one of them inside
the turn. No continuous path keeps text off its ground all the way, since the ink's
luminance has to pass the ground's somewhere, so the turn is what keeps that moment to a
few frames. Body text goes from 116 to 69 ms under 3:1 at 350 ms and from 198 to 86 at
600 ms. Dim text gains least, 157 to 129 and 269 to 220, because both of its ends sit near
mid gray and a ground passing between them reads under 3:1 against either one. Song
theming holds each role's lightness, so a tinted pair, a gray cover's included, measures
within a millisecond of the stock one at both lengths. A run where the text stays on the
same side of its ground, a song's tint within one theme or a palette edit, keeps the one
curve. The stock baseline's light or dark pick
is read at the ink's pace, so it flips inside the turn, as do the status tones
(`tone_good` and the rest), which follow the panel at the ink's pace too.

Reduce Motion cuts the switch, and so does the one at launch, which lands before any window
is open. A second switch mid-fade turns every role from where it visibly is: the ground
eases back from its color of that frame, and an ink caught mid-turn carries straight on
over a new span rather than holding on the ground. A song or a palette edit eases a tint
over 350 ms and lands the base palette at once. Every step
of the fade re-renders every view in every window, cached ones included, which is the cost
to weigh against a long `theme_ease`. Measured 2026-11-27 in the release build in a
headless sway at 1920x1080, design mode off, nothing playing, `theme_ease` 600,
`debug.frames` over 1.5 s from 0.2 s before the switch, three switches each way, load under
6: the shipped Default look drew 38 or 39 frames across a switch at 8.4 to 9.2 ms each
(worst 12), where a switch that cut drew 2 at 9.2 to 10.1 ms. The Aero look, one canvas,
drew 57 or 58 at 4.8 to 5.3 ms (worst 9), against 31 at rest, its paced drift, and 56 to
58 at 1.7 to 2.5 ms when only its canvas items faded and the panels cut. Under Reduce Motion it drew 2 across a
switch and none at rest.

Song theming has two reaches, the look's `art_tint` (`palette::ArtTint`). `palette`, the
default and what a look that leaves it out reads, rehues every role toward the cover, the
accent and the text included. `surfaces` leans the surface and tint roles and the two
borders toward the cover, gives the accent family the cover's hue, and leaves the text
ladder as the look has it. Each leaning role is pulled toward the cover's hue in OKLab, 60% of the way
(`SURFACE_PULL`), to a chroma a surface can carry: at least 0.034 for a dark role and
0.022 for a light one (`SURFACE_CHROMA_DARK`, `SURFACE_CHROMA_LIGHT`), or the role's own
if it's higher. The pull scales with how coloured the cover is, from nothing at an OKLCH
chroma of 0.04 to full at 0.14 (`SURFACE_COVER_CHROMA`), so a grey or nearly grey cover
moves nothing. Because the pull is a straight line in OKLab rather than a turn of the hue,
a cover across the wheel from the look passes through grey on the way and lands on its own
hue at a lower chroma, instead of spinning the look's hue round. Under a red cover
Evergreen's dark panel goes from #0f1813 to #1c130f. Lightness never moves, so the
contrast ladder is the look's own.

The accent, `accent_hover`, `highlight` and `text_on_accent` take the cover's hue at the
look's lightness and chroma (`turn_accent`). A cover under an OKLCH chroma of 0.06
(`ACCENT_COVER_CHROMA`) reads as grey and leaves them as the look has them. The accent and
its hover then leave the look's lightness only as far as they must to hold 3:1 against the
panel and the raised surface (`ACCENT_ON_GROUND`, WCAG's floor for UI parts and large
text) and to keep `text_on_accent` at 4.5:1 on them (`INK_ON_ACCENT`). They take the
nearest lightness that holds both, in steps of 0.005, and the one that comes closest when
none does. The hover keeps the look's distance from the accent before it meets the same
floors, and white ink has no hue to take. Under Evergreen's dark palette a red cover's
accent is #f97a67 at 6.95:1 on the leaned panel and a blue one's #79a2ff at 7.29:1. In the
light palette they're #b35345 at 4.63:1 and #4f71c0 at 4.45:1. The accent eases with the
rest of the ink on a track change. The choice sits under Song Theming in Settings,
Appearance (Song Tint), in the Window menu as Surface and Accent Theming, and in the keymap
as `toggle_art_tint`:

```json
"appearance": { "art_theming": true, "art_tint": "surfaces" }
```

Saved workspaces are `.roxw` files under `workspaces/` in the data directory, which makes
the folder the collection: drop a shared file in and it's in the list, delete it and it's
gone. A `.roxw` is a zip holding `workspace.json`, the bundle, and one flat
`assets/<file>` per entry in the bundle's asset table. Other entries are ignored and
dropped on the next save. `rox_core::settings::roxw` reads the manifest alone, one asset,
or every file the table names, each held to the size and SHA-256 its entry states, and
writes an archive from a bundle and a folder of its files. The zip rules themselves
(names, case folds, entry counts, the unpacked-to-packed ratio) live in `rox-package`.
`workspaces::saved` names each entry off the filename and reads only the directory, so a
manifest is read when a workspace is applied rather than every time a menu draws.

The live look nests the same struct in `workspace.json`, and its files sit in
`<data>/assets/`, the asset store (`rox_core::settings::assets`). The store caches the
table the way the shader pool is cached, with a revision counter that moves on any table
change and when the pool watch sees one of the files change on disk. A file name with a
separator in it has no path in the store, which is what keeps a bundle's JSON from
naming a file outside the folder.

- Saving (`workspaces::store`) packs the live bundle with the files its table names out
  of the store. A file the store doesn't hold comes out of the archive already saved
  under that name, so a card edit on a workspace that isn't live keeps its files.
- Export copies the saved archive, so an exported workspace and a saved one are the same
  bytes. Past 4 MiB the export logs the size and still writes. Where rox can read a window
  back, Export first asks whether to add a screenshot (below), and with one the file is
  packed fresh instead of copied.
- Applying (`Workspace::apply_workspace`) stages the incoming files in
  `<data>/assets.incoming/` first: extracted from the archive, or written from the
  app's embedded copy for a shipped workspace. `assets::swap_in` then swaps the folder
  in whole and sets the table. A stage that fails stops the apply with a toast before
  anything is replaced. `workspaces::apply_look` writes the rest of the look after.
- Import (`workspaces::import_file`) takes a `.roxw` or a version 1 `.json` export,
  dedupes the name against the shipped and saved lists, and stores a fresh archive under
  it. A bundle carrying code nobody on this machine approved, or more than
  `roxw::WARN_BYTES` (256 MiB) unpacked, opens the apply confirm, whose card then shows
  the size. A heavy workspace still imports.

Every write of `workspace.json` goes through `Settings::update`, and before one replaces
the file `look_history` copies what's on disk into `<data>/workspace-history/`, named
`workspace-<YYYYMMDD-HHMMSS>.json` in UTC. The bytes are read on the saving thread
and written on a thread of their own, in order. A copy is skipped when the file doesn't
exist yet, when it matches the newest copy byte for byte, and when the newest is less than
`SPACING` (a minute) old, so a burst of edits keeps the file from before it. `KEEP` (five)
are kept and older ones deleted. A failed copy is logged and the save goes ahead. The
copies hold the whole file: every layout, the live dock and the appearance, but none of
the asset store's files. Workspace > Restore Earlier Layout lists them newest first and
is hidden while there are none. Restoring one (`Workspace::restore_kept_look`) reads it
the way the file watch reads an edited `workspace.json`, version check included, keeps
the current file as a copy regardless of the minute, writes the copy's look over the live
one and rebuilds the front window the way the watch does. A copy that doesn't read
leaves the look alone and says why in a toast.

A workspace's card can name screenshots in `meta.previews`, in the shape and under the
rules a plugin's use (`rox_package::preview`, and [the plugins
doc](10-plugins.md#screenshots)), each a file under `previews/` in the archive. A preview
is read into memory under the archive's limits and never extracted, and the asset table
doesn't list it. Import, an Add-ons Replace and a card edit carry the pictures over from
the file they came in; one that's missing or fails a rule leaves the card with a line in
the log. Applying a look clears `meta.previews` from the live bundle, which has no folder
for them, so a save of the live look carries none until it's exported with a capture. An
imported workspace's pictures show on its apply confirm in the settings window and the
main window, in the panel that holds what its author wrote, and a shipped look's apply
confirm shows its `_Light` and `_Dark` pictures the same way.

The export confirm (`Pending::ExportWorkspace`, `workspace_page.rs`) offers Export Without
and Export with a Screenshot, with Take One in Each Theme. The capture
(`previews::capture_look`) reads back the front workspace window's next frame after its
screen shader, through `Window::request_frame_capture` from the gpui patch
`f0-frame-capture`. With both themes it shows the other theme with no ease, captures
again after 300 ms and puts the theme back; the saved theme setting never moves. A frame
is scaled to 1920 pixels on its longer side and kept as PNG, or as JPEG at quality 85
where the PNG would pass 2 MiB, named `previews/dark.png` or `previews/light.png`. Only
the blade renderer reads a frame back, so Linux and FreeBSD capture and macOS and Windows
export as before without asking. `workspace.export` takes `"capture": "current"` or
`"both"` for the same thing over the socket.

An object's card is the same `WorkspaceMeta`, so a `.roxo` names pictures the same way
and its place confirm shows them. Install copies the file, so they arrive with it. Export
Object writes none, since lifting an item takes no screenshot.

`workspace.json` is the file to hand-edit (ADR 22). `workspaces::watch_live` watches its
folder, and an outside edit re-applies the look after a 500 ms debounce: the palettes,
appearance, pools and asset table go live, and the front window rebuilds its dock only
when the file's `layout` dump moved. rox records the text of each of its own writes in
`rox_core::settings::live_look`, so its own saves never come back as a reload. A file
that doesn't parse or carries a newer version is logged and left alone, and a load that
meets one keeps the last look that parsed, so a half-saved edit never resets the look. A
table entry whose file is missing from `assets/` or doesn't match its hash is logged,
and the look applies without it.

A pool shader's `// @asset name: file` line resolves through its pool entry: the entry's
`ShaderAsset` maps `file` to an asset id and the store gives the bytes. A shader read
from a file falls back to a file beside it. Ejecting a pool shader writes only its
source, and the ejected file keeps resolving its images through the entry. Images are
data and never go through the shader approval gate (ADR 23).

Version 1 bundles carried a shader's images inline, base64 in the `ShaderAsset`. At
launch `workspaces::migrate_v1_files` turns each `workspaces/<stem>.json` into
`<stem>.roxw` and moves the JSON to `backup/1.36.5/workspaces/`, never over a copy already
there. Without that folder nothing converts. A stem that already has an
archive holding the same bundle is a replay and only moves the JSON. A different
workspace there sends the converted one to a numbered name. `Settings::load` drains a
version 1 look's images into the store after copying the shard to
`backup/1.36.5/workspace.json` (`settings::backup`). An inline image whose extension no asset kind lists is dropped
from the look and survives only in that backup.

A live look applied from a shipped workspace takes in that workspace's newer version at
launch (`workspaces::refresh_shipped`, before any window opens), unless Update Shipped
Workspaces is off on the Application page (`refresh_shipped` in `settings.json`, on by
default). The look counts as shipped when its bundle's name resolves to a shipped workspace
and no saved archive by that name shadows it, so a saved or imported look is never touched.
Every version of each shipped workspace is listed by fingerprint in
`crates/rox/src/workspaces/shipped_history.json`, oldest first, each version's entries
written as changes from the one before. A fingerprint is a SHA-256 of the JSON with keys
sorted. A layout's covers its `dump` alone. Every other entry is one of a palette role, an
appearance field, a pool shader by name (its ejected `path` left out), a file table entry by
id, an icon, a signal by id, a panel preset by name, the backdrop shader and renderer, the
primary and mini layout names, and the screen shader, which runs from `settings.json`
(`refresh::parts_of`). A version 1 file is read the way a version 1 look is, inline images
moved to the table, so a 1.36.5 look matches its own version. The ignored test
`workspaces::refresh::tests::regenerate` builds the list from the git history of the
shipped files, and `the_history_ends_with_each_workspace_as_it_ships` fails until it's run
after a shipped file changes.

A shipped layout the look lacks is added, unless the version the look last took had it,
which makes it one the user deleted. A saved layout whose dump matches a version in the list
takes the current dump and keeps its own window size, `None` included, and its working
copy's size is never touched. One matching none was saved over by the user and stays, with
its working copy. The working copy of a layout that takes the current version is merged
three ways (`refresh::merge_dump`), with the saved layout it replaces as the base: a value
the user left takes the new one, a value the user changed stays, and a key only the working
copy holds stays, since a dump writes out settings the shipped file leaves to their
defaults. A part of the dock the user rearranged stays as they left it. A part the update
rearranged and the user didn't takes the new arrangement, and each panel in it gets the
user's settings from the panel of its kind at the same place among that kind, inside a
canvas too. Its splits take the new sizes. Every other entry takes the current version when
it matches the version the look last took, or any version for a look no refresh has marked.
A file table entry the update drops stays while anything else in the look names its id, and
an incoming file whose name a kept entry already holds stays out. `windows.json` is never
written.

The session keeps the fingerprint of the version taken in per workspace
(`SessionState::shipped_layouts`), so the refresh runs once per change, and a look restored
from the look history isn't refreshed again. Before anything is written, the look, the
screen shader, the marker and a copy of every file the refresh replaces go to
`<data>/shipped-refresh/`, the shipped files are written into the store, and only then the
settings. A failure in that order leaves the look alone. Separately, an adopted folder's
`backup/1.36.5/workspace.json` that still matches the live file stands as the copy kept,
and any other look is also kept in the look history with the minute's spacing skipped. The
first workspace window shows a pinned toast naming what was added, updated and removed, with
Undo (`workspaces::offer_refresh_undo`). Undo (`Workspace::undo_shipped_refresh`) keeps the
refreshed look in the look history, puts the files and the look back, restores the marker and
records the version in `SessionState::shipped_declined`, so the next launch passes it over
and only a later version runs again. The next launch clears `shipped-refresh/`.

The refresh writes no approval. A pool shader it brings in is the shipped workspace's own
source, and `trust_shipped_shaders` already trusts every shipped source as it does for an
apply. A shader the user changed is kept as theirs and stays held to its own approval.

Shipped workspaces are JSON in `crates/rox/assets/workspaces/`, the manifest of an
archive on its own, with their files in a sibling `<Stem>/assets/` folder. Both are
embedded through `rox_design::assets`, and applying one checks each file against its
table entry the way an archive's are checked. The one shipped canvas is the Milkdrop and
lyrics stage in Default's Cinema layout. Aero, a single
canvas filling the window with a renderer in its glass screen, is built in a repository of
its own, `rox-aero`, which writes it with its images from scripts and packs it beside its
renderer for Add-ons. The canvas tests in `workspaces.rs` read a cut-down canvas look
instead, `crates/rox/tests/fixtures/staged-canvas.json`: grids, stacked panes and a
now-playing card with a growing cover, cases on the canvas's shape and the playing track's
fields, buttons lit through hover and pressed looks, a shader item, a render target, panes
sized as their glass plus a fixed shadow, routes and a beat in the pool. They hold it to
items that all parse, routes that reach their items, buttons that light, the weight limits,
one theme fade, panes whose boxes are their glass, a tall case on every item that follows
the shape, grids that never overlap, and a card that fits in both arrangements at every
window shape.

### Icon replacements

A workspace can draw any built-in icon its own way. `icons` maps an icon's name to an
asset of kind `svg`, and the file travels in the archive's `assets/` folder like any
other, so saving, exporting, importing and applying need nothing of their own:

```json
"icons": { "play": "play-shape", "window-close": "close-shape" },
"assets": [
  { "id": "play-shape", "file": "play-shape.svg", "kind": "svg", "sha256": "…", "bytes": 312 },
  { "id": "close-shape", "file": "close-shape.svg", "kind": "svg", "sha256": "…", "bytes": 288 }
]
```

The name is the icon's file name under `icons/` without `.svg`, rather than its path, so
it names the icon and not where rox keeps it. Every `icons/*.svg` the app serves counts:
rox's own set and the widget library's beneath it (`rox_design::assets::replaceable_icons`,
196 names). Five are fixed and never replaced. `triangle-alert` and `shield-off` are, since
a look that redrew the warning or the unconfined mark could pass a risk off as something
safe, and so are the three `platform-*` marks, which say what an add-on runs on. A
plugin's icon, the app logo, a workspace preview and anything else outside
`icons/` can't be named at all.

Each replacement meets `rox_core::settings::icons::check`: an asset of kind `svg` whose
file ends in `.svg`, at most 64 KiB, none of `<image`, `<feImage` or `<foreignObject`
(`rox_package::svg`, the rules a plugin's icon meets too), and a parse through `usvg`, the
parser gpui renders with. A name outside the set, an id the table doesn't hold or an
asset of another kind is refused on every archive read (`roxw::read_bundle`, through
`icons::keep_known`) and on every shipped bundle parsed. Import reads each file out of the
archive and holds it to the whole check (`icons::keep_checked`). The live look's set is
checked again as it loads (`icons::live`), at launch and in `workspaces::show_look`, which
every apply, restore and outside edit of `workspace.json` goes through. Each read stops one
byte past the cap whatever the table says. A replacement that fails is dropped alone with
a line in the log, and its built-in icon shows. An `svg` asset no replacement names is
dropped from the table with it. The table's keys are distinct replaceable names, so a
workspace holds at most one replacement per built-in icon. Adding an asset by hand
(Settings, Workspace, Assets, or `assets.import`) refuses an SVG, which only comes in as a
replacement.

Settings, Workspace, Icons (`settings/window/icon_editor.rs`) holds the general part: the
hint, the switch-off note, how many icons the live look replaces and each pair drawn the
way the apply card draws them (`package_card::IconPairs`, inside `builtin_icons`). A
replacement that fell back draws its built-in on both sides, which is what rox shows, with
the reason under the pairs. Edit Icons opens the Icons window (`icons_window.rs`), where
the live look's set is edited. It opens the way the Signals window and the Milkdrop picker
do: one at a time through a global, raised if it's already open, its size read from
`windows.icons` and centred, saved again on close. It closes with the settings window that
opened it (`observe_release` on that window's view).

The window lists the 196 names with a filter on the name, which takes focus on open, the
replaced ones in a group of their own above the rest. A list shows one icon a row with a
divider under each, and a grid shows tiles with the name under the icon. The toggle is
`choices_icons`, the one the Milkdrop picker's preset browser switches its tree and grid
with, and the window keeps the choice in `windows.icons.view`. Each row or tile draws the
built-in icon inside `builtin_icons`, then the replacement from `assets::replacement_path`,
which finds it whether the switch is on or off. Up and Down move the selection a row,
keeping the column in the grid, and Enter replaces the selected icon. The window takes the
arrows and Enter on the way down to the filter, as the preset browser does. In the grid,
Left and Right move through the tiles too, so they don't move the filter's text cursor
there. A tile's Replace and Reset show on hover or selection.

Replace picks one `.svg` file. `icons::read_svg` reads it no further than one byte past
the cap, and `icons::replace` holds those bytes to `icons::check`, writes the same bytes
into the asset store and names them in `look.bundle.icons`, so the file can't change
between the check and the copy. Reset takes the name out. Either way an `svg` asset
nothing names any longer leaves the table and the folder, and two icons given the same
file share one asset. Both write the asset table and the icons together through
`Settings::update`, the way every edit on the settings pages lands in the live look, and
`workspace_icons::show` puts the change on screen and refreshes every window, the settings
section with it. Saving the workspace, or exporting it, carries the set. A refused file
leaves the icon as it was and says why, in the plugin icon errors' words where the rule is
the same: not an `.svg`, over 64 KiB, embeds an image, doesn't parse, couldn't be read or
couldn't be kept. A replacement the live look already holds that fails as it loads says
why in the same words, with Reset beside it: `icons::live` gives each one dropped as an
`icons::Broken`, and `workspace_icons::show` keeps them for the page
(`workspace_icons::broken`). A list row says why under the name. A tile has no room, so
it takes a red edge and a tooltip, and the selected tile's reason reads in a line under
the grid.

Both modes scroll once, in a gpui `list`, the console's long-list pattern, which builds only
the rows in view. Rows differ in height when a list row carries a note, so `uniform_list`
doesn't fit. Built all at once, the 196 cells cost about 30 ms a frame. A
screen of tiles is most of the 196, so only the tile under the pointer or the selection
builds its buttons. Measured 2026-12-13 on a Ryzen 9 5950X, in a headless sway, with
`roxctl --window <id> frames 3000 --redraw` (which asks for a frame each frame so an idle
window keeps drawing), three runs each, means in ms:

| Build, window | List, top | List, scrolled | Grid, top | Grid, scrolled | Filtered to nothing |
|---|---|---|---|---|---|
| debug, 640x640 | 3.8 to 4.0 | 3.8 to 4.0 | 3.1 to 3.2 | 3.3 to 3.4 | 0.9 to 4.7 |
| debug, 1600x1000 | 5.4 to 5.6 | 5.7 to 5.9 | 7.8 to 8.5 | 10.0 to 10.2 | 0.7 to 0.9 |
| release, 1600x1000 | 3.7 to 3.9 | 4.0 to 4.1 | 5.7 to 6.0 | 6.7 to 7.0 | 0.5 to 0.6 |

At 1600x1000 the grid has about 130 tiles in view. Built with every tile's buttons, hidden
until hover, it ran 13.8 to 14.2 ms at the top and 16.0 to 19.1 ms scrolled in debug.
Another tree was compiling during the 640x640 runs, at a load near 8 for the last two
filtered ones, and the release runs began as a load near 17 fell to 5. The release build
kept debug assertions so the drive verbs stayed in.

A workspace's apply card, from the settings page or the front window, import included,
says how many icons it replaces and draws each beside the built-in, eight at a time
with More and Less past that (`package_card::IconPairs`). `ApplyCard::of_in` reads each
replacement out of the saved archive, or out of the app for a shipped look, and holds it
to `icons::check` again. One that passes is served at
`icon-previews/<first 16 hex of its SHA-256>.svg` (`assets::icon_preview`) and drawn
with `svg()`, so it's tinted and sized the way it will be once applied. `img()` would
draw the file's own colours at its own size. The preview path is outside `icons/`, so
the resolver never touches it, and the card sits inside `dialog_card`, so the built-in
beside it is rox's own.

Drawing goes through one gpui patch, `g2-svg-path-resolver`. The sprite atlas keys a
rendered SVG's tile on its path and device size and never drops one, and hundreds of call
sites hand `svg()` a constant path, so the bytes under `icons/play.svg` can't change once
they've been drawn. The patch runs every path `Window::paint_svg` paints through a
function the app installs at launch (`rox_design::assets::install_icon_resolver`).
`assets::replace_icons` keeps the live set, each one under
`workspace-icons/<name>-<first 16 hex of its SHA-256>.svg`, and the resolver hands back
that path for a replaced icon. A new set is a new path and an atlas miss, so a switch
shows at once with a window refresh, and `icons/play.svg` itself always holds the
built-in bytes. A tile drawn from an earlier set stays in the atlas, unused, until the
window closes. An icon drawn with `img()` instead of `svg()` doesn't go through
`paint_svg` and keeps the built-in.

`workspace_icons` in `settings.json`, on by default, is the user's switch: Settings,
Appearance, Theming, Workspace Icons (`declared::WORKSPACE_ICONS`, reachable over the
socket). Off, the resolver hands back nothing and every window repaints with the built-in
icons. It sits beside the theme pick and outside the look, so applying a workspace never
moves it.

Consent and trust surfaces always draw the built-in icons. `assets::builtin_icons` wraps
an element and turns the resolver off while it lays out and paints. `dialog_card` wraps
its body and footer in it, which covers every confirm drawn in that card: the plugin and
renderer consent cards in the settings window, a renderer panel and a canvas, a
workspace's apply and import confirm, and the destructive confirms. The Approve and Turn
Off buttons under a shader waiting for approval (`panel_settings::pending_shader`) are
wrapped too. A deferred child, such as a popover opened from inside one of these, paints
after the wrapper has left and draws the replaced icons.

### Switching layouts and the window's size

Every switch between a look's layouts goes through `Workspace::apply_named_layout`: the
menu's Apply Layout to This Window, the mini toggle and `switch_layout`. Leaving a layout stashes the dock as its
working copy in `LookState::layout_edits`, and arriving at one restores its working copy
before its saved dump. The size rules live in `rox_core::settings::layouts`, so they test
without a window:

- A layout carries a window size only if its `NamedLayout::size` is set. One with no size
  swaps the panels and leaves the window where it is (`arrival_size` returns `None`).
- Leaving a sized layout records the window's size in its working copy, and arriving puts
  the window back to that size, or to the saved one when the copy has none (`left_size`).
  A maximised or fullscreen window records nothing, since X11 and macOS report the screen
  there where Wayland and Windows report the size it restores to.
- A layout with no size never gains one. Leaving it records none, and Save Layout and the
  Layout page's overwrite keep its size off (`saved_size`). A new layout from Save Layout
  takes the window's size.
- Leaving the mini for a layout with no size goes through the primary's: its working
  copy's size, else its saved one. The mini's small window never holds a full layout.
- The resize is skipped while the window is maximised or fullscreen, on every platform,
  and while `--window-size` pins it. The size is fitted to the displays
  (`rox_panel_api::windows::fit_to_displays`) after the window's minimum. The mini keeps
  its own path (`through_mini`). It leaves fullscreen on macOS and unmaximises elsewhere
  before it resizes, and it resizes a zoomed macOS window.

The Layout page has a Window Size switch on each layout. Turning it on takes the current
window's size, and turning it off drops the size along with the working copy's
(`set_restores_size`). Every shipped primary and mini carries a size, and the shipped
Cinema has none.

`switch_layout` takes a layout's name and applies it the way the menu does. Pressed while
its layout is the one showing, it goes back to the primary, and does nothing when that
layout is itself the primary. A name the look doesn't have does nothing and logs it. The
menu's confirm guards replacing a dock that isn't a saved layout, since nothing keeps it.
A switch from such a dock opens that same confirm. From a saved layout it switches
straight away, because the working copy keeps the dock. A switch to or from the mini goes
through the mini's path.

## Panel presets

Between one panel with its stock config and a whole saved layout is the panel preset: a
`PanelPreset` is one panel's `PanelState` under a name, the same leaf a layout dump
stores per node. A panel's dropdown saves one (Save As Preset, in
`rox_panel_api::panel_settings`), and `crate::panel_presets` builds it back through the
`PanelRegistry` the way a layout restores that node, including config, rename, and a
composite's children. Presets show as a Presets group in every Add Panel menu, in the
Panels menu, and in the Window menu's New Window from Panel, which opens one through
`pop_out_view`.

A panel kind's presets come from four tiers, listed in this order:

| Tier | Stored in | Writable |
| --- | --- | --- |
| Built-in | Code: each panel module's `builtin_presets()`, named by i18n key | No |
| Global | `presets.json` in the data directory (`PresetsState`) | Yes |
| Workspace | The live `WorkspaceBundle::panel_presets` | Yes |
| Other workspaces | Each saved `.roxw` under `workspaces/` except the live one | No |

`rox_core::settings::panel_presets` stores the two writable tiers and tags each listed
entry with its `PresetScope`. The built-ins and the other workspaces are gathered up in
`crate::preset_sources`, because the built-ins are configs typed by the panel crates and
only the app crate reads the other bundles. Flat menus list global before workspace.

The workspace tier lives in the bundle because a panel can name a shader out of the pool
beside it (`shader::Pick::Named`), and that name only resolves while this workspace's
pool is the live one. Everything that reads what a look would paint
(`unapproved_shaders`, `wears_shaders`, `without_shaders`) walks those presets' dumps
alongside the layouts'. A global preset follows the user across workspaces, so a save to
that tier detaches the dump against the live pool first: each named shader becomes its
inline source, and nothing in `presets.json` names a pool. A preset read from another
workspace is detached against that bundle's pool the same way. An inline source arriving
this way goes through the shader approval gate like any other.

Every panel's customize window carries the Presets row: a picker grouped by tier, Save As
Preset, which asks for the workspace or the global tier, and Reset Changes. A pick goes
through the `apply_panel_preset` opener, which builds the new panel and swaps it into the
old one's slot. In a tab group the new panel is inserted before the old one is removed,
since a group emptied even for a moment takes itself out of its stack. A Group, Drawer,
Overlay, or Slide holds its children in slots instead, and swaps them through
`composite::Hosting::replace_child`. A popped-out panel sits in neither, so its window
shows no Presets row. The rebuild is a new entity, so the customize window follows it to
the new id.

`PresetMarks` keeps, per panel id, the preset that built it, and the picker names the
panel after it while the panel's dump still equals the preset's. The comparison is
against the new panel's own dump of the fresh state rather than the preset's JSON,
because a panel folds and normalizes what it loads. Reset Changes rebuilds from the dump
the customize window took when it opened, along with the name that dump carried, so it
undoes every pick and edit since then. It's inert while the panel still matches that
dump.

A preset read from another workspace comes from that archive's manifest, with nothing
extracted. A global preset detached from a pool shader keeps the shader's source and
loses its images, since presets have no place to keep files.

## Arrangements

Drawer, Group, Overlay, Slide and Navigation are composite panels, listed with Canvas under
Arrangement in the catalog. Each holds child panels in slots inside one dock slot and saves
them as its `PanelState.children` (`crates/rox/src/composite.rs`). A Drawer has a main slot
and a drawer slot, an Overlay a main slot and an overlay slot, a Group two or more cells, a
Slide a strip of slides with no empty ones, and a Navigation its views and an end slot. The dock never sees a child. The host
introduces each child to its own tab group (`introduce_slots`), offers the child's panel
menu for a right-click in its slot (`menu_routed_slot`), and records itself as the child's
host in the `Hosts` global (`report_hosted`). An empty slot, a divider or a gap offers
nothing of its own, so the press reaches the arrangement's own offer from its tab group or
from the slot it fills in an outer arrangement. That menu is the one its tab opens.

An arrangement shows one child's title suffix as its own, its strip lead: a Drawer's or an
Overlay's main panel, a Group's first filled cell, the Slide that's showing, and a
Navigation's showing view. When the
arrangement is a tab in a strip of two or more, the strip shows the lead's search box and
sort button, and the lead draws no header row of its own. The lead of an arrangement that
is itself a lead goes up the same way, so the grid in the main slot of a Drawer in the main
slot of a tabbed Drawer shows its controls in the strip. Every other child draws its own
row, and so does a lead whose arrangement is alone in its tab group, popped out, or in a
slot that isn't a lead. The host names its lead on each render (`composite::lead_strip`)
in a global the dock keeps (`rox_dock::set_strip_lead`), and `TabPanel::strip_carries`
follows those ids down from its tabs. It reads ids only, because a panel asks from its own
render and gpui panics on a read of an entity mid-update.

A child is worked on from two places, both only in design mode. The arrangement floats its
own button in the top-left corner and one button per filled slot in the top-right. A slot's
button wears the child's catalog icon and names the child in its tooltip and at the head of
its menu. A Drawer or Overlay names the slot as well ("Main panel", "Drawer panel") and
shows a button for each filled slot, whichever one is showing. That menu holds Replace,
Panel Settings and Remove, plus the moves for a Group or a Slide. The child's own panel
menu gets a section headed with the arrangement's name, holding its Settings and Remove
from it, which the `host_items` opener adds from `panel_settings::rename_item`. Remove
shows only in design mode. Both menus reach the host through `composite::Hosting`
(`replace_child`) and `composite::Slots` (`remove_child`). A removal empties a Drawer,
Overlay or Group slot and takes a slide out of its strip.

The rows that act on the panel itself sit in a section headed with the name it shows: its
custom title, or its kind's name (`panel_settings::MenuHead`). The panel is leased while
its menu builds, so the name comes from the panel's own `dropdown_menu`, which passes
itself to `rename_item`. In design mode that section holds Replace
(`composite::replace_item`), which swaps the panel for a pick in place. A hosted panel
swaps in its slot (`replace_hosted`); a tab swaps at its index in its tab group, shown if
it was showing (`TabPanel::replace_panel`). The picks are the ones a new panel there would
get, at the panel's own nesting level. An arrangement that holds panels asks first and
says how many go with it (the workspace's delete confirm, where Enter cancels). Both
swaps go through `composite::replace_in_place`, which keeps the old panel's dump in the
closed list (`closed::replaced`) with the replacement's id. Undo swaps it back: it's
rebuilt from the dump, an arrangement with its children and their configs, and takes the
replacement's place, which is dropped unrecorded. When the replacement has left that
place, a tab comes back the way a closed tab does, from the capture `replace_panel` hands
back, and a slot's panel goes where Dock Back would take it. A locked panel
offers no Replace, and neither does a panel alone in a pop-out, which has no tab group to
swap in.

Close and Pop Out in a child's own menu act on the child. The tab group a child is
introduced to is the arrangement's, and it never held the child. Close takes the child
out of its slot the way Remove does. Pop Out moves it into a pop-out window of its own
and leaves the slot empty (`composite::release_hosted`). A locked child keeps its place,
as a locked panel does elsewhere: neither menu offers Replace or Remove, and Close asks
first. The child is leased while its own menu is built, so nothing there can read its
lock. The host copies each child's lock into the `Hosts` global on every render instead
(`composite::report_hosted`).

A popped-out arrangement has no tab group, so the slot offers a child's menu itself as a
content menu: the child's own menu, less the tab group's Zoom. The `PopoutHost` offers the
arrangement's own menu for an empty slot. Its Pop Out and Close act on the slot
(`panel::HostedMenu`), where a panel alone in a pop-out would offer Dock Back. A locked
child's Close asks in the main window, since the pop-out holds no workspace. A child
that leaves hands the focus to its arrangement, so Undo's key still reaches the window.

The dock never sees a slot, so every slot change emits `LayoutChanged` on the
arrangement's tab group (`composite::layout_changed`) and saves on the same debounce as a
dock change: a fill, a replace, a removal, a refill from Undo, a reorder, and a Group cell
added or dropped. An arrangement's own settings are in the same dump, so an edit that
changes one does the same (`composite::edit_config`): a Drawer's edge, trigger, handle,
reveal and dim, an Overlay's dim and whether it's showing, a Group's direction, and the
Slide that's showing. A Group's divider saves once, when its drag ends, not on every
move. A nested arrangement's tab group is its outer one's, so a change deep inside saves
the same way.

A Group with `titles` on heads each cell whose panel carries a custom title with that title, in
the large bold text, and the cell's size limits grow by the heading's 40 units
(`group::TITLE_H`). A cell with no custom title draws no heading. The Group's menu turns it
on and off as Show Titles.

A Group reads its children's size limits on every draw, and a child's redraw redraws the
Group, so a panel whose limits follow its content reshapes the column. A Lyrics panel with
`hide_empty` (Fold Away Without Lyrics) asks for no height with no track or no lyrics, and
keeps its size while lyrics load. Its cell closes to nothing, the uncapped cells take the
room, and a heading over it goes too. A Biography panel with `hide_empty` (Fold Away
Without a Biography) folds the same way with no track, no artist tag, or a lookup that
found nothing or failed. A lookup keeps its size, and a credit or similar artist the user
clicked to stays open with nothing found. A Queue with `"playing_row": false` leaves the playing
track off its top, which makes it a list of what's next.
A Queue whose `min_height` and `max_height` are equal shows whole rows only, so its last one
isn't sliced at any text size.

Cells never shrink below their minimums. When they add up to more than the Group has, a Group
with a cell free to grow (a Spacer, or any panel without a maximum) keeps its first cells in
place and lets the last ones run off the far end. A Group whose every cell is capped centers
them, and an overflow there loses both ends.

Arrangements nest: any of the six can sit in a slot of the five. `composite::MAX_NESTING`
(4) caps how deep they go in one dock, and `composite::level` counts a panel's depth by
walking the `Hosts` chain up. A slot picker greys out the Arrangement entries and any
arrangement preset, a plugin's included, once the slot would sit past the cap, and says so
under them. On restore,
`restore_slots` carries the depth in a thread-local `composite::Nesting`. An arrangement past
the cap restores as a `composite::Kept`, a note in the slot that dumps exactly what it read.
A hand-edited layout can't recurse that way, and a deeper one loses nothing by being opened.
A preset builds at the depth of the slot it lands in. A canvas grid's restore starts the
count again, since the grid is a dock of its own and the canvas caps below hold there. A
nested arrangement drops its floating buttons a row per level, so an outer one's buttons
never cover an inner one's in the same corner.

### Navigation

A Navigation holds views and shows one at a time, with a strip on one edge that lists them
(`crates/rox/src/panels/navigation.rs`, ADR 42). On the left or right edge the strip is a
rail of icons and names. On the top or bottom edge it's a row of text tabs. With the edge
set to none there's no strip, and only a caller switches views. Its children are the views
in order, then the end slot's panel when `end_slot` is set. Each view has an entry in
`views` with a name, an icon, a count source and whether it shows on the strip. The name
is the view's key: the strip and any caller name a view, so reordering the children
breaks no reference. The strip itself is `strip`, a list of view references, commands,
headings and dividers, in the order drawn.

```json
{
  "panel_name": "navigation",
  "info": { "panel": {
    "edge": "left", "rail_width": 232.0, "folded": false, "fold_below": 760.0,
    "case": "as_written", "active_mark": "pill", "counts": true, "header": ["fold"],
    "end_slot": true, "end_size": 0.0, "active": 1,
    "views": [
      { "name": "Songs", "icon": "icons/music.svg", "count": "tracks" },
      { "name": "Albums", "count": "albums" },
      { "name": "Queue", "strip": false }
    ],
    "strip": [{ "heading": "Library" }, { "view": "Songs" }, { "view": "Albums" }, { "divider": true }]
  } },
  "children": ["library", "album grid", "queue", "search (the end slot)"]
}
```

A restore pairs the children with the saved entries. A child past the entries gets one
named for its tab name or its kind, numbered when the name is taken. A strip reference to
a view that's missing or kept off the strip is dropped, and a view on the strip with no
reference is added at the end. An entry, a strip item or a header button this build can't
read is dropped alone. A view's icon draws only when it's in the icon catalogue, since a
layout can come from anyone, and the catalogue icon of the view's kind draws otherwise. The
one other value is a plugin token, `"icon": "plugin:<id>"`, which draws the icon that
plugin's source declares, through `plugins::icon`, while the plugin runs, and the plug glyph
when it doesn't. The token names a plugin and never a path, so the bytes come only from an
SVG the plugin loader accepted from the plugin's folder. An External Sources view browsing a
running plugin with a source icon draws that icon while its own icon is unset, so a plugin
view added to a rail carries the plugin's mark without a pick.

A command entry, `{ "command": "open_quick_play", "name": "Search", "icon":
"icons/search.svg" }`, runs a global command from the keymap's list (`keymap::dispatch`)
with the focus on the strip. It draws like a view row, folded too, and is never marked
active. On tabs it's a muted tab, and in the chevron menu it runs as it would from the
strip. Its name defaults to the command's label and its icon to its command group's, and
neither is written while left at the default.

The rail folds to icons from its header button, from the arrangement's menu, and on its
own when the arrangement is narrower than `fold_below`. A width fold draws folded and
leaves `folded` as saved. Folded, a view is a square icon with its name in a tooltip, a
heading is a thin rule and the counts hide. A count is the length of the library's
projection for tracks, the count of its album, artist or genre units, or the number of
playlists, cached per projection generation. Tabs measure their names at the bold weight
and put the ones that don't fit into a chevron menu before the end slot. The end slot
takes `end_size` along the strip, or its panel's minimum at 0. The active view is marked
by a pill, a bar on the strip's side of the entry, or the name alone in bold. Headings and
counts use the muted text role and the mark the accent, so one config reads in both
themes. The strip's `case` capitalizes its own labels. The panel's Letter Case is wider,
reaching the views and the end slot, and when it's All Caps the strip draws in capitals
whatever `case` says. The tab measure applies the panel's case before it measures, so a
row of capitals overflows into the chevron where it should.

Only the showing view draws. A change of view fades the old view out and the new one in
over 0.16 seconds, both drawn through `menu_routed_slot` under an opacity, and the reduce
motion setting makes it a cut. A view that isn't showing keeps its state, since it stays
the same entity. The strip is a focus stop in the `FocusedControl` context, so the bare
playback and seek chords leave it alone. Up and Down on a rail, or Left and Right on tabs,
move a cursor over the views, skipping headings and dividers. Home and End go to the
ends, Enter and Space show the view under the cursor and keep the focus on the strip, and
Tab moves the focus into the showing view.

In design mode the arrangement floats an Add View button, a button for the showing view
and one for the end slot, as the other arrangements do. A top tab strip makes room at
each end for them. Every right-click menu on the strip opens with an Add View submenu, the
same picker as the floating button with its Plugins section, so a view can be added from
wherever the strip is clicked. Added from an entry's menu, the view's entry goes right after
that entry: after a view, a command or a divider, at the end of a heading's section (before
the next heading or divider), and right under a block's list for a heading that carries one
(`NavigationConfig::add_spot`). The block's rows answer with their heading's menu, and a pin
keeps its own menu with Add View leading it. Added from the floating button or from empty
strip space, the entry goes at the strip's end.

A right-click on a view's entry also offers Rename and Change Icon (both open the settings
page at its Views section), a Count submenu, Move Up, Move Down, Hide from Strip, Replace,
Panel Settings and Remove. A heading or a divider offers the moves and Remove, and a
command Rename, the moves and Remove. A right-click on empty strip space offers Add View,
Add Heading, Add Divider, Add Command, with a submenu per command group listing the
commands that take no argument, Add Pinned and Add Playlists while the strip has no such
block, Show on Strip for a view kept off it, and Add End Slot while there's none.

The settings page holds the strip's edge, rail width, the fold, Fold Below, the fold button,
Back and Forward, counts, letter case, the active mark and the end slot's size, and a Views
section. The Views section is one table in the strip's order, with views kept off the strip
after it, under the columns Name, Icon, Shows and On Strip. Each row has its name field
over its kind in dim text: the panel kind for a view, Heading, or the command a command
entry runs. A divider is a rule across the table. The Icon column is a narrow picker that
shows the glyph, and for an External Sources view of a running plugin with a source icon
its first row is the plugin's own icon. A heading's Icon cell holds the toggle for its +.
Shows is a view's count or a heading's block. A cell a row has no control for stays empty,
so the columns line up at the settings window's minimum width. Order changes through the
strip's Move Up and Move Down.

Folded, the rail draws the end slot as one more square entry at its end: the end panel's
catalogue icon, with the panel's name in a tooltip (`NavigationConfig::end_as_icon`). A
click on it under a saved fold unfolds the rail and moves the focus into the end panel. A
width fold can't be clicked open, since the rail would fold again on the next draw, so
there the click floats the end panel beside the rail, as wide as the unfolded rail and as
tall as the end slot, with the focus in it (`end_click`). A press outside it or Escape
puts it away, and widening past `fold_below` closes it.

A view showing again restates the selection when it holds a library list following the
selection (`"query_source": "selection"`): the first album or artist grid in the view
publishes what it has picked, so the list shows that grid's pick even after another view
changed the shared selection.

Whatever steps through the views calls `NavigationPanel::show_view` with a name, or
`request_view` when it has no window at hand, and reads the change from
`NavigationEvent::ViewChanged`. `toggle_fold` flips the saved fold.

#### Blocks and pins

A heading can carry a block, a list drawn under it on a rail (`navigation/pins.rs`). The
Pinned block lists the pins saved in the config's `pins`, in order. The Playlists block
lists every playlist the library holds, read again whenever its playlists change. A heading
with `add` draws a + beside its label on an open rail, and `"add": "playlist"` runs the
new playlist opener. Add Pinned and Add Playlists put in a heading with the block and the
+. Tabs show the heading alone.

```json
"strip": [
  { "heading": "Pinned", "block": "pins" },
  { "heading": "Playlists", "add": "playlist", "block": "playlists" }
],
"pins": [
  { "playlist": 12 },
  { "album": { "artist": "Claude Debussy", "title": "Suite bergamasque" } },
  { "artist": "Erik Satie" }
]
```

A pin names a playlist by its id, an album by its album artist (empty for an album with
none) and title, or an artist by name. A block or a pin this build can't read is dropped
alone, and a heading keeps its label when its block or `add` is unreadable. A config with
no pins writes no `pins` key, and a heading with neither writes neither.

Each pin draws the cover the grids use for it beside its name and a line naming its kind. A
playlist's cover is its first track's, an album's its first track's, and an artist's the
first of their tracks on an album, drawn round. Folded, a pin is its cover alone with its
name in a tooltip. An open rail with no pins draws a dim line under the Pinned heading
saying how to pin something (`navigation-pins-empty`); the first pin takes its place. A pin whose playlist, album or artist the library no longer holds stays
on the strip, faded, with "Not in the library" under it and an x that removes it. Its click
does nothing. A playlist row draws its cover, its name and its track count.

"Pin to Navigation" sits in the item menus of the album grid (one album), the artist grid
(one artist) and the Playlists panel (a playlist's head), through the `pin_item` opener.
It pins to the window's last used Navigation that has a Pinned block, by the same
recency the view commands use, or the first in dock order when none has been used. With
no Navigation holding a Pinned block the item doesn't show. Pinned already, it shows
checked and greyed out. A pin's own menu offers Unpin, with Move Up and Move Down in
design mode.

A click on a pin shows the view that holds a panel fitting its kind and opens the pin's
subject there: a playlist in a Playlists panel, an album in an album grid, or in a library
list when no view holds a grid, and an artist in an artist grid. The view whose count
names the pin's kind is tried first, so a pinned album skips Home's album shelves for the
Albums view, then the showing view, then the others in the order of `views`, and a panel inside an arrangement in a view
counts, revealed as a found panel is. The Playlists panel opens the playlist's section
and scrolls it to the top. The album grid selects the album and scrolls to it, as a click
on its tile does, and the library list selects the album's rows, or its folded group.
The artist grid selects the artist and scrolls to it, but leaves the shared query alone:
a click on the tile would also filter the views beside it by the artist. With no view
fitting, the click does nothing. A click on a playlist row in the Playlists block opens
it the same way.

#### History and the view commands

Each Navigation keeps a history of the views it showed, in memory and never saved
(`navigation/history.rs`). Every switch is recorded, from the strip, a command, a search
or a caller, and a step back or forward lands on an entry without recording one. A switch
after a step back drops the entries ahead of it, as a browser does. The history holds 100
entries and drops the oldest past that. A step passes over a view closed since, and drops
it, and never lands on the view already showing. A rename carries the history with it. An
entry is a struct so the subject a view shows can sit beside its name.

`header` takes `back` and `forward` beside `fold`. On an open rail they sit at the header's
outer corner and the fold button at the inner one, folded they stack above the entries,
and on tabs they lead the strip. Each greys out while its way is empty. The settings
switch Back and Forward adds or removes both.

The commands live in `navigation/steer.rs` and the keymap's View group:

| Command | Default | Does |
|---|---|---|
| `view_back` | `alt-left`, `cmd-[` on macOS | Steps the history back |
| `view_forward` | `alt-right`, `cmd-]` on macOS | Steps it forward |
| `next_view`, `prev_view` | none | Shows the next or previous view along the strip, round the ends |
| `toggle_navigation_fold` | none | Flips the saved fold |
| `show_view:<name>` | none | Shows the view by that name |

Each runs in the front window, the workspace window last activated. A Custom Controls
button, a canvas item or a Navigation strip entry that runs one makes its own workspace window
the front one first. A window can hold several Navigations, so the keyboard
commands go to the one last used: the last to switch views, take a press anywhere inside
it, or hold the focus in its strip, its showing view or its end slot. With none used yet,
it's the first in dock order, a nested one after its host. `show_view` tries the last used
Navigation, then the first in dock order with a view by that name, and does nothing when
none has one. The mouse's back and forward buttons step the Navigation under the pointer,
the innermost first. One with nowhere to go lets the press through to the Navigation
around it.

gpui reports the side buttons as `MouseButton::Navigate`. Wayland reads `BTN_SIDE` and
`BTN_BACK` as back and `BTN_EXTRA` and `BTN_FORWARD` as forward, X11 buttons 8 and 9,
Windows `XBUTTON1` and `XBUTTON2`, and macOS buttons 3 and 4. macOS also turns a finished
horizontal swipe into a back or forward press with no release, and the Navigation acts on
the press. In a text field on macOS, `cmd-[` and `cmd-]` indent and outdent, since the
field's context is deeper. `alt-left` and `alt-right` move by word in a field only on
macOS, where the view steps use the `cmd` chords.

`show_view` takes its argument after a colon, as `switch_layout` does, through the
`Takes::View` kind. The button editor and the canvas inspector show a picker of the view
names in the button's window under it, with a name no Navigation holds kept and marked
missing. The button's window is the one its panel draws in, which Custom Controls records on
each render, since its editor opens in a window of its own. A popped-out panel's window holds
no Navigations, so a button there lists, lights and shows the front workspace window's views.
The `app.view` state reads the button's own view: `active` while any Navigation in that window
shows a view by that name, `inactive` otherwise. A button that picks `show_view` with no
state follows `app.view`. A view switch sets the `ViewsChanged` global, which Custom
Controls and canvases observe to relight. Reading the views walks the window's panels, so
`Shell::views` is filled only for a button or item that follows `app.view`, and a canvas
walking from its own update passes itself as `steer::Here` with its grids, since it can't
read itself.

#### Finding a panel inside an arrangement

The dock's `focus_panel_named` and `panel_named` look in its tab groups first, then inside
the arrangements those hold (`rox-dock/src/arranged.rs`). The dock doesn't know the
arrangements, so rox installs two hooks at start (`composite::init`): what an arrangement
holds, from `hosted_children`, and how it brings a child up. A panel straight in an
arrangement wins over a deeper one, and the walk stops 16 arrangements down. Focusing a
found panel activates the outermost host's tab and then reveals each host from the outside
in: a Navigation shows the view holding it, a Slide moves to its slide and a Drawer opens
when the panel is its drawer. A Group or an Overlay draws every child already. The focus
then moves into the panel.

Every caller looks inside arrangements: the `focus_search` command over each of the
window's docks, the debug driver's Milkdrop calls and the canvas document calls over the
socket. The queue widget's click tries a Queue tab straight in a tab group first, then the
window's docks, which finds a Queue held in a Navigation and shows
its view, and only then opens the queue modal.

## Canvases

A canvas is a composite panel, registry name `canvas`, listed under Arrangement in the
catalog ([ADR 33](../02-architecture/decisions/33-adr-canvas-panel.md)). It places items
in 3D space under its own camera. It docks, tabs and pops out like any panel, and the
window's root stays the dock: a full-window canvas is a dock holding one canvas panel in
one tab group, which draws no tab chrome. Convert to Canvas, in the Composition window
and the Layout page's Composition section, builds exactly that from the current
layout (`Workspace::convert_layout_to_canvas`; the keymap's `convert_layout_to_canvas`
and the socket's `rox::ConvertLayoutToCanvas` reach the same call). Its confirm offers
two forms, and the window looks the same afterwards in either.

- As One Grid puts the whole dump in one grid that fills the stage (`wrap_layout`), so
  its splits still resize the groups beside them.
- Each Group as an Item makes each tab group a grid item of its own (`split_layout`).
  Each group's box comes off the split tree, with every split's sizes as laid out at that
  moment rather than the weights a dump saves, so a pinned row counts at the size it
  shows (`solved_dump`), against the dock's bounds (`group_boxes`). The item gets that
  box, the group's tabs in their order, its active tab and its panels' settings. The
  dividers between groups are gone: each item moves and resizes on its own.

Each item sits on the top-left anchor with its position and its size as fractions of
the stage, the group's edges as the split shares them out. The dock keeps every split's
shares when the window resizes, so at any size the items land where the dock would put
the groups, with no gap or overlap between neighbours. The one place they part is a
panel at its own minimum or maximum: the dock holds it there and hands the difference
to its siblings, while a converted item keeps its fraction. A pinned row scales with the
window like the rest, since the pin was the split's. The stage takes the window's size,
so switching the canvas to Contain afterwards shows the same picture.

Its panels lose their locks on the way in, since a locked panel can't be dragged inside a
grid. There's no undo, so it asks first, with Cancel as the default, and the only way
back is a layout saved beforehand. A window with no panels, or one that's a canvas
already, gets a toast saying so instead. Once converted, design mode is on and the first
grid comes up selected with the inspector open: a full-window grid has no strip to click,
and without that the convert reads as nothing having happened.

The saved shape is `CanvasConfig` (`crates/rox/src/panels/canvas.rs`): the panel chrome,
a `rox_canvas::CanvasState` flattened beside it, and the canvas's signal routes. A canvas
holds a stage size and fit, a camera (vertical field of view, with 0 for orthographic,
and pointer parallax), and a list of items. Each item has an id that's unique across the
whole canvas, a place (an anchor on its parent's box, a position, a size, limits on the
size, a rotation and a scale), visibility, a lock, an opacity, and its content. Grid,
group, image, text and shader content draw. A kind this build doesn't know and a known
kind whose body doesn't parse are both kept as read and written back unchanged.

Each of a size's sides and each of a position's x and y is units or a fraction of the
parent's box along that axis: the stage's, or the group's. A position's z is units only,
since the box has no depth. A fraction reads the same in both, and a position in units
saves as a bare number, so a place saved before fractional positions reads and writes
the same bytes (`crates/rox-canvas/src/place.rs`):

```json
"place": {
  "anchor": "top_left",
  "position": [{ "stage": 0.25 }, 40.0, 0.0],
  "size": [{ "stage": 0.5 }, { "units": 300.0 }],
  "min_size": [320.0, null],
  "max_size": [960.0, null]
}
```

A fractional position measures from the anchor's point, so `0.25` on a top-left anchor
puts the left edge a quarter of the way across, and on a centred one a quarter of the
width right of the middle. `min_size` and `max_size` are units, `null` for no limit, and
a side resolves to its length held between them, so a fractional width stops shrinking
or growing at its limits. A minimum over its maximum wins, as CSS settles it. A place
with no limit writes neither key. The fields are additive with serde defaults, and no
released build reads a canvas, so neither `CANVAS_VERSION` nor the workspace version
moves for them.

A place can lock its shape with `"aspect"`, width over height. The sizes and limits then
give the space, and the item's box is the largest box of that shape inside it
(`Place::size_in`, `place::fitted`). The box sits at the anchor's spot inside the space,
since an anchor places a box by its own matching point: a top-left anchor keeps the
space's top-left corner, a centred one centres it. A cover sized as fractions of a window
stays square in a wide, a square and a tall window alike:

```json
"place": {
  "anchor": "top",
  "size": [{ "stage": 0.66 }, { "stage": 0.86 }],
  "max_size": [460.0, 460.0],
  "aspect": 1.0
}
```

The limits bound the space, and the shape fits inside it afterwards. That order keeps
the shape exact and every maximum held. A minimum can't always hold as well: a space
widened to its minimum width but short in height draws a box narrower than that minimum.
Fitting first and limiting after would have broken the shape, which is the one promise a
lock makes. A place without one writes no key, and a zero, a negative or a NaN reads as
no lock. Everything that sizes an item reads the locked box: the projection, a group's box
for its children, a sliced image's face, an image's fit, a grid's dock, a render target's
rest size when it follows its box, the align, fill, fit and distribute tools, and the
drag snapping. Moving a set is unchanged, since it moves positions only.

Fill (`canvas::align`) writes the whole parent as fractions on both axes, the centre
anchor and a zero position, so the item keeps filling the parent at any window size. The
parent is the stage, a group's box or a canvas grid's own canvas. Under Contain and Cover
that's the fixed stage, so a filled item fills the letterboxed or cropped stage. A scaled
item gets a fraction that undoes its scale, and a position that takes back how far a
scale about a pivot off the centre moves it. A turned one fills by its box before the
turn, and a lock or a maximum keeps the box centred inside the parent. With a lock and a
pivot off the centre, Fit lands exactly at the window size it was pressed in. Fit does the same
and also locks the shape the item had, or keeps a lock it already has, so it becomes the
largest box of that shape inside the parent. A full-window visualizer on a canvas is a
grid with the visualizer in it and Fill pressed.

Align Left, Right, Top, Bottom and the two centres move the item's anchor to that line
on their own axis and keep the other axis of the anchor, so Align Bottom on a
bottom-left item leaves it bottom-left and Align Centre (horizontal) then makes it
bottom-centre. The position on that axis becomes zero in its own unit, so nothing jumps,
the item stays on the line at any window size, and a margin typed afterwards (Position Y
-32 under the bottom anchor) is measured from that line. A scaled item keeps the small
offset that puts what it draws on the line, measured from its pivot. Under Contain and Cover the line is the fixed
stage's, and in a group the group's box. In a stack the aligns across the axis move the
item from its cell and leave the anchor alone, since a stack never reads it.

With one item selected the inspector shows what the item holds first, then groups the
rest under headings drawn as the settings pages draw theirs (`overlay::section`):
Arrange (the anchor, the aligns and the order tools), Position (x, y and z, with a
stacked child's Grow, Margin and Alignment), Size (width, height, their limits and Keep
Shape), Rotation (the three turns, the scale and the pivot), Look (the opacity),
Pointer (On Click, the While Hovered and While Pressed blocks and Takes the Pointer)
and State. Group, Delete and Export close the list.

The inspector's Keep Shape row sits under the width and height
(`crates/rox/src/canvas/overlay/place_rows.rs`). Its switch locks the shape the space has
in this window, so nothing moves until the window does, and switching it off drops the
key. While locked the row shows the ratio as a number to type, and an image whose
picture has decoded gets a From Picture press that takes the picture's own width over
height. Each is one undo step.

A place can also link its width and height with `"linked": true`, an editing aid that
leaves the drawn box alone (`Place::linked_size`). The inspector shows it as a chain
between the Width and Height fields, on a bracket that runs down the left from one label
to the other, as image editors draw a linked pair (`place_rows::bracket`). The chain is
lit while it's on, and hovering it shows its name and what Shift and Alt do to a drag.
Width's limits sit inside the bracket and Height's below it, so the bracket always joins
the two sizes. While it's on, typing either side scales the other by the
ratio the two have in the parent now. Each side keeps its unit, so two fractions or two
unit lengths keep the ratio at any window size, and a fraction beside units keeps it at
the window size it was typed in. A mixed side takes the change on its units, and a side
at zero links nothing. The chain hides while a stack hugs either side. A place that isn't
linked writes no key, and grouping a single item hands its link to the new group with
the rest of its box.

An item's anchor is the point it's pinned by: the same fraction of its own box and of
its parent's, with the position measured between the two. It isn't the pivot, which is
a separate point. In design mode the selected
item shows its anchor as a marker on its drawn box, on a group's own box rather than the
outline around its items. Ctrl and a left press on the marker, on any of the eight other
spots or on a resize handle starts an anchor drag. The anchor follows the pointer to the
nearest of the nine spots, and the position is rewritten with it (`edit::with_anchor`),
so nothing moves on screen. The eight other spots show while the drag runs. A change of
anchor measures a hugging group by the box it hugs. Ctrl elsewhere on an item still adds
it to the selection.

An item turns and scales about its pivot, saved as `"pivot"`, a fraction of its own box
on each axis (`Place::pivot`). The centre is `[0.5, 0.5]`, and a place whose pivot is the
centre writes no key, so a canvas saved before pivots reads and saves the same bytes. A
pivot that isn't a number reads as the centre. Rotation on all three axes and the scale
act about it, and so does a route's sway on top of them. A group's pivot is a fraction
of its own box, and of the box it hugs when it hugs its items, and its items turn with it
about that point. A grid and a text item draw flat and ignore their turn and scale, so
they have no pivot to show or edit.

In design mode a selected item that turns shows its pivot as a ring, drawn over the
anchor's crosshair when the two share a spot. A left press on the ring drags the pivot
anywhere on the item's own box, and Shift snaps it to the nearest of the nine spots, which
show while the drag runs. The position is rewritten with it (`Place::with_pivot`): the
pivot moving by a gap moves each drawn point by the gap turned and scaled less the gap,
so the position takes that back on every axis, depth included, and nothing moves on
screen. The inspector's Pivot row has a Centre press, and Pivot X and Pivot Y take
percentages of the box, each rewriting the position the same way. The Z turn's ring sits
on the pivot. The pivot, the turn handles and a Ctrl press on the anchor take a press
before an item's name strip under them (`press_marker`), since a pivot off the centre puts
the ring over strips. A case can hold its own `pivot`, and moving the pivot while a case is
drawn writes it there with the position it moved.

In the editor every axis keeps its unit. A drag works out the move in the parent's
units at the item's depth and adds it to each axis in its own unit, so dragging a
fractional axis writes a fraction, and so do a resize from a handle, an arrow-key nudge
(one unit, ten with shift, divided by the parent's length on a fractional axis), the
aligns (a zero on the aligned axis), a change of anchor, and grouping or moving into a group. Fill and Fit write
fractions on every axis, whatever unit it had. A
resize stops at a side's limits, measured from the edge not dragged. A locked or linked
item resizes by one factor (`edit::ratio_box`): a corner by the drag along the box's diagonal,
keeping the opposite corner, and an edge by the drag across it, keeping the opposite edge
and the middle of the two beside it. Both sides of the space scale by that factor, each
in its own unit, so the item answers a new window shape as it did before the drag. The
factor stops where a side of the space meets a limit, and where the box would pass the
floor. Shift held through a drag flips the link for that drag (`edit::Hold`), and a
locked shape keeps its factor whatever Shift says. Escape during a drag puts the canvas
back as it was when the press began (`cancel_drag`). That holds for a move, a resize, a
turn and an anchor or pivot drag alike, and covers the set riding along and a stack's
order. The drag
leaves no undo step, the selection stays as it was, and letting go afterwards does
nothing. Escape reaches the drag because a press that starts one focuses the canvas. Alt resizes from the middle: the
opposite side moves by the same amount, linked or not, and a limit or the floor holds the
box about its centre too. A tab group moves its panel on Alt and a left press, and that
grab runs before the canvas sees the press, so the canvas names its handles' spots to the
dock (`rox_dock::claim_presses`). The grab leaves those spots alone, both in a group that
holds the canvas and in a grid's group drawn under the handles. The inspector's x
and y rows carry the Units or Percent toggle the size rows have, which re-expresses the
axis at the same place, and a fractional side, or one with a limit, shows its minimum
and maximum under it, where an empty field clears the limit. A route on `x` or `y` keeps
its meaning on a fractional axis: its sway is units added on top of wherever the
fraction puts the item.

A length can also be a fraction plus units, saved with both keys: a frame that's its pane
plus a fixed 48-unit shadow margin, a box that's its parent less a fixed strip, or a
position a fraction of the way across with a fixed offset (`Length::Mixed`):

```json
"place": {
  "position": [{ "stage": -0.44, "units": -17.0 }, 90.0, -60.0],
  "size": [{ "stage": 1.0, "units": 48.0 }, { "stage": 1.0, "units": -214.0 }]
}
```

It's a form of its own, kept even while its units are zero, so a drag through zero never
turns it into a bare fraction, and a length saved as one key reads and writes the same
bytes as before. Limits and the aspect lock work on what it resolves to, as on any size.
Every edit that moves or resizes a mixed axis keeps its fraction and puts the change on
its units: a drag, a nudge, a resize from a handle, a change of anchor, and grouping or
moving into a group. An align zeroes both terms on its axis and keeps the form. Fill and
Fit replace it with a bare fraction. The item goes on following its
parent the same way. The inspector's unit choice is Units, Percent or Both, and a switch
keeps the length where it is: units or a fraction gaining the other term starts it at
zero, and Both shows the percentage and the units as two numbers. Convert to Canvas
doesn't write it, since a converted layout is fractions of the window and nothing more.

A group can stack its children: `"stack"` on the group item lays them out one after
another along `"axis"` (`"x"` or `"y"`), with `"gap"` units between neighbours,
`"justify"` placing the run along the axis and `"align"` placing each child across it,
each `"start"`, `"center"` or `"end"`, and `"between"` for `"justify"` too
(`crates/rox-canvas/src/stack.rs`). `"padding"` keeps the children in from the group's
edges by units per side, left, top, right, bottom, and `"reverse": true` runs them from
the far end, the first child there, so `"start"` is that end. Fields left out take a
column from the start with no gap, no padding and no reversal, and a stack that doesn't
parse reads as none.

A stacked child carries three fields of its own on its place, each ignored outside a
stack: `"grow"`, its weight in the room the stack has left along the axis, `"margin"`,
units before and after it along the axis, and `"align_self"`, where it sits across in
place of the stack's `"align"`. They live on the place because they're more of what the
place already says, where the box goes and how big, and because a stack already reads
each child's place, so nothing new has to be threaded through the editor or a case. A
card whose cover grows square into whatever its lines, seek bar, buttons and volume
leave, with margins for the air between them:

```json
{
  "id": "card",
  "place": { "size": [{ "stage": 1.0 }, { "stage": 1.0 }] },
  "stack": { "axis": "y", "gap": 0.0, "align": "center", "justify": "center", "padding": [20.0, 20.0, 20.0, 20.0] },
  "content": { "kind": "group", "items": [
    { "id": "cover", "place": { "size": [{ "stage": 0.8, "units": 40.0 }, { "units": 0.0 }], "max_size": [540.0, 540.0], "aspect": 1.0, "grow": 1.0, "margin": [0.0, 12.0] }, "content": { "kind": "image", "asset": "cover" } },
    { "id": "title", "place": { "size": [{ "stage": 1.0 }, { "units": 38.0 }], "margin": [6.0, 4.0] }, "content": { "kind": "text", "text": "%title%", "size": 26.0, "color": "text" } },
    { "id": "seek", "place": { "size": [{ "stage": 1.0, "units": 16.0 }, { "units": 30.0 }], "max_size": [480.0, null], "margin": [0.0, 6.0] }, "content": { "kind": "image", "asset": "seek" } }
  ] }
}
```

The stack decides where each child's box goes and, for one that grows, how long it is.
Every child keeps its own size, limits and aspect against the box inside the group's
padding, so a fraction along the axis is a fraction of that box and not of what's left.
A margin adds to the gap on its side rather than collapsing into it, the way flex items'
margins do, and a child that takes no room takes no margin. The run's length is every
child's length and margins plus the gaps. When it's shorter than the box, the room left
goes to the children that grow, by weight: a child's own size along the axis is the base
it grows from, and its limits still hold, so one that reaches its maximum keeps it and
hands the rest round the others. A child with an aspect grows into the largest box of its
shape that fits both the length it's offered and the space across its own sizes give it,
so a square cover is as large as the card's height and width both allow, capped by its
maximum. Whatever no grower takes goes to `"justify"`, which places the run as before;
`"between"` shares it out into the gaps, the first child at the start and the last at the
end, and with one child or nothing left over reads as `"start"`. With growth there's
nothing left for `"between"` unless every grower stopped short. Nothing grows when the
run is already longer than the box, and nothing shrinks: such a run runs past it, and
the group's inspector says by how many units. The box's top-left goes to the child's cell
whatever its anchor, and the child's own x and y then move it from there, as do its
routes and sway on `x` and `y`. Depth, turns and scale don't take room, so a pulse on a
child's scale never shifts its neighbours, and z order and perspective are as for any
group: the stack lays out the flat boxes before anything is projected
(`project::child_frames`, the cell on `Frame` with its size, which `project::box_size`
reads in place of the child's own).

A child switched off takes no room, no gap and no margin. Off design mode a child whose
case hides it gives its room up over the same ease its fade takes, sitting in the middle
of the share it has left, so its neighbours glide closed while it fades and open again as
it comes back (`crates/rox/src/canvas/stack.rs`, a second set of fades kept for room). A
grower fading out keeps its grown box and takes a share of its room by its presence. In
design mode every child that's switched on keeps its room whatever its case, so a hidden
one draws as a ghost in its own slot and the layout holds still while it's edited.

A stack can size its group to what it holds: `"hug"` names the sides that follow the
children, `"along"` the axis, `"across"` the other one, or `"both"`, and left out it
hugs nothing and isn't written. Along the axis the group takes the run, its children's
lengths, margins and gaps, and across it takes its widest child, each plus the padding and
held to the group's own limits. The run counts each child by its presence, so a hugging
group shrinks over the same fade a hidden child gives its room up over, and its
neighbours in an outer stack close up with it. A child sized as a fraction of a hugging
group along a hugged side would size the group by itself, so that fraction counts as
nothing there and only a mixed length's units remain; nothing grows into a hugged side
either. A column that keeps hidden lines' room until it's told to hug:

```json
{ "id": "controls", "stack": { "axis": "y", "align": "center", "hug": "along" } }
```

Inside a stack the hugged size is the child's entry (`stack::hugged`). A hugging group
no stack places sits where its anchor would put a box of that size
(`stack::hug_frame`), and the live canvas measures it over what its saved copy holds,
since a case's placed copy holds nothing (`crates/rox/src/canvas/stack.rs`). The
inspector shows a hugged side's width or height as following its items, with its limits
still settable, notes a child's fraction of a hugged side as counting for nothing, and
carries the choice as Fit to Items among the stack's rows.

In the editor a drag along a stack's axis reorders: the child takes the slot past every
sibling whose middle its own has crossed, and its offset along the axis stays as it was.
A reversed stack reads the drag against the list, so the slot still follows the pointer.
Across the axis the drag moves its offset, with snapping only across. A set dragged in a
stack doesn't reorder and moves only across. Arrow keys nudge the offset on both axes. A
resize changes only the size and leaves the stack to move the box, and a side no handle
moved keeps its length as saved. On a child that grows, the stack sets its length along
the axis, and both sides for one with an aspect, so the handles that would move those
sides are greyed and their tooltip says why. A change of anchor moves nothing, and the
aligns along the axis, Fill and Fit are off with a tooltip saying why (the stack sizes a
child along its axis, Grow is how a child fills there, and a hugging stack has no size of
its own to fill), as are the set's
aligns and distribute along it. Switching a stack on puts every child's x and y back to
zero so the stack alone places them, and switching it off re-places each child where the
stack had it, a grown child at its grown size. An item moved into a stack, lifted into
one by an ungroup, or a group made from stacked siblings starts with zero offsets in the
first one's slot. The group's inspector carries the stack's switch and its rows, padding,
`"between"` and the reversal among them, and a stacked child's rows say its x and y are
offsets and carry Grow, Margin and its own Alignment. Each choice there is its own undo
step.

The editor can hold several items at once. The selection is one ordered set on the panel
(`Selection`, `crates/rox/src/canvas/selection.rs`), and the last item picked is its
primary: the inspector's single-item rows, the handles and Step Out read the primary, so
a selection of one behaves as it always has. A selection lives inside one parent, the
stage or one group, since a set drags, aligns and reorders in one parent's units and one
paint order. Picking an item under another parent starts a new selection with it.

- On the stage, Shift or Ctrl (Cmd on macOS) adds an item to the set or takes it out.
  Both work there, since the stage has no row order to take a run along. Under a
  modifier the press picks at the set's own level, so a set inside a group grows from
  the stage.
- A plain press on what's selected, or on something inside it, leaves the selection as
  it is, so a drag from it moves what's selected: a nested child once it's picked, or the
  whole set when the press lands on one of several. Only letting go without moving (4
  pixels) steps the selection, one group further in on a second press at the same spot
  and round to the outermost from the innermost, and on one of a set it leaves just that
  one. A plain press anywhere else picks the outermost group under it at once and drags
  that (`selection::press`).
- In the inspector's tree the list modifiers apply, as in rox's lists: Shift takes the
  run of siblings from the primary to the row, Ctrl or Cmd toggles a row, both add the
  run to what's held. Every selected row is lit.
- A drag on empty stage draws a marquee that picks every unlocked item whose projected
  quad it touches, tested against the real quad by separating axes, so a tilted item
  counts only where it draws. Touch rather than enclose: a marquee only starts on empty
  stage, and a stage of large or tilted items leaves little room to start outside one.
  A plain marquee picks among the stage's own items; under a modifier it adds to the set
  among the set's siblings.
- Select All (`canvas_select_all`, Ctrl+A, Cmd+A on macOS) takes every item in the
  primary's parent, or on the stage with nothing selected. Escape clears a set of
  several, and still steps out to the group from a single item. During a drag it
  cancels the drag instead.

A set moves together in a drag, each item by the same distance on screen at its own
depth and each axis in its own unit, so a fractional item writes a fraction and one in
units writes units. The arrow keys nudge every item in the set, and Delete removes them
all. Group wraps the set in one new group whose box is the one around their boxes before
any turn, at the depth of the one nearest the viewer, with every child re-placed so
nothing moves on screen (`edit::group_many`). Ungroup lifts every group in the set. The
order tools move the set through its siblings' paint order together and keep its own
order, changing only the depths that have to change (`selection::reordered`). Locked
items in a set don't move. Each of these is one undo step. The set draws each item's
outline and a box around them all, with the resize and turn handles hidden: a set
doesn't resize or turn. The canvas has no copy, paste or duplicate for one item, so
there's none for a set either.

With two or more selected, the six align tools line the set up to its own bounds: left
edges on the leftmost, middles on the middle of the span, and so on, by the same box
before any turn the single-item tools use. With three or more, Distribute Horizontally
and Distribute Vertically make the gaps between neighbours equal, neighbours taken in the
order of their middles and the two outermost staying put. That's by gaps rather than by
middles because items of different sizes read as evenly spaced when the space between
them is even. Only positions move, a fractional axis written back as a fraction. With one
item selected the tools keep their meaning against its parent's box, and every tool's
tooltip says which it's using: the stage, the group, or the selection's bounds.

The inspector for a set shows the count, then the same headings the single-item
inspector uses where they apply: Arrange holds the anchor, the aligns and distributes and
the order tools, and Look the opacity and whether the items are visible. The anchor, the
opacity and the visibility are the three rows the items share in the same sense. Where the items differ the row says Mixed, and an edit on it goes to every
item as one undo step, a slider drag merging into one. Changing the anchor keeps each item
where it is. Position and size rows stay hidden, since each item keeps its own units or
fractions and no one number stands for all of them. Group, Ungroup (while a group is in
the set) and Delete follow. Selection is editor state and never saved or undone.

### Adding and the editor's menus

The inspector header's + opens Add to Canvas (`menus::open_add_menu`,
`crates/rox/src/panels/canvas/menus.rs`). It lists the built-in panels under the catalog's
headings, then Add-on Panels (Plugins and Renderers), then Canvas Items (Image, Text,
Shader, Render Target, Empty Grid, Group) and Saved (Presets and Objects). A panel picked
there comes in a new grid item named after it, in the middle of the stage, stepped off any
item already sitting on that spot (`adding::put`). Picked from a right-click on the
stage, the same item centres on the pointer. When the selected item is an empty grid, a
panel picked from the header's + fills it instead (`adding::fills_selected`). A right-click
or a + always makes a new item where it was asked.

New items take names from what they hold: a panel's tab name, an image's file without
its extension, a target's renderer, and Grid, Group, Shader or Text for the rest
(`adding::name_for`). An empty grid named Grid, named for a panel kind or not named at
all takes the name of the panel put in it, so a grid refilled after its panel closed
follows the new one. A name the user typed stays.

In design mode an empty grid or an empty group shows a + in its middle. The grid's opens a
panel picker that fills it. The group's opens Add to Canvas, and whatever is picked goes
inside the group. An empty group has no children to draw around, so in design mode it
draws its own box, the size its place gives it, and that box carries the +
(`place.rs`, the Group arm). Outside design mode an empty group still draws nothing.

In design mode the canvas takes every right press on its stage, grids included, ahead of
the grid's own docks: a right press there opens the item's menu, and one on empty stage
opens the stage's (`menus::right_press`). A left press inside a grid still reaches its
panel. A grid that holds another canvas passes both on, so the inner canvas answers for
its own items. The label strip over each item opens the same item menu on a right press,
and so does a row in the inspector's item list.

The item menu heads with the item's name. A grid lists a submenu per panel it holds,
headed "X Panel" and filled with that panel's own menu, then Change Panel and Add Tab (or
Choose Panel while it's empty). That panel menu leaves out Add Panel, since Add Tab and
Add to Canvas cover it and name the grid (`workspace::GridMenu`). An image offers Change Image, a text item Edit Text, a
render target Renderer and a group Ungroup. Every item then has Rename, Hide, Lock,
Arrange (the six aligns, Fill, Fit and the order tools), Group, Export Object and Delete,
with the chords read from the keymap. Below them sit Add, the canvas's own rows under
Canvas Panel, and its host's rows when it's in a Drawer or another arrangement. From an
inspector row the menu stops at Delete. With several items selected it offers Arrange,
Group and Delete for the set. The stage menu holds Show Inspector while the inspector is
closed, Add, Select All, Canvas Panel and the host's rows. The inspector header's menu
button opens Canvas Panel and the host's rows on their own, and the canvas tab's menu
starts with Edit Canvas, which clears the selection and shows the canvas's own inspector.

Each panel's menu heads with the name its tab shows: the custom title, else a name the
panel gives for itself (a renderer panel's renderer, a source browser's source) through
`PanelSettings::default_title`, else its kind.

A text item whose pattern reads empty, `%title%` with nothing playing for one, shows its
pattern faintly in design mode so it can be found and picked (`text::in_design`).

`rox_canvas` does the placing. An item's transform is its parent frame's times its own,
and it turns and scales about its pivot whatever its anchor. A point at depth `z`
scales by `focal / (focal - z)` about the view centre. Siblings paint back to front by
depth, with no depth buffer, so the order the panel adds its children is the whole
depth story. A group takes one slot in its parent's order at its own depth and lays its
children out inside it under its transform.

Live UI is flat. A grid's centre is projected through every parent, and its box is
drawn screen-aligned at its own size: its rotation and scale are stored and unused,
since a live panel can't be drawn tilted. Images take real perspective through
`paint_image_quad`. An image decodes off the UI thread from the asset store, and the
header is read first so an image over the pixel cap (`MAX_PIXELS`, `MAX_SIDE` in
`crates/rox/src/canvas/image.rs`) is refused before its body is decoded. A missing
image shows as a dashed outline with its asset id, only in design mode.

An image can be nine-sliced: `"slice": [left, top, right, bottom]` in its content, insets
in the image's own pixels. The cut (`crates/rox/src/canvas/slice.rs`) keeps the corners at
their size, stretches the edges along their side and the middle both ways, and a sliced
image fills its box whatever its fit. An inset draws as that many of the item's units,
so a corner follows the item's scale and the stage's and never the stretch. A box
smaller than two corners side by side shrinks every inset by the same factor, so the
corners keep their shape and meet, and insets that pass the image are given back in
proportion, leaving a texel between them to stretch. The face's sixteen grid points are
projected once (`rox_canvas::project_points`) and each patch is its own quad from those
shared corners, sampling its own texels through `Window::paint_image_patch`. That's the
gpui patch `e7-image-patch-inner-edges.patch`: a polychrome sprite fades its alpha over
the half pixel inside each side, which on a seam between two patches leaves a faint line
wherever the seam misses a pixel boundary, and on a tilted face it always does. A patch
draws the sides it shares hard, so each pixel along a seam is covered once. Each sampler
clamps to its own patch's texels, so the edge texels of neighbouring patches don't blend
across a seam. The preview of the picture the item draws now, its case's or its own,
with the cut drawn over it sits under the four inset fields in the inspector, and each inset is one undo step. The weight line counts items,
not quads, so a sliced image weighs what any image does.

The weight line (`cost::tally`) sits under the item list. An empty canvas says so and
points at the add button. Otherwise it reads "Draws 4 items: 2 panel grids, 1 of them
moving, nested 1 level deep", naming only the counts that aren't zero: panel grids and how
many move, shader items, panels drawing through a shader and the nesting depth. The
warnings at the limits follow it as before.

An item can follow a piece of state from the table Custom Controls picks from (`STATES`
in `crates/rox-panel-api/src/buttons.rs`). It names one state id, and for each of that
state's cases it can say whether it shows and an opacity that multiplies its own. An
image can take another asset in a case and a text item another color. A case with no
entry draws the item as it is. A state id or a case id the build doesn't have changes
nothing, so a canvas from a newer build draws those items as if they followed nothing.
The ids are kept as saved. A hidden case takes the item out of the click walk at once and
off the stage once its fade is done (below), and a group's children go with it. The
case's opacity rides the same product
a route's does, so it reaches a group's children and composes with routes and with the
Rest setting. A shader item's opacity doesn't reach its quad, so a shader takes only the
hiding. In design mode a hidden item draws as a ghost at a quarter of its opacity and can
still be picked, and the inspector can preview any case on the selected item while
playback stays as it is. The preview is editor state and never saved.

The states are read once per render, and the playing track's marks only while an item
follows the favourite, through the same mark cache Custom Controls holds. The canvas
watches what Custom Controls watches (the player, the scrobbler, the presence service,
the EQ and the library's mark events) plus the library itself, whose watch switch
notifies without an event. It redraws only when a followed state's case moves, since the
player notifies on every command and state change. A command run from a click looks at the cases again
once its flip has landed. A canvas where nothing follows a state reads none of it and
redraws for none of it. A case's image is an asset in the store like the
item's own: an object exports it with the item, and placing rewrites it to the store's id.

A canvas item can also follow states only a canvas can read, which Custom Controls
doesn't offer (`CANVAS_STATES` in `crates/rox/src/canvas/states.rs`). The inspector's
picker lists every state under four headings: Player, Playing Track, Canvas and App.

- `track.` and the name of each placeholder a text item fills (`track.title`,
  `track.artist`, `track.albumartist`, `track.album`, `track.track`, `track.year`,
  `track.genre`, `track.station`, `track.source`, `track.format`), each `empty` or
  `present`. A field is empty exactly when its placeholder alone renders nothing
  (`text::renders_empty`): the same values and the same trim a text item's hole closes
  on, so a tag of spaces is empty and nothing playing leaves every field empty. The
  canvas holds the playing track's values for these as it does for its text, dropped on
  a new track or a library update, so a field's case moves with the track and with a tag
  edit to it.
- `player.art`, `present` or `none`: whether the playing track has a cover, as the
  workspace's now-playing art service reads it (`NowPlayingArt::has_art` in
  `crates/rox-services/src/backdrop.rs`), the same read the backdrop and the song colors
  take: the front cover, embedded or a folder image. The read runs off the UI thread when
  the track changes, and until it lands the state keeps the previous track's case, the
  way a Cover panel keeps its slide up while it loads. A track with art after one without
  reads `none` for the length of the read and turns `present` with the cover. Nothing
  playing is `none`, and the blink between two tracks holds. The canvas observes the
  service, so a landed read redraws only when the case moved.
- `canvas.shape`, `wide` or `tall`: the canvas's own box, not the window's, so a canvas
  docked among other panels reads its own shape. It turns tall below 0.943 width over
  height and wide above 1.06, and between the two keeps the case it had, so a window
  dragged across square turns once and a few pixels never flip it back. A canvas with no
  case yet splits at square. The shape is read on the render a resize draws anyway, so a
  resize asks for no frames of its own.

A text item whose line renders empty draws nothing, but it keeps its room in a stack: a
line like `%album% - %year%` isn't empty with no album. Following the field's state gives
the room up, as any hidden case does:

```json
{ "id": "album", "state": "track.album",
  "cases": [{ "when": "empty", "visible": false }],
  "content": { "kind": "text", "text": "%album% - %year%", "size": 15, "color": "text_dim" } }
```

A case can also move its item. `place` on a case holds any of a place's fields
(`anchor`, `position`, `size`, `min_size`, `max_size`, `aspect`, `rotation`, `scale`,
`pivot`),
each standing in for the item's own while that case is drawn, and `stack` on a group's
case lays its children out that way in that case, whether the group stacks or not. An
`aspect` of 0 unlocks a locked item in that case. A case with neither draws as it always
did and writes nothing new, and one that doesn't parse costs only the place or the stack
(`PlaceOverride` in `crates/rox-canvas/src/place.rs`, `Case` in `state.rs`). This is how
a look rearranges for a tall canvas without a second copy of anything: each item that
moves follows `canvas.shape`, and its `tall` case gives it a place, a group a stack, or
both. A deck that sits on the left as a column and goes across the top as a row:

```json
{ "id": "card", "state": "canvas.shape",
  "place": { "anchor": "left", "position": [24, 0, 0],
             "size": [{ "stage": 0.32, "units": -48 }, { "stage": 1, "units": -48 }] },
  "stack": { "axis": "y", "gap": 16, "align": "center", "justify": "center" },
  "cases": [{ "when": "tall",
              "place": { "anchor": "top", "position": [0, 24, 0],
                         "size": [{ "stage": 1, "units": -48 }, { "stage": 0.36, "units": -48 }] },
              "stack": { "axis": "x", "gap": 24, "align": "center", "justify": "start" } }],
  "content": { "kind": "group", "items": [] } }
```

A case's place and stack cut, whatever the ease: a place that glided would trail a
window being dragged. An item following `canvas.shape` that leaves `ease` out cuts its
look too, and so does its room in a stack. A grid a case moves is the same grid, its dock
held by item id through any change of case, so its panels keep their state, a library its
scroll and selection. Its splits refit on the settle pass a resize gets, which a change
of case asks for too when the canvas has a case that moves something.

In the editor every item is measured and edited where its case draws it
(`states::drawn`, `states::edit_drawn`). An edit to a place or a stack, from a drag, a
resize, the arrow keys, an align or the inspector's rows, lands in the case it was drawn
in when that case already moves the item or the inspector previews it, and on the item
otherwise; everything else the edit changes lands as it always did. Previewing a
`canvas.shape` case previews it on every item that follows the shape, selected or not,
since a layout is the whole canvas's, so a look's tall arrangement is laid out in a wide
window by previewing Tall and moving things. Each case block says whether the case has a
place of its own, and on a group a stack of its own, with a reset back to the item's.
Grouping, ungrouping or moving an item into a group re-expresses the place it's drawn at;
a place another of its cases gives it keeps the old parent's frame.

A change of case eases (`crates/rox/src/canvas/fades.rs`). The canvas keeps each drawn
item's last case, and when it moves the item eases from the look it showed to the new one
over 180 ms with a smoothstep (`fades::EASE`), or over its own `ease` in milliseconds,
held to 5000. An item following the theme (`app.theme`) that leaves `ease` out takes the
look's theme ease instead, 350 ms unless the look's `theme_ease` says otherwise (see
Workspaces), so it lands with the panels and the role-coloured text. `"ease": 0` keeps the
cut, for an item where a hard switch is the point. An item that leaves it out writes
nothing new:

```json
{ "id": "play-body", "state": "player.playback", "ease": 250,
  "cases": [{ "when": "playing", "asset": "gel_green" }],
  "content": { "kind": "image", "asset": "gel_aqua", "fit": "contain" } }
```

Opacity blends and a text color blends. Two images crossfade as two draws of the item,
each with its own fit and nine-slice cut, since a case's image has its own size in texels.
The incoming picture draws at the ease's weight `t` and the outgoing one under it at
`(1 - t) / (1 - t * b)`, `b` the incoming picture's alpha where the outgoing one shows
(`fades::mix_draws`). Per pixel that's the true mix of the two, each composited alone. One
opacity per draw can't follow `b` pixel by pixel, so each picture is measured once as it
decodes into a 32 by 32 grid of mean alpha over its own extent (`fades::Coverage`), and
the grids laid cell on cell give the incoming picture's alpha averaged over the outgoing
one's coverage. That stands in for `b`. Two opaque pictures of one shape have it at 1, so
the outgoing picture draws whole under the incoming one at `t`, the exact mix over the
whole ease: Aero's sky, day to night, sits on the true mix at every step, where drawing
the new picture in over the first half had it at its night value by the middle, 82 RGB
levels off the mix there. Pictures that share nothing have it at 0 and each draws at its
share, also exact. Two panes of one even alpha have it at that alpha, the true mix again.
Between those the pair is close. It neither dips at the middle nor holds the outgoing
picture whole to cut it at the end, which drawing it whole under every pair would do where
the shapes differ: an outgoing picture half under the incoming one keeps at least four
fifths of its density where the two lie together and is under a tenth of its draw by the
last twentieth of the ease. Run through the arithmetic with Aero's own texels (the sky
day to night, the left pane's glass, a gel button's center going from clear to green), the
draws land on the true mix for the sky and within 0.6 RGB levels of it for the pane and
3.7 for the gel at the run's tenth, quarter, middle, three quarters and nine tenths.
Before, the gel was 65.8 levels off at the middle. An exact mix everywhere would need the
lower draw to read the upper picture's alpha pixel by pixel, a quad that samples both
images, which the image path doesn't have. The top picture keeps the item's
animation clock. A case that hides the item fades it out, and the
item leaves the click walk as the fade starts: its shape passes the pointer, and a grid's
panels sit under an occluding blocker for the length of the fade. A case that shows it
takes the pointer at once and fades in. A change that lands mid-fade carries on from the
opacity it had reached and from the mix of images and colors it showed, which fades out
as the new look comes in, so a second theme switch turns the scenery back without a step.
A canvas opens on its cases as they are: an item drawn for the
first time, or again after its group hid it, cuts.

A grid and a render target ease only their opacity, since a case gives neither an image
and a grid can't crossfade two layouts. A shader item cuts, since its quad takes no
opacity. Design mode, the inspector's previews and Reduce Motion cut as before. A fade asks
for frames only while it runs, and every item one change moves starts its fade in the same
render, so a theme switch is one burst of frames, not one per item.

A theme switch eases the app's palette (see Workspaces), so the panels inside a grid fade
with every other panel in the window, and a text color named by a role reads the palette
as it paints that frame (`palette::eased`), so it fades with them. With the theme cases
left on the look's theme ease, panes, rows and scenery move as one, and role-coloured
text turns over with the rest of the ink. A grid needs
nothing of its own for this: its dock renders cached, and the palette's pump refreshes the
window on every step, which re-renders cached views too, the last step included, so no
grid keeps a frame of the old theme. A waveform's role-linked bar colors and the
backdrop's Milkdrop grade read the eased palette too, and the gpui-component tokens a
fade can see are projected from it: the active tab's label, the primary fill on a linked
swatch, a selected or hovered button, a focused field's caret, a disabled field and a link.
The projected foregrounds (labels, carets, links, scrollbar thumbs) are read from ink
roles and the projected fills from ground roles, so they keep to the same two curves. The
stock baseline's light or dark pick, which sets which way a ghost button's hover shades,
flips inside the ink's turn (see Workspaces). What still lands at once: the stock text
selection color, seen only while text is selected; the tokens of widgets rox doesn't use;
and the colors a render target is sent, which are where the ease will land, sent once.

An item a click command covers can also carry a `hover` look, for while the pointer is
over it, and a `pressed` look, for while a left press that landed on it is held and the
pointer is still over it (`crates/rox/src/canvas/looks.rs`). The command can be its own or
a group's around it: the click walk runs the nearest command in the item's chain, and the
looks follow the click, so hovering a group with a command shows the look on every item
inside it that has no command of its own. A child with its own command is a button of its
own and shows its looks only when it's the one hovered. A look holds what a case can change
but whether the item shows, since a hover that hid its item would lose the pointer: an
opacity that multiplies, and an image or a text color in place of the one its case gives.
Each is optional, saved only when it changes something, and one that doesn't parse costs
only itself:

```json
{ "id": "play", "action": "toggle_playback",
  "hover": { "opacity": 0.9, "asset": "play-lit" },
  "pressed": { "asset": "play-down" },
  "content": { "kind": "image", "asset": "play" } }
```

The looks go on top of whichever case is active, the pressed look's over the hover
look's, so a pressed look that leaves the image alone keeps the hover's. A case can carry
its own `hover` and `pressed`, which stand in for the item's while that case is drawn, so
a button whose body turns green while playing can light a green body under the pointer.
A case with no look of its own keeps the item's. A button is one group:

```json
{ "id": "play", "action": "toggle_playback", "content": { "kind": "group", "items": [
    { "id": "play-body", "state": "player.playback",
      "hover": { "asset": "gel_aqua_lit" }, "pressed": { "asset": "gel_aqua_down" },
      "cases": [{ "when": "playing", "asset": "gel_green",
                  "hover": { "asset": "gel_green_lit" }, "pressed": { "asset": "gel_green_down" } }],
      "hit": "picture",
      "content": { "kind": "image", "asset": "gel_aqua", "fit": "contain" } },
    { "id": "play-glyph", "hit": false, "state": "player.playback",
      "cases": [{ "when": "playing", "asset": "glyph_pause" }],
      "content": { "kind": "image", "asset": "glyph_play", "fit": "contain" } } ] } }
```

The looks name no other item: a look on a group naming its children by id would break
when placing an object renames them, so each item carries its own look and the group's
command decides when it shows. They show off design mode only, and only on what the click
walk would run (`hit`): the front item under the pointer, by its projected corners so a
tilted item hovers only inside its quad, or the nearest group around it that has a
command, with everything that group covers. A render target that takes the pointer
has no command over it, so it never shows one. The pointer leaving the window clears
them, through gpui's exit event, which the click layer also uses to tell a render target
the pointer has gone. Only the pointer hovers: there's no keyboard focus on canvas items.
Each look eases in and out over 140 ms with a smoothstep. Opacity and a color blend, and
an image crossfades in over what the case draws, the same way a case change does. A canvas asks for frames only while an ease runs: in
a debug build in a headless sway, a hover drew 9 frames in 800 ms and none in the 1.5 s
before or after it. Under Reduce Motion (below) a look lands in the frame its pointer
moved, with no ease and no frames after (`Looks::shown`).

An item says where it takes the pointer with `hit`. Left out, it takes its whole box, as
every item has. `false` lets the pointer through to whatever is behind it, as if the item
weren't there: a glyph over a button's body passes the pointer to the body, and the
group's command covers the body as before. Where nothing else of the group lies behind,
the pointer goes on past the group. `false` on a group lets the pointer through every item
inside it. `"picture"` takes it only where an image item draws at least half opaque
(`image::Picture`): the pointer's point is mapped back through the projected face with the
same inverse `unit_point` gives a render target, then through the fit's crop or the
nine-slice cut to one texel, whose alpha decides. It's one texel read per image under the
pointer per move, from the decoded copy the image keeps, on the frame showing now. During
a crossfade either picture counts. A hover or pressed look doesn't move it: the hit reads
the picture the case shows at rest, so a lit copy's glow can't hold a hover past the edge
the pointer came in at. An image still decoding takes nothing. Anything but an
image reads `"picture"` as its box, and a grid ignores `hit`, since its panels take their
own input. Design mode picks every item by its box whatever it says.

In design mode the inspector shows a While Hovered and a While Pressed block on an item a
command covers, with the case block's opacity slider and image or color picker, and an
eye that previews the look on the canvas as the case eye does. Each case block that shows
its item carries the same two blocks for the case's own looks, as While Hovered in This
Case and While Pressed in This Case, each with an eye that previews that case under that
look. A Takes the Pointer row picks Whole box, Lets it through, or on an image Its
picture. An item that follows a state has a Case Change row under its
state: the default, a cut, or 100, 250, 500 or 1000 ms, and a length a file holds outside
those shows as it is. Each edit is one undo step, and a slider drag merges into one. A
look edited back to changing nothing is dropped, and a case left with nothing goes with
it. Asset collection and rewriting walk the looks' images with the cases', the cases' own
looks included (`assets`, `assets_mut`), so an object exports them and placing rewrites
them.

A canvas's routes drive `<item id>.<property>` targets: opacity and scale take a share of
the item's own setting, a position or rotation axis a share of its sway. Music routes
follow playback through the canvas's Rest or Hold setting (`crates/rox/src/canvas/routes.rs`).
A time route follows the canvas's own clock instead, which starts at the canvas's first
render and is never the wall clock or the playing position (`Motion::clock`). It applies
at full weight whatever playback does. The canvas is the one host that reads time routes,
so only its route rows offer Time.

Every route on one field of one item counts (`Lives::apply`). Sway shares add, so a time
route and a music route on `bubble.y` move it by both, and one sway serves both: with a
1250 unit rise as the sway, a music nudge of 40 units is a span to `0.032`. Opacity and
scale shares multiply, and each holds at zero, since a share under it means nothing there.
The opacity product stops where the item reaches full, once every route has applied
(`Lives::finish`), so the order the routes are listed in doesn't change the picture. Music
routes compose first and ease to and from rest as one, then the time routes compose over
that eased pose. Paused, the music's part eases away under Rest and the drift carries on;
under Hold the held music pose stays under the drift. A frame with a music route moving
asks for the next at once, so the pacing below only runs when time is all that's left.
Under Reduce Motion each time route rests as below and the music's part keeps moving on
top of it. Position and rotation spans are signed, so `"from": -1.0, "to": 1.0` on a
time route swings round home instead of sitting half its sway off to one side. A canvas with a time route switched on keeps drawing while it's drawn, and
stops when gpui stops rendering it, a hidden tab or a hidden window, the same thing that
pauses a render target. The inspector's weight line says in words that the canvas keeps
drawing while it shows and that this costs power, or that Reduce Motion is holding it
still (`cost::animates`).

Motion that only time drives is paced (`crates/rox/src/canvas/pace.rs`). A frame where a
time route moved something compares every item's projected corners and routed opacity
with the frame before, and wakes the canvas for the next once the fastest corner will
have moved `STEP`, one pixel, or an opacity two of 255 levels, at the speed just
measured. It never waits more than 250 ms, so a sine turning slowly is looked at again
before it picks up speed, and a saw that wraps draws its jump at once. A music route that
moves or eases, a hover ease and the pointer's parallax ask for the next frame straight
away as before, so a canvas following playback still draws every vsync. Aero's fastest
drift, the rising bubbles, comes out near 21 frames a second.

Reduce Motion is one app-wide setting, saved as `reduce_motion` and set through
`rox_core::settings::set_reduce_motion` from the Appearance page's Interface section or
the socket's `settings set reduce_motion system|on|off`. On Linux and Windows it has three
states, Follow the System, On and Off, and follows the system by default. On macOS it's
On and Off, since rox has no read of the preference there without an Objective-C bridge
it doesn't carry, and a saved System reads as Off (`SYSTEM_REPORTS_MOTION`). Linux asks
the desktop portal's Settings interface with `ReadOne` on the session bus: first
`org.freedesktop.appearance` `reduced-motion`, where a value of 1 means reduce (Plasma 6's
portal backend offers it; xdg-desktop-portal 1.20 doesn't standardize it), then GNOME's
`org.gnome.desktop.interface` `enable-animations`. Windows reads the Show Animations switch,
`SPI_GETCLIENTAREAANIMATION`. Both run at startup and again whenever a workspace window
comes to the front (`crates/rox/src/integrations/motion.rs`). No bus, no portal, or no
backend offering either key reads as no preference, logged at debug only.

While it holds, every time route rests (`routes::at_rest`). Each wave sits where its cycle
starts, at its own phase, so the canvas shows the picture it opens on, staggered as its
author set the phases. An opacity route takes the brighter of that and its wave's middle,
so nothing a fade carries is held invisible: Aero's bubbles pair a rising saw with a
triangle fade from 0, and a bubble whose phase sits near the start of its cycle would
otherwise rest unseen. A canvas whose only motion is time then asks for no frames. Music
routes, render targets, the visualizers and Milkdrop are content and keep moving.

Outside the canvas the same switch lands every transition in its first frame through
`settings::motion_progress` and `settings::motion_length`: fades become cuts (cover art, the
window backdrops, the album-art tint, Milkdrop's play fade and tint, the overlay, waveform
morphs, fresh source rows, toasts, a Navigation's change of view), and slides become jumps (the drawer, the slide panel, the
art carousel, Smooth Follow, a flick's coast). Motion that carries meaning keeps it without
moving: the spinner steps slowly, the A-B dot and a waiting stream's mark hold at a steady
strength, and Track Info still swaps rows on its period with a cut. Decoration that would
otherwise loop stops: the spinning disc, the Track Info marquee (it truncates as with
Overflow off), the live lead-in sweep and the Welcome preview's pan. Each of these asks for
no frames while it holds. The palette sits below rox-core, so `set_reduce_motion` mirrors
the resolved value into `palette::set_still`. gpui-component's scrollbar still fades its
thumb out after scrolling, since only a patch reaches it.

Measured 2026-11-26 on a Ryzen 9 5950X with a Navi 21 Radeon, release build, a 1920x1080
window in a headless sway, design mode off, nothing playing, a canvas of 50 image items
with routes on the first N of them. `debug.frames` over 3 s, three runs each:

| Time routes | Frames in 3 s | Mean ms | Worst ms | CPU, 5 s |
|---|---|---|---|---|
| 0, at rest | 0 | | | 1.0% of a core |
| 1 | 186 | 0.73 to 0.79 | 1.49 | 5.4% |
| 10 | 185 to 186 | 0.72 to 0.84 | 1.89 | |
| 50 | 184 to 185 | 1.03 to 1.48 | 3.53 | 6.2% |

Another tree was compiling during the 50-route runs and the CPU readings. Most of the cost
is having any frame at all; each route adds little.

Aero measured the same way, its library holding 61 short test tracks, CPU over 10 s,
with the machine's load under 6, before pacing and the cached grid docks and after. The
at-rest rows span two sets of three runs:

| Aero | Frames in 3 s | Mean ms | CPU, 10 s |
|---|---|---|---|
| At rest, before | 185 to 186 | 1.98 to 2.24 | 12.5% to 14.8% of a core |
| At rest, after | 62 to 63 | 1.80 to 2.21 | 4.1% to 5.3% |
| At rest, Reduce Motion on | 0 | | 0.1% to 0.3% |
| Playing, before | 185 | 2.51 to 2.82 | 16.6% to 17.6% |
| Playing, after | 186 | 1.93 to 2.32 | 14.0% to 16.1% |

The "before" build carried frame pointers for profiling, which a stripped release build
of the same commit matched within the spread (2.04 to 2.14 ms). A frame's cost is mostly
gpui's whole-window frame rather than the canvas: in a `perf` profile of Aero at rest the
canvas's own render was 11% of the main thread, while layout, replaying every cached
view's recorded paint into the new scene, sorting it, moving element state across and the
GPU submit made up most of the rest. A canvas of one image and a grid holding only the
library cost 1.2 ms a frame where the image alone cost 0.35 ms, with the library
re-rendering nothing: its cached frame still replays every glyph.

A grid item is a dock tree of its own: one `DockArea` per item, built and gated the way
the window's dock is (the layout version and a split at the root), with the middle-drag
pop-out hook. Its tab groups are real tab groups, so they report into the workspace's
`TabHosts`, and Add Panel and focus lookups reach them. A grid emptied of its last
panel keeps one empty tab group to drop onto, and in design mode a + in its middle opens
a panel picker that fills it. Closing a grid's last panel leaves the grid where it was,
so a new pick lands in the same box. The tab group's own render draws nothing there
(`render_kept_place`), which is why the + is the canvas's, drawn in its chrome layer
over the grid. Zoom covers only the grid it
happens in. A grid's tab groups and splits paint no background of their own
(`in_nested_area` in `rox-dock`), so what shows behind a panel is the canvas items under
it, through as much of its surface as its Surface Opacity leaves. A Lyrics panel at 0%
over a Milkdrop grid shows the visualizer with the app's surfaces fully opaque. A panel
that paints no surface at all (Spacer, Transport, Theme Toggle, Menu, Window Controls)
shows the items behind it on a canvas. Each grid's dump sits in its item's `dock` value inside the canvas's
`info.panel`, never in `PanelState.children`: the dock's restore builds every child
before handing a panel its state, so children there would be built twice. A dump that
doesn't restore keeps its item as saved. The dump walkers (shader sources, shader
wearing, stripping, scrubbing, plugin owners) recurse every object and array, so they
reach a grid inside a canvas with no change. A grid's own layout events go to the
workspace's debounced save, since the canvas emits none of its own. Its dock renders as a
cached view (`grid_element`), so a frame the canvas draws for items that moved replays a
grid that didn't. It re-renders when its box or the mask over it changes, when it or
anything inside it notifies, or on a window refresh.

Canvases nest: a canvas panel can sit in a grid inside another canvas, and it projects its
own items inside its bounds under its own camera. Canvases inside grids and groups inside
groups count together against `rox_canvas::MAX_DEPTH` (8), which bounds how deep reading,
building and drawing recurse and how deep a saved layout's JSON nests. Canvases alone
also count against `rox_canvas::MAX_CANVAS_DEPTH` (4), since each one is a panel with
docks of its own, where a group only hands its children a frame. A group or a
canvas-holding grid past either is kept as saved and not built, so a hand-edited layout
can't recurse (`canvas::Depth` carries both counts through a grid's restore). A canvas in
an arrangement's slot also counts against `composite::MAX_NESTING`.
`Workspace::docks` is the window's dock followed by every dock a canvas in it hosts,
nested ones and ones in an arrangement's slot included. Focus Search and the control socket's Milkdrop lookup walk it,
and the Composition view lists each grid under its canvas.

## Reference

The dock is the vendored `crates/rox-dock`: `panel.rs` (the `Panel` / `PanelView`
traits, the registry), `state.rs` (`DockAreaState`, `PanelState`, `PanelInfo`),
`closed.rs` (`Closed`, the seat capture and the restore). The app
wires it in `crates/rox/src/workspace.rs` (the layout tree, persist and restore, the
menus and the convert), `crates/rox/src/workspace/menubar.rs` (the bar and its design
mode toggle), `crates/rox/src/workspace/closed.rs` (the closed-panel list and
`reopen_closed_panel`), `crates/rox/src/composition_window.rs` (the Composition view and
window, its cross and the `LayoutTree` context),
`crates/rox-panel-api/src/panel.rs` (`PanelChrome`, `AppState`, `pop_out`,
`PopoutHost`, `themed`), `crates/rox-panel-api/src/library_wait.rs` (`face`, `LibraryWait`, the
folder prompt), `crates/rox/src/panel_settings.rs` (the customize windows),
`crates/rox-core/src/settings.rs` (`NamedLayout`, `WorkspaceBundle`, `Asset`,
`ShaderAsset`), `crates/rox-design/src/palette.rs` (`PanelTheme`, `LetterCase`, the eased
theme switch and `theme_ease`), `patches/gpui/g5-text-case.patch` (`TextCase`, the case
at layout and its offset map), and
`crates/rox/src/workspaces.rs` (store, import, the stage before apply, `apply_look`,
`presets_elsewhere`, the version 1 folder migration, `refresh_shipped`), whose
`workspaces/refresh.rs` holds the shipped layouts' fingerprints, `refresh` and
`merge_dump`, with `shipped_history.json` beside it. Workspace files span
`crates/rox-core/src/settings/roxw.rs` (the archive, `upgrade`, `read_v1`, `read_preview`),
`crates/rox-package/src/preview.rs` (a screenshot's rules), `crates/rox/src/previews.rs`
(the strip, the viewer and `capture_look`),
`crates/rox-core/src/settings/assets.rs` (the asset store, `swap_in`, `rev`),
`crates/rox-core/src/settings/live_look.rs` (own writes, the last good look),
`crates/rox-core/src/settings/icons.rs` (an icon replacement's check, `keep_known`,
`live`, `replace`, `reset`), `crates/rox/src/workspace_icons.rs` (the live set at launch
and on a look change), `crates/rox/src/settings/window/icon_editor.rs` (the Icons
section), `crates/rox/src/icons_window.rs` (the Icons window), `crates/rox/src/package_card.rs` (`IconPairs`), `crates/rox-package/src/svg.rs` (the rules an outside SVG meets),
`patches/gpui/g2-svg-path-resolver.patch` (the path resolver at paint),
`crates/rox-package/src/lib.rs` (the zip rules), `crates/rox-design/src/assets.rs`
(`shipped_workspaces`, `shipped_workspace_asset`, `replace_icons`, `builtin_icons`,
`icon_preview`), and
`crates/rox-panel-api/src/panel/shader/chain.rs` (`@asset` resolution). Each panel's config is defined beside it under
`crates/rox-panels/src/`, with its `builtin_presets()`. Panel presets span
`crates/rox-core/src/settings/panel_presets.rs` (the writable tiers, `PresetScope`),
`crates/rox/src/preset_sources.rs` (the tiers gathered per kind),
`crates/rox-panel-api/src/panel_settings.rs` (the Presets row, `PresetMarks`), and
`crates/rox/src/composite.rs` (`Hosting`, `replace_hosted`, `hosted_docks`). Arrangements
span `crates/rox/src/composite.rs` (the slot buttons and pickers, `host_items`,
`remove_hosted`, `level`, `Nesting`, `Kept`, `lead_strip`) and `crates/rox/src/panels/drawer.rs`,
`group.rs`, `overlay.rs`, `slide.rs` and `navigation.rs`. Canvases span
`crates/rox-canvas/src/` (the saved shape in `state.rs`, lengths, positions and size
limits in `place.rs`, the projection in `project.rs`, a stack's layout in `stack.rs`),
`crates/rox/src/panels/canvas.rs` (`CanvasPanel`, `CanvasConfig`, `wrap_layout`,
`split_layout`),
`crates/rox/src/canvas/mod.rs` (the live bodies and the nesting cap),
`crates/rox/src/canvas/grid.rs` (a grid's dock area), `crates/rox/src/canvas/image.rs`
(the decode, the quad and the nine patches), `crates/rox/src/canvas/slice.rs` (the
nine-slice cut), `crates/rox/src/canvas/edit.rs` and `align.rs` (the editor's
arithmetic), `crates/rox/src/canvas/selection.rs` (the selection and the set tools'
arithmetic), `crates/rox/src/panels/canvas/set.rs` (the marquee and the set's edits),
`crates/rox/src/canvas/overlay.rs` with `overlay/place_rows.rs`, `overlay/slice_rows.rs`,
`overlay/set_rows.rs` and `overlay/stack_rows.rs` (the inspector),
`crates/rox/src/canvas/stack.rs` (a stacked child's room as its case fades),
`patches/gpui/e7-image-patch-inner-edges.patch` (`paint_image_patch`), `crates/rox/src/canvas/states.rs` (items that follow state, the canvas's own states, a case's place and stack, and the editor's write-back),
`crates/rox-services/src/backdrop.rs` (`NowPlayingArt::has_art`),
`crates/rox/src/canvas/looks.rs` (hover and pressed looks),
`crates/rox/src/canvas/fades.rs` (eased case changes and the crossfade's draw weights),
`overlay/motion_rows.rs` (the
pointer and ease rows),
`crates/rox/src/canvas/routes.rs` (routes on items, the canvas clock, time routes at
rest), `crates/rox/src/canvas/pace.rs` (frames for time-only motion),
`crates/rox/src/integrations/motion.rs` (the desktop's reduced-motion preference),
`crates/rox/src/canvas/cost.rs` (the weight line),
`crates/rox-panels/src/grid_core.rs` (`pick_playing`, `settle_follow`, `HANDS_ON`) with
`grid.rs`, `artist_grid.rs` and `library.rs` (Select Playing),
`crates/rox-panel-api/src/group_head.rs` (`album_leads`, `line_content`),
and `Workspace::docks` in `crates/rox/src/workspace.rs`.
