use gpui::App;
use rox_core::settings::{LookState, Settings};
use rox_library::order::{Kind, Order};
use rox_panel_api::windows::WorkspaceWindows;
use serde_json::Value;

use super::{denoise_f32, persist_open_workspaces, typed_workspace};

/// How many panels an order written into every panel of a kind lands in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reach {
    /// Open panels, in every window.
    pub(crate) open: usize,
    /// Panels in the layouts no window shows.
    pub(crate) stored: usize,
}

/// What the open windows show of the look's layouts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Shown {
    /// The layouts a window is on, by name. With no window open it is the layout the next
    /// one opens on, whose panels are the look's live ones.
    layouts: Vec<String>,
    windows: bool,
}

fn shown(cx: &App) -> Shown {
    let open: Vec<_> = cx
        .try_global::<WorkspaceWindows>()
        .map(|windows| {
            windows
                .open
                .iter()
                .filter_map(|open| typed_workspace(&open.workspace))
                .collect()
        })
        .unwrap_or_default();

    if open.is_empty() {
        return Shown {
            layouts: Settings::load().look.active_layout.into_iter().collect(),
            windows: false,
        };
    }

    Shown {
        layouts: open
            .iter()
            .filter_map(|workspace| workspace.read(cx).active_layout.clone())
            .collect(),
        windows: true,
    }
}

/// How many panels under `dump` list `kind`.
fn count(dump: &Value, kind: Kind) -> usize {
    let probe = Order::default();
    let mut found = 0;

    match dump {
        Value::Object(map) => {
            let panel = map.get("panel_name").and_then(Value::as_str);
            let config = map.get("info").and_then(|info| info.get("panel"));

            if let (Some(panel), Some(config)) = (panel, config)
                && rox_panels::orders::reordered(panel, config, kind, &probe).is_some()
            {
                found += 1;
            }
            found += map.values().map(|child| count(child, kind)).sum::<usize>();
        }

        Value::Array(items) => found += items.iter().map(|item| count(item, kind)).sum::<usize>(),

        _ => {}
    }

    found
}

/// Writes `order` into every panel under `dump` that lists `kind`.
fn write(dump: &mut Value, kind: Kind, order: &Order) {
    match dump {
        Value::Object(map) => {
            let panel = map.get("panel_name").and_then(Value::as_str);
            let config = map.get("info").and_then(|info| info.get("panel"));

            let written = match (panel, config) {
                (Some(panel), Some(config)) => {
                    rox_panels::orders::reordered(panel, config, kind, order)
                }

                _ => None,
            };
            if let Some(mut written) = written {
                denoise_f32(&mut written);
                map["info"]["panel"] = written;
            }

            map.values_mut().for_each(|child| write(child, kind, order));
        }

        Value::Array(items) => items.iter_mut().for_each(|item| write(item, kind, order)),

        _ => {}
    }
}

/// How many panels that list `kind` are in the layouts `shown` names none of: in a layout's
/// working copy where it has one, which is what arriving on it shows, and in its saved dump
/// otherwise. With no window open the look's live layout counts here too.
fn stored(look: &LookState, kind: Kind, shown: &Shown) -> usize {
    let off_screen: usize = look
        .bundle
        .layouts
        .iter()
        .filter(|layout| !shown.layouts.contains(&layout.name))
        .map(|layout| {
            let dump = look
                .layout_edits
                .get(&layout.name)
                .map_or(&layout.dump, |edit| &edit.dump);

            count(dump, kind)
        })
        .sum();

    let live = match &look.layout {
        Some(live) if !shown.windows => count(live, kind),

        _ => 0,
    };

    off_screen + live
}

/// Writes `order` into the panels that list `kind` in every saved layout of the look and
/// every working copy it holds. No working copy is made, so a layout that had none keeps
/// opening from its saved dump. With no window open the live layout is written too. An
/// open window writes its own when it saves.
fn write_stored(look: &mut LookState, kind: Kind, order: &Order, shown: &Shown) {
    for layout in &mut look.bundle.layouts {
        write(&mut layout.dump, kind, order);
    }

    for edit in look.layout_edits.values_mut() {
        write(&mut edit.dump, kind, order);
    }

    if let Some(live) = look.layout.as_mut()
        && !shown.windows
    {
        write(live, kind, order);
    }
}

/// How many panels list `kind`, on screen and in the layouts no window shows.
pub(crate) fn order_reach(kind: Kind, cx: &mut App) -> Reach {
    let shown = shown(cx);

    Reach {
        open: rox_panel_api::order::listing(kind, cx),
        stored: stored(&Settings::load().look, kind, &shown),
    }
}

/// Writes `order` into every panel that lists `kind`: the open ones in every window, and
/// the ones in the live look's saved layouts and their working copies. Each panel keeps
/// the order as its own from there.
pub(crate) fn order_all(kind: Kind, order: &Order, cx: &mut App) -> Reach {
    let order = order.clone().settled(kind);
    let shown = shown(cx);

    let open = rox_panel_api::order::set_all(kind, &order, cx);

    let mut reached = 0;
    Settings::update(|s| {
        reached = stored(&s.look, kind, &shown);
        write_stored(&mut s.look, kind, &order, &shown);
    });
    persist_open_workspaces(cx);

    Reach {
        open,
        stored: reached,
    }
}

