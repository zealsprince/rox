use gpui::App;
use rox_plugins::Host;
use serde_json::{Value, json};

use crate::plugins::running;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Play {
    Started,
    Counted { started: u64 },
}

/// Tells a plugin that declares `plays` its track started or counted as a play. Nothing is
/// queued or retried, and a failure is only logged.
pub(crate) fn report(source: &str, key: &str, play: Play, cx: &mut App) {
    let Some(running) = running(source) else {
        return;
    };
    if !reports_plays(&running.host) {
        return;
    }

    let host = running.host.clone();
    let source = source.to_string();
    let key = key.to_string();

    cx.background_executor()
        .spawn(async move {
            if let Err(e) = send(&host, &key, play) {
                log::warn!("{source}: reporting a play failed: {e}");
            }
        })
        .detach();
}

fn reports_plays(host: &Host) -> bool {
    host.manifest()
        .capabilities
        .source
        .as_ref()
        .is_some_and(|cap| cap.plays)
}

fn send(host: &Host, key: &str, play: Play) -> Result<(), String> {
    let (method, params) = request(key, play);
    host.call(method, params, host.timeouts().listing)
        .map(|_| ())
}

fn request(key: &str, play: Play) -> (&'static str, Value) {
    match play {
        Play::Started => ("source.playing", json!({ "key": key })),
        Play::Counted { started } => ("source.played", json!({ "key": key, "started": started })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_and_a_counted_play_are_their_own_requests() {
        assert_eq!(
            request("t1", Play::Started),
            ("source.playing", json!({ "key": "t1" }))
        );
        assert_eq!(
            request(
                "t1",
                Play::Counted {
                    started: 1_765_000_000
                }
            ),
            (
                "source.played",
                json!({ "key": "t1", "started": 1_765_000_000 })
            )
        );
    }

    #[test]
    fn a_failed_report_is_an_error_and_an_answer_is_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = crate::plugin_ratings::tests::echo(&tmp, json!({})) else {
            return;
        };
        assert!(send(&host, "t1", Play::Started).is_ok());
        assert!(send(&host, "t1", Play::Counted { started: 1 }).is_ok());
        host.stop("test over");

        let refusing =
            crate::plugin_ratings::tests::echo(&tmp, json!({ "refuse": "source.played" })).unwrap();
        let err = send(&refusing, "t1", Play::Counted { started: 1 }).unwrap_err();
        assert!(err.contains("read only"), "{err}");
        refusing.stop("test over");
    }
}
