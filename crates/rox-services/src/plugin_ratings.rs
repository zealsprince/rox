//! A source plugin that declares `ratings` holds its tracks' ratings. rox shows a rating the user
//! gives at once and sends it with `source.rate`. The plugin's answer settles it, and a failure
//! puts back what the row held before.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use gpui::{App, Entity, Global};
use serde_json::json;

use rox_library::members;
use rox_library::store;
use rox_plugins::Host;
use rox_plugins::wire::{self, RatingsAnswer};

use crate::catalog::Library;
use crate::plugins::{await_first_apply, host_for};

pub struct Sent {
    pub id: i64,
    pub source: String,
    pub key: String,
    pub title: String,
    pub before: u8,
}

#[derive(Default)]
struct Outbox {
    queue: VecDeque<(Entity<Library>, Vec<Sent>, u8)>,
    sending: bool,
}

impl Global for Outbox {}

/// What the plugin holds for each key it was sent. A null answer took the rating as sent.
pub(crate) fn send(
    host: &Host,
    keys: &[String],
    rating: u8,
) -> Result<HashMap<String, u8>, String> {
    let params = json!({ "items": keys, "rating": rating });
    let answer = host.call("source.rate", params, host.timeouts().listing)?;

    let mut held = match answer.is_null() {
        true => HashMap::new(),
        false => wire::decode::<RatingsAnswer>(answer)?.ratings,
    };

    Ok(keys
        .iter()
        .map(|key| (key.clone(), held.remove(key).unwrap_or(rating)))
        .collect())
}

/// Each row's rating to put back, as `(id, sent, now)`: the plugin's word when it answered, and
/// what the row held before when it didn't.
pub(crate) fn settled(
    rows: &[Sent],
    rating: u8,
    answer: &Result<HashMap<String, u8>, String>,
) -> Vec<(i64, u8, u8)> {
    rows.iter()
        .map(|row| {
            let now = match answer {
                Ok(held) => held.get(&row.key).copied().unwrap_or(rating),
                Err(_) => row.before,
            };

            (row.id, rating, now)
        })
        .collect()
}

pub(crate) fn push(library: Entity<Library>, rows: Vec<Sent>, rating: u8, cx: &mut App) {
    if rows.is_empty() {
        return;
    }

    let mut by_source: HashMap<String, Vec<Sent>> = HashMap::new();
    for row in rows {
        by_source.entry(row.source.clone()).or_default().push(row);
    }

    let outbox = cx.default_global::<Outbox>();
    outbox.queue.extend(
        by_source
            .into_values()
            .map(|rows| (library.clone(), rows, rating)),
    );

    drain(cx);
}

// One call at a time, so a quick second click can't land on the plugin before the first.
fn drain(cx: &mut App) {
    let outbox = cx.default_global::<Outbox>();
    if outbox.sending {
        return;
    }
    let Some((library, rows, rating)) = outbox.queue.pop_front() else {
        return;
    };
    outbox.sending = true;

    let source = rows[0].source.clone();
    let keys: Vec<String> = rows.iter().map(|row| row.key.clone()).collect();
    let call = cx.background_executor().spawn(async move {
        await_first_apply(&source);
        host_for(&source).and_then(|host| send(&host, &keys, rating))
    });

    cx.spawn(async move |cx| {
        let answer = call.await;
        let settled = settled(&rows, rating, &answer);

        cx.update(|cx| {
            library.update(cx, |library, cx| {
                library.settle_ratings(&settled, cx);

                if let Err(e) = &answer {
                    log::warn!("{}: rating {} tracks: {e}", rows[0].source, rows.len());
                    library.rating_refused(&rows[0].title, e, cx);
                }
            });

            cx.default_global::<Outbox>().sending = false;
            drain(cx);
        })
        .ok();
    })
    .detach();
}

