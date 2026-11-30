# Panels

How the panel system is built: the layout tree and how it serializes, the panel config
model, the customize windows, and pop-out into OS windows. This makes the UI shell
contract from
[components](../02-architecture/02-components.md#ui-shell-and-panel-system) concrete: a
duplicated panel is a second view with its own config over the same entities, a
popped-out panel is a second OS window over those same entities, and a layout serializes
to disk as a shareable artifact. Version-sensitive: the dock is the vendored
`rox-dock` crate, layouts serialize as JSON with serde, the whole thing is gpui entities
and windows.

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

`PanelTheme` (`crates/rox-design/src/palette.rs`) is the per-panel look override: a
`colors` map of role name to `#rrggbb`, plus optional `surface_opacity`, `margin`,
`padding`, `rounding`, `border`, and `font`. Empty means inherit the app palette, so a
panel only stores what it overrides.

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

## Workspaces

A layout is one arrangement of panels and their configs. A workspace is the wider
shareable unit: a `WorkspaceBundle` (`crates/rox-core/src/settings.rs`) holding a set of
named layout presets with their mini-player roles, plus the palette and appearance applied
over them.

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
    pub appearance: AppearanceBundle,             // opacity, frame, fonts, rating style, ...
}
```

`WORKSPACE_VERSION` = 1, independent of the dock `LAYOUT_VERSION` the dumps inside use,
so a reader can refuse a bundle from a newer format while the layouts still validate on
their own version. The bundle is pure look: applying it (`workspaces::apply_look`)
replaces the palettes, signals, appearance, and both kinds of preset wholesale and leaves
machine- and account-bound state (library folders, Last.fm, window frames) untouched, so
a bundle travels between installs without dragging along another machine's setup.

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
| Other workspaces | Each saved bundle under `workspaces/` except the live one | No |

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

The live look nests the same struct a saved file holds, so saving a workspace is a clone
and applying one is an assignment. Saved workspaces are one JSON file each under
`workspaces/` in the data directory, which makes the folder the collection: drop a shared
bundle in and it's in the list, delete the file and it's gone. `workspaces::saved` names
each entry off the filename and reads only the directory, so a bundle is parsed when one
is applied rather than every time a menu draws.

## Reference

The dock is the vendored `crates/rox-dock`: `panel.rs` (the `Panel` / `PanelView`
traits, the registry), `state.rs` (`DockAreaState`, `PanelState`, `PanelInfo`). The app
wires it in `crates/rox/src/workspace.rs` (the layout tree, persist and restore),
`crates/rox-panel-api/src/panel.rs` (`PanelChrome`, `AppState`, `pop_out`,
`PopoutHost`), `crates/rox/src/panel_settings.rs` (the customize windows),
`crates/rox-core/src/settings.rs` (`NamedLayout`, `WorkspaceBundle`),
`crates/rox-design/src/palette.rs` (`PanelTheme`), and `crates/rox/src/workspaces.rs`
(apply, `presets_elsewhere`). Each panel's config is defined beside it under
`crates/rox-panels/src/`, with its `builtin_presets()`. Panel presets span
`crates/rox-core/src/settings/panel_presets.rs` (the writable tiers, `PresetScope`),
`crates/rox/src/preset_sources.rs` (the tiers gathered per kind),
`crates/rox-panel-api/src/panel_settings.rs` (the Presets row, `PresetMarks`), and
`crates/rox/src/composite.rs` (`Hosting`, `replace_hosted`).
