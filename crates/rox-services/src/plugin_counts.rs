//! A source plugin that declares `play_counts` says how often its service played each of its
//! tracks and when last. Those figures show in the library in place of rox's own listens.

use std::path::Path;

use serde_json::json;

use rox_library::source_plays::{self, Counted};
use rox_library::{members, store};
use rox_plugins::Host;
use rox_plugins::wire::{self, PlayCountsAnswer};

/// Asks for the figures of every row the plugin has in the library, so a play made elsewhere
/// shows. Returns whether any row moved.
pub(crate) fn refresh(host: &Host, db_path: &Path, source: &str) -> bool {
    let mut conn = match store::open(db_path) {
        Ok(conn) => conn,
        Err(e) => {
            log::warn!("{source}: opening the library for play counts: {e}");
            return false;
        }
    };

    // Figures kept from when it did declare them would hide rox's own listens for good.
    if !crate::plugins::counts(host) {
        return match source_plays::clear(&conn, source) {
            Ok(cleared) => cleared > 0,
            Err(e) => {
                log::warn!("{source}: dropping the play counts it no longer keeps: {e}");
                false
            }
        };
    }

    let keys = match members::keys(&conn, source) {
        Ok(keys) => keys,
        Err(e) => {
            log::warn!("{source}: reading rows for their play counts: {e}");
            return false;
        }
    };

    let mut moved = 0;
    for chunk in keys.chunks(wire::MAX_ENTRIES) {
        let counted = match ask(host, chunk) {
            Ok(counted) => counted,
            Err(e) => {
                log::info!("{source}: no play counts for its library rows: {e}");
                break;
            }
        };

        match source_plays::set(&mut conn, source, &counted) {
            Ok(changed) => moved += changed,
            Err(e) => log::warn!("{source}: keeping its play counts: {e}"),
        }
    }

    moved > 0
}

fn ask(host: &Host, keys: &[String]) -> Result<Vec<(String, Counted)>, String> {
    let params = json!({ "items": keys });
    let answer = host
        .call("source.play_counts", params, host.timeouts().listing)
        .and_then(wire::decode::<PlayCountsAnswer>)?;

    Ok(answer
        .counts
        .into_iter()
        .map(|(key, count)| {
            let counted = Counted {
                plays: count.plays,
                last_played: count.last_played,
            };
            (key, counted)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use rox_library::listens::Played;
    use rox_library::rusqlite::Connection;
    use rox_plugins::{HostConfig, Kind, manifest};

    use super::*;

    const ECHO: &str = "plugin:echo";

    /// The fixture copied with `play_counts` set as asked, so the shared one stays as it is.
    fn echo(tmp: &tempfile::TempDir, declared: bool) -> Option<Host> {
        let from =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../rox-plugins/tests/fixtures/echo");
        let dir = tmp.path().join(format!("echo-{declared}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(from.join("echo.py"), dir.join("echo.py")).unwrap();

        let mut manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(from.join("plugin.json")).unwrap()).unwrap();
        manifest["capabilities"]["source"]["play_counts"] = json!(declared);
        std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();

        let manifest = manifest::load(&dir, Kind::Plugin).expect("the copy's manifest loads");
        if let Err(e) = manifest::entry_for(&manifest, &dir) {
            eprintln!("skipping the echo fixture tests: {e}");
            return None;
        }

        let mut config = HostConfig::new(dir, manifest, json!({}), tmp.path().join("data"));
        config.backoff = [Duration::ZERO; 4];
        config.timeouts.listing = Duration::from_millis(1500);

        Some(Host::new(config))
    }

    fn library(tmp: &tempfile::TempDir) -> (PathBuf, Connection) {
        let db_path = tmp.path().join("library.db");
        let mut conn = store::open(&db_path).unwrap();
        store::init_schema(&conn).unwrap();

        let rows: Vec<members::PluginTrack> = ["t1", "t2"]
            .into_iter()
            .map(|key| members::PluginTrack {
                key: key.into(),
                title: key.into(),
                ..Default::default()
            })
            .collect();
        members::pick(&mut conn, ECHO, &rows).unwrap();

        (db_path, conn)
    }

    fn plays_of(conn: &Connection, key: &str) -> Option<Played> {
        let id: i64 = conn
            .query_row(
                "SELECT id FROM tracks WHERE source = ?1 AND path = ?2",
                [ECHO, key],
                |row| row.get(0),
            )
            .unwrap();

        store::plays_for_ids(conn, &[id]).unwrap().remove(&id)
    }

    #[test]
    fn a_refresh_takes_the_services_figures_and_says_whether_any_moved() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, true) else {
            return;
        };
        let (db_path, conn) = library(&tmp);

        assert!(
            refresh(&host, &db_path, ECHO),
            "the service's zeroes are figures too"
        );
        assert!(
            !refresh(&host, &db_path, ECHO),
            "a second ask moves nothing"
        );
        assert_eq!(plays_of(&conn, "t1"), None);

        let played = json!({ "key": "t1", "started": 1_765_500_000 });
        host.call("source.played", played, host.timeouts().listing)
            .unwrap();
        assert!(
            refresh(&host, &db_path, ECHO),
            "t1 was played on the service"
        );

        let t1 = plays_of(&conn, "t1").unwrap();
        assert_eq!((t1.count, t1.last), (1, 1_765_500_000));
        assert_eq!(plays_of(&conn, "t2"), None);

        host.stop("test over");
    }

    #[test]
    fn a_plugin_that_no_longer_counts_gives_the_rows_back_to_rox() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, false) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);

        let kept = Counted {
            plays: Some(9),
            last_played: Some(50),
        };
        source_plays::set(&mut conn, ECHO, &[("t1".to_string(), kept)]).unwrap();
        assert_eq!(plays_of(&conn, "t1").unwrap().count, 9);

        assert!(refresh(&host, &db_path, ECHO));
        assert_eq!(plays_of(&conn, "t1"), None);
        assert!(!refresh(&host, &db_path, ECHO));

        host.stop("test over");
    }

    #[test]
    fn a_listing_keeps_play_counts_only_from_a_plugin_that_declares_them() {
        let tmp = tempfile::tempdir().unwrap();
        let (Some(declares), Some(silent)) = (echo(&tmp, true), echo(&tmp, false)) else {
            return;
        };

        let counted = Counted {
            plays: Some(4),
            last_played: Some(70),
        };
        let listed = || {
            vec![members::PluginTrack {
                key: "t1".into(),
                counted,
                ..Default::default()
            }]
        };

        crate::plugins::run_for_test("plugin:counts-declared", declares.clone());
        crate::plugins::run_for_test("plugin:counts-silent", silent.clone());

        let kept = crate::plugins::declared_only("plugin:counts-declared", listed());
        let stripped = crate::plugins::declared_only("plugin:counts-silent", listed());
        let gone = crate::plugins::declared_only("plugin:counts-gone", listed());

        crate::plugins::stop_for_test("plugin:counts-declared");
        crate::plugins::stop_for_test("plugin:counts-silent");
        declares.stop("test over");
        silent.stop("test over");

        assert_eq!(kept[0].counted, counted);
        assert_eq!(stripped[0].counted, Counted::default());
        assert_eq!(
            gone[0].counted,
            Counted::default(),
            "a stopped plugin declares nothing"
        );
    }
}
