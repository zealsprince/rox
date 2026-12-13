use rox_library::order::{Kind, Order};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::art::ArtConfig;
use crate::artist_grid::ArtistGridConfig;
use crate::filter::FilterConfig;
use crate::folder_tree::FolderTreeConfig;
use crate::genre_grid::GenreGridConfig;
use crate::grid::GridConfig;
use crate::history::HistoryConfig;
use crate::library::LibraryConfig;

/// The saved config of the panel named `panel` with `order` as its order for lists of
/// `kind`, when that panel holds one. A grid holds the order of what it lists, a history
/// panel the order of its never-played tracks, whichever of its lists is on show, a folder
/// tree the order of the songs in its folders, a filter panel one for each of its columns,
/// and a table one for every kind its list can show.
/// The config is read and written the way an open panel reads and dumps it, so what comes
/// back is what the panel would have saved had it been given the order while open.
pub fn reordered(panel: &str, config: &Value, kind: Kind, order: &Order) -> Option<Value> {
    match (panel, kind) {
        ("album grid", Kind::Album) => rewritten(config, |grid: GridConfig| GridConfig {
            order: order.clone(),
            ..grid
        }),

        ("art view", Kind::Album) => rewritten(config, |art: ArtConfig| ArtConfig {
            order: order.clone(),
            ..art
        }),

        ("artist grid", Kind::Artist) => {
            rewritten(config, |grid: ArtistGridConfig| ArtistGridConfig {
                order: order.clone(),
                by_hand: None,
                ..grid
            })
        }

        ("genre grid", Kind::Genre) => rewritten(config, |grid: GenreGridConfig| GenreGridConfig {
            order: order.clone(),
            ..grid
        }),

        ("history", Kind::Track) => rewritten(config, |history: HistoryConfig| HistoryConfig {
            order: order.clone(),
            ..history
        }),

        ("folder tree", Kind::Track) => {
            rewritten(config, |tree: FolderTreeConfig| FolderTreeConfig {
                order: order.clone(),
                ..tree
            })
        }

        ("filter", _) => {
            let filter: FilterConfig = serde_json::from_value(config.clone()).ok()?;
            if !filter.keeps(kind) {
                return None;
            }

            serde_json::to_value(filter.ordered(kind, order)).ok()
        }

        ("library", _) => rewritten(config, |table: LibraryConfig| table.ordered(kind, order)),

        _ => None,
    }
}

/// The saved config of the panel named `panel` on the order by hand `to`, when it is on
/// the one called `from`.
pub fn renamed_by_hand(panel: &str, config: &Value, from: &str, to: &str) -> Option<Value> {
    if panel != "artist grid" {
        return None;
    }

    let grid: ArtistGridConfig = serde_json::from_value(config.clone()).ok()?;
    if grid.by_hand.as_deref() != Some(from) {
        return None;
    }

    serde_json::to_value(ArtistGridConfig {
        by_hand: Some(to.to_string()),
        ..grid
    })
    .ok()
}

fn rewritten<C: DeserializeOwned + Serialize>(
    config: &Value,
    write: impl FnOnce(C) -> C,
) -> Option<Value> {
    let read: C = serde_json::from_value(config.clone()).ok()?;

    serde_json::to_value(write(read)).ok()
}

#[cfg(test)]
mod tests {
    use rox_library::projection::SortKey;
    use serde_json::json;

    use super::*;

    fn newest() -> Order {
        Order::by(SortKey::Added, true)
    }

    fn saved<C: Serialize>(config: C) -> Value {
        serde_json::to_value(config).unwrap()
    }

    #[test]
    fn a_grid_takes_an_order_of_what_it_lists_and_no_other() {
        let grids = [
            ("album grid", Kind::Album, saved(GridConfig::default())),
            ("art view", Kind::Album, saved(ArtConfig::default())),
            (
                "artist grid",
                Kind::Artist,
                saved(ArtistGridConfig::default()),
            ),
            ("genre grid", Kind::Genre, saved(GenreGridConfig::default())),
        ];

        for (panel, kind, config) in grids {
            let written = reordered(panel, &config, kind, &newest()).unwrap();
            assert_eq!(
                written["order"],
                json!([{ "key": "Added", "descending": true }]),
                "{panel}"
            );

            let back = reordered(panel, &written, kind, &Order::default()).unwrap();
            assert_eq!(
                back, config,
                "{panel}: base order is the config it began as"
            );

            assert_eq!(
                reordered(panel, &config, Kind::Track, &newest()),
                None,
                "{panel} lists no tracks"
            );
        }

        assert_eq!(
            reordered("queue", &json!({}), Kind::Track, &newest()),
            None,
            "a panel with no order"
        );
    }

    #[test]
    fn a_grid_saved_with_a_named_sort_is_written_as_an_order() {
        let mut config = saved(GridConfig::default());
        config["sort"] = json!("plays");

        let written = reordered("album grid", &config, Kind::Album, &newest()).unwrap();

        assert!(written.get("sort").is_none());
        assert_eq!(
            written["order"],
            json!([{ "key": "Added", "descending": true }])
        );
    }

