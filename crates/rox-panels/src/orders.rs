use rox_library::order::{Kind, Order};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::art::ArtConfig;
use crate::artist_grid::ArtistGridConfig;
use crate::genre_grid::GenreGridConfig;
use crate::grid::GridConfig;
use crate::library::LibraryConfig;

/// The saved config of the panel named `panel` with `order` as its order, when that panel
/// lists `kind`. The config is read and written the way an open panel reads and dumps it,
/// so what comes back is what the panel would have saved had the order been picked in it.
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
                ..grid
            })
        }

        ("genre grid", Kind::Genre) => rewritten(config, |grid: GenreGridConfig| GenreGridConfig {
            order: order.clone(),
            ..grid
        }),

        ("library", _) => {
            let table: LibraryConfig = serde_json::from_value(config.clone()).ok()?;

            serde_json::to_value(table.ordered(kind, order)?).ok()
        }

        _ => None,
    }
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
    fn a_table_takes_the_order_of_its_groups_or_of_its_tracks() {
        let grouped = saved(LibraryConfig::default());
        assert_eq!(
            reordered("library", &grouped, Kind::Track, &newest()),
            None,
            "a table with headings by album lists albums"
        );

        let written = reordered("library", &grouped, Kind::Album, &newest()).unwrap();
        assert_eq!(
            written["orders"],
            json!({ "album": [{ "key": "Added", "descending": true }] })
        );

        let back = reordered("library", &written, Kind::Album, &Order::default()).unwrap();
        assert!(back.get("orders").is_none(), "base order keeps no entry");

        let mut flat = grouped.clone();
        flat["headers"] = json!("off");
        assert_eq!(reordered("library", &flat, Kind::Album, &newest()), None);

        let written = reordered("library", &flat, Kind::Track, &newest()).unwrap();
        assert_eq!(
            written["orders"],
            json!({ "track": [{ "key": "Added", "descending": true }] })
        );
    }

    #[test]
    fn a_table_sorted_by_likeness_goes_back_to_its_groups() {
        let mut config = saved(LibraryConfig::default());
        config["similar"] = json!(true);

        let written = reordered("library", &config, Kind::Album, &newest()).unwrap();

        assert!(written.get("similar").is_none());
    }
}