/// Asks for the rating of every row the plugin has in the library, so a change made elsewhere
/// shows. Returns whether any row moved.
pub(crate) fn refresh(host: &Host, db_path: &Path, source: &str) -> bool {
    if !crate::plugins::rates(host) {
        return false;
    }

    let mut conn = match store::open(db_path) {
        Ok(conn) => conn,
        Err(e) => {
            log::warn!("{source}: opening the library for ratings: {e}");
            return false;
        }
    };
    let keys = match members::keys(&conn, source) {
        Ok(keys) => keys,
        Err(e) => {
            log::warn!("{source}: reading rows for their ratings: {e}");
            return false;
        }
    };

    let mut moved = 0;
    for chunk in keys.chunks(wire::MAX_ENTRIES) {
        let params = json!({ "items": chunk });
        let answer = host
            .call("source.ratings", params, host.timeouts().listing)
            .and_then(wire::decode::<RatingsAnswer>);

        let rated: Vec<(String, u8)> = match answer {
            Ok(answer) => answer.ratings.into_iter().collect(),
            Err(e) => {
                log::info!("{source}: no ratings for its library rows: {e}");
                break;
            }
        };

        match members::set_ratings(&mut conn, source, &rated) {
            Ok(changed) => moved += changed,
            Err(e) => log::warn!("{source}: keeping its ratings: {e}"),
        }
    }

    moved > 0
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use rox_plugins::{HostConfig, Kind, manifest};

    use super::*;

    pub(crate) fn echo(tmp: &tempfile::TempDir, config: serde_json::Value) -> Option<Host> {
        let dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../rox-plugins/tests/fixtures/echo");
        let manifest = manifest::load(&dir, Kind::Plugin).expect("the fixture's manifest loads");

        if let Err(e) = manifest::entry_for(&manifest, &dir) {
            eprintln!("skipping the echo fixture tests: {e}");
            return None;
        }

        let mut config = HostConfig::new(dir, manifest, config, tmp.path().join("data"));
        config.backoff = [Duration::ZERO; 4];
        config.timeouts.listing = Duration::from_millis(1500);

        Some(Host::new(config))
    }

    /// The fixture with `ratings` declared, copied so the shared one stays as it is.
    fn rating_echo(tmp: &tempfile::TempDir) -> Option<Host> {
        let from =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../rox-plugins/tests/fixtures/echo");
        let dir = tmp.path().join("echo");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(from.join("echo.py"), dir.join("echo.py")).unwrap();

        let mut declared: serde_json::Value =
            serde_json::from_slice(&std::fs::read(from.join("plugin.json")).unwrap()).unwrap();
        declared["capabilities"]["source"]["ratings"] = json!(true);
        std::fs::write(dir.join("plugin.json"), declared.to_string()).unwrap();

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

    fn row(id: i64, key: &str, before: u8) -> Sent {
        Sent {
            id,
            source: "plugin:echo".into(),
            key: key.into(),
            title: key.into(),
            before,
        }
    }

    fn keys(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|key| key.to_string()).collect()
    }

    #[test]
    fn a_rating_set_comes_back_on_the_plugins_scale() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, json!({})) else {
            return;
        };

        let held = send(&host, &keys(&["t1", "t2"]), 70).unwrap();
        assert_eq!(held["t1"], 80, "the fixture keeps whole stars");
        assert_eq!(held["t2"], 80);

        host.stop("test over");
    }

    #[test]
    fn a_cleared_rating_is_sent_as_zero() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, json!({})) else {
            return;
        };

        assert_eq!(send(&host, &keys(&["t1"]), 0).unwrap()["t1"], 0);

        host.stop("test over");
    }

    #[test]
    fn a_null_answer_took_the_rating_as_sent() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, json!({"rate_null": true})) else {
            return;
        };

        assert_eq!(send(&host, &keys(&["t1"]), 60).unwrap()["t1"], 60);

        host.stop("test over");
    }

    #[test]
    fn a_refusal_and_a_timeout_both_fail_the_call() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(refusing) = echo(&tmp, json!({"refuse": "source.rate"})) else {
            return;
        };
        let err = send(&refusing, &keys(&["t1"]), 60).unwrap_err();
        assert!(err.contains("read only"), "{err}");
        refusing.stop("test over");

        let slow = echo(&tmp, json!({"sleep": {"source.rate": 3}})).unwrap();
        let err = send(&slow, &keys(&["t1"]), 60).unwrap_err();
        assert!(err.contains("no answer within"), "{err}");
        slow.stop("test over");
    }

    #[test]
    fn a_refresh_says_whether_a_rating_moved() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = rating_echo(&tmp) else {
            return;
        };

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
        members::pick(&mut conn, "plugin:echo", &rows).unwrap();

        assert!(
            !refresh(&host, &db_path, "plugin:echo"),
            "both unrated on both sides"
        );

        send(&host, &keys(&["t1"]), 60).unwrap();
        assert!(
            refresh(&host, &db_path, "plugin:echo"),
            "t1 was rated on the service"
        );
        assert!(
            !refresh(&host, &db_path, "plugin:echo"),
            "a second ask moves nothing"
        );

        host.stop("test over");
    }

    #[test]
    fn an_answer_settles_on_the_plugins_word_and_a_failure_on_what_was_there() {
        let rows = [row(1, "t1", 40), row(2, "t2", 0)];

        let answered = Ok(HashMap::from([("t1".to_string(), 80)]));
        assert_eq!(
            settled(&rows, 70, &answered),
            [(1, 70, 80), (2, 70, 70)],
            "a key the answer left out took the rating as sent"
        );

        let failed = Err("offline".to_string());
        assert_eq!(settled(&rows, 70, &failed), [(1, 70, 40), (2, 70, 0)]);
    }
}