    #[test]
    fn a_folder_tree_takes_an_order_for_its_songs() {
        let tree = saved(FolderTreeConfig::default());

        let written = reordered("folder tree", &tree, Kind::Track, &newest()).unwrap();
        assert_eq!(
            written["order"],
            json!([{ "key": "Added", "descending": true }])
        );

        let back = reordered("folder tree", &written, Kind::Track, &Order::default()).unwrap();
        assert_eq!(
            back["order"],
            json!([]),
            "base order is written apart from no order"
        );

        assert_eq!(
            reordered("folder tree", &tree, Kind::Album, &newest()),
            None,
            "its folders keep their name order"
        );

        let mut by_name = tree.clone();
        by_name["song_order"] = json!("filename");
        let written = reordered("folder tree", &by_name, Kind::Track, &newest()).unwrap();
        assert!(written.get("song_order").is_none());
        assert_eq!(
            written["order"],
            json!([{ "key": "Added", "descending": true }])
        );
    }

    #[test]
    fn a_history_panel_takes_an_order_for_tracks_on_any_of_its_lists() {
        let recent = saved(HistoryConfig::default());

        let written = reordered("history", &recent, Kind::Track, &newest()).unwrap();
        assert_eq!(
            written["order"],
            json!([{ "key": "Added", "descending": true }])
        );

        let back = reordered("history", &written, Kind::Track, &Order::default()).unwrap();
        assert_eq!(back, recent, "base order is the config it began as");

        assert_eq!(
            reordered("history", &recent, Kind::Album, &newest()),
            None,
            "it lists no albums"
        );

        let mut fixed = recent.clone();
        fixed["never_sort"] = json!("title");
        let written = reordered("history", &fixed, Kind::Track, &newest()).unwrap();
        assert!(written.get("never_sort").is_none());
        assert_eq!(
            written["order"],
            json!([{ "key": "Added", "descending": true }])
        );
    }

    #[test]
    fn a_filter_panel_takes_an_order_for_each_column_of_the_kind() {
        let columns = json!({ "columns": ["artist", "albumartist", "album", "source"] });

        let written = reordered("filter", &columns, Kind::Artist, &newest()).unwrap();
        assert_eq!(
            written["orders"],
            json!({
                "artist": [{ "key": "Added", "descending": true }],
                "albumartist": [{ "key": "Added", "descending": true }],
            }),
            "both artist columns, and not the album's"
        );

        let back = reordered("filter", &written, Kind::Artist, &Order::default()).unwrap();
        assert!(back.get("orders").is_none(), "base order lists by name");

        assert_eq!(
            reordered("filter", &columns, Kind::Year, &newest()),
            None,
            "it has no year column"
        );
    }

    #[test]
    fn a_table_keeps_an_order_for_every_kind_its_list_can_show() {
        let grouped = saved(LibraryConfig::default());

        let written = reordered("library", &grouped, Kind::Album, &newest()).unwrap();
        assert_eq!(
            written["orders"],
            json!({ "album": [{ "key": "Added", "descending": true }] })
        );

        let back = reordered("library", &written, Kind::Album, &Order::default()).unwrap();
        assert!(back.get("orders").is_none(), "base order keeps no entry");

        let both = reordered("library", &written, Kind::Track, &newest()).unwrap();
        assert_eq!(
            both["orders"],
            json!({
                "track": [{ "key": "Added", "descending": true }],
                "album": [{ "key": "Added", "descending": true }],
            }),
            "with headings by album it keeps the tracks' order for when they are off"
        );

        let mut flat = grouped.clone();
        flat["headers"] = json!("off");
        let written = reordered("library", &flat, Kind::Genre, &newest()).unwrap();
        assert_eq!(
            written["orders"],
            json!({ "genre": [{ "key": "Added", "descending": true }] }),
            "and with them off, an order for headings it could show"
        );
    }

    #[test]
    fn a_table_sorted_by_likeness_goes_back_to_its_groups() {
        let mut config = saved(LibraryConfig::default());
        config["similar"] = json!(true);

        let kept = reordered("library", &config, Kind::Genre, &newest()).unwrap();
        assert_eq!(
            kept["similar"],
            json!(true),
            "an order for a kind it isn't gathering leaves the sort on"
        );

        let written = reordered("library", &config, Kind::Album, &newest()).unwrap();
        assert!(written.get("similar").is_none());
    }

    #[test]
    fn an_artist_grid_given_sorts_is_off_its_order_by_hand() {
        let on_hand = saved(ArtistGridConfig {
            by_hand: Some("Mine".into()),
            ..ArtistGridConfig::default()
        });
        assert_eq!(on_hand["by_hand"], json!("Mine"));

        let written = reordered("artist grid", &on_hand, Kind::Artist, &newest()).unwrap();
        assert!(written.get("by_hand").is_none());
        assert_eq!(
            written["order"],
            json!([{ "key": "Added", "descending": true }])
        );
    }

    #[test]
    fn a_renamed_order_by_hand_keeps_the_grids_that_are_on_it() {
        let on_hand = saved(ArtistGridConfig {
            by_hand: Some("Mine".into()),
            ..ArtistGridConfig::default()
        });

        let renamed = renamed_by_hand("artist grid", &on_hand, "Mine", "Favourites").unwrap();
        assert_eq!(renamed["by_hand"], json!("Favourites"));

        assert_eq!(
            renamed_by_hand("artist grid", &on_hand, "Other", "Favourites"),
            None,
            "a grid on another order"
        );
        assert_eq!(
            renamed_by_hand(
                "artist grid",
                &saved(ArtistGridConfig::default()),
                "Mine",
                "Favourites"
            ),
            None,
            "a grid on none"
        );
        assert_eq!(
            renamed_by_hand("album grid", &on_hand, "Mine", "Favourites"),
            None
        );
    }
}