#[cfg(test)]
mod tests {
    use rox_core::settings::{LayoutEdit, NamedLayout};
    use rox_library::projection::SortKey;
    use serde_json::json;

    use super::*;

    fn newest() -> Order {
        Order::by(SortKey::Added, true)
    }

    fn panel(name: &str, config: Value) -> Value {
        json!({ "panel_name": name, "info": { "panel": config } })
    }

    /// A dock with an album grid, a table with headings by album, and a queue.
    fn dock() -> Value {
        let grid = serde_json::to_value(rox_panels::grid::GridConfig::default()).unwrap();
        let table = serde_json::to_value(rox_panels::library::LibraryConfig::default()).unwrap();

        json!({
            "center": {
                "panel_name": "StackPanel",
                "children": [
                    { "panel_name": "TabPanel", "children": [panel("album grid", grid)] },
                    panel("library", table),
                    panel("queue", json!({})),
                ],
            },
        })
    }

    fn orders_in(dump: &Value) -> Vec<Value> {
        let children = &dump["center"]["children"];

        vec![
            children[0]["children"][0]["info"]["panel"]["order"].clone(),
            children[1]["info"]["panel"]["orders"]["album"].clone(),
        ]
    }

    fn look() -> LookState {
        let mut look = LookState::default();
        for name in ["Wide", "Narrow", "Bare"] {
            look.bundle.layouts.push(NamedLayout {
                name: name.into(),
                dump: dock(),
                size: None,
            });
        }
        look.bundle.layouts[2].dump = json!({ "center": panel("queue", json!({})) });
        look.layout_edits.insert(
            "Narrow".into(),
            LayoutEdit {
                dump: json!({ "center": panel("album grid", json!({})) }),
                size: None,
            },
        );
        look.layout = Some(dock());
        look.active_layout = Some("Wide".into());
        look
    }

    #[test]
    fn panels_are_counted_by_what_they_list() {
        assert_eq!(count(&dock(), Kind::Album), 2);
        assert_eq!(count(&dock(), Kind::Track), 0);
        assert_eq!(count(&dock(), Kind::Genre), 0);
        assert_eq!(
            count(&json!({ "panel_name": "album grid" }), Kind::Album),
            0
        );
    }

    #[test]
    fn an_order_is_written_into_every_panel_of_the_kind() {
        let mut dump = dock();
        write(&mut dump, Kind::Album, &newest());

        let written = json!([{ "key": "Added", "descending": true }]);
        assert_eq!(orders_in(&dump), [written.clone(), written]);
        assert_eq!(
            dump["center"]["children"][2],
            panel("queue", json!({})),
            "a panel with no order is left as it was"
        );

        let mut other = dock();
        write(&mut other, Kind::Genre, &newest());
        assert_eq!(other, dock(), "no panel lists genres");
    }

    #[test]
    fn the_count_is_of_the_layouts_no_window_shows() {
        let look = look();
        let on_wide = Shown {
            layouts: vec!["Wide".into()],
            windows: true,
        };

        assert_eq!(
            stored(&look, Kind::Album, &on_wide),
            1,
            "Narrow by its working copy, Bare with none"
        );

        let on_both = Shown {
            layouts: vec!["Wide".into(), "Narrow".into()],
            windows: true,
        };
        assert_eq!(stored(&look, Kind::Album, &on_both), 0);

        let closed = Shown {
            layouts: vec!["Wide".into()],
            windows: false,
        };
        assert_eq!(
            stored(&look, Kind::Album, &closed),
            3,
            "the live layout's two with no window to show them"
        );
    }

    #[test]
    fn saved_layouts_and_working_copies_take_the_order_and_none_is_made() {
        let mut look = look();
        let shown = Shown {
            layouts: vec!["Wide".into()],
            windows: true,
        };
        let live = look.layout.clone();

        write_stored(&mut look, Kind::Album, &newest(), &shown);

        let written = json!([{ "key": "Added", "descending": true }]);
        for layout in &look.bundle.layouts[..2] {
            assert_eq!(
                orders_in(&layout.dump),
                [written.clone(), written.clone()],
                "{}",
                layout.name
            );
        }
        assert_eq!(
            look.layout_edits["Narrow"].dump["center"]["info"]["panel"]["order"],
            written
        );
        assert_eq!(
            look.layout_edits.keys().collect::<Vec<_>>(),
            ["Narrow"],
            "a layout with no working copy gains none"
        );
        assert_eq!(look.layout, live, "an open window writes its own layout");

        let closed = Shown {
            layouts: vec!["Wide".into()],
            windows: false,
        };
        write_stored(&mut look, Kind::Album, &newest(), &closed);
        assert_eq!(
            orders_in(look.layout.as_ref().unwrap()),
            [written.clone(), written]
        );
    }
}
