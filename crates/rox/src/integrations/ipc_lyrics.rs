//! Looks up the lyrics of one track for a socket client, with the providers and the save place
//! the user picked.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::App;
use serde_json::{Value, json};

use rox_core::settings::lyrics_dir;
use rox_ipc::{Request, RpcError};
use rox_library::cue::TrackKey;
use rox_panel_api::panel::AppState;
use rox_services::lyrics::{LyricsTarget, linked_subjects, target_for};
use rox_services::lyrics_lookup::named;

use super::ipc::NO_LYRICS_PROVIDER;
use super::ipc_track::{sheet_json, timing, unknown_key};
use crate::lyrics_job::single::{self, Outcome, Turn};

/// Inside the 30 seconds the socket gives any answer. The lookup itself goes on and saves.
const ANSWER_WITHIN: Duration = Duration::from_secs(25);

const RUNNING: &str = "another lyrics lookup is still running; try again in a moment";

const STILL_LOOKING: &str = "the lyrics lookup is taking longer than 25 seconds; it goes on, and \
                             the track has the lyrics once a sure match is saved";

const NO_SONG: &str = "the station hasn't named a song, so there's nothing to look up";

const NO_NAME: &str = "the track has no artist or no title, and lyrics are looked up by both";

const CUE_TRACK: &str = "this is a cue track, and rox keeps one set of lyrics for the whole file, \
                         so nothing was looked up";

pub fn look_up(state: &AppState, request: Request, cx: &mut App) {
    let (_, params, responder) = request.into_parts();
    let (key, target, timing) = match asked(state, &params, cx) {
        Ok(asked) => asked,
        Err(e) => return responder.respond(Err(e)),
    };
    let linked = linked_subjects(&state.library, &target.subject, cx);
    let library = state.library.clone();

    // Whichever comes first answers, the lookup or the limit.
    let responder = Rc::new(RefCell::new(Some(responder)));
    let answer = {
        let responder = responder.clone();
        move |result| {
            if let Some(responder) = responder.borrow_mut().take() {
                responder.respond(result);
            }
        }
    };

    cx.spawn({
        let answer = answer.clone();
        async move |cx| {
            cx.background_executor().timer(ANSWER_WITHIN).await;
            answer(Err(RpcError::app(STILL_LOOKING)));
        }
    })
    .detach();

    cx.spawn(async move |cx| {
        let held = cx
            .background_executor()
            .spawn({
                let (subject, linked) = (target.subject.clone(), linked.clone());
                async move { single::held(&subject, &linked, &lyrics_dir()) }
            })
            .await;
        if let Some(held) = held {
            return answer(Ok(outcome_json(&key, &target, &held, timing)));
        }

        if let Some(refused) = refusal(&key, &target) {
            return answer(Err(RpcError::app(refused)));
        }
        let Some(_turn) = Turn::take() else {
            return answer(Err(RpcError::app(RUNNING)));
        };

        let (target, outcome) = cx
            .background_executor()
            .spawn(async move {
                let outcome = single::look_up_live(&target, &linked);
                (target, outcome)
            })
            .await;

        if let Ok(Outcome::Held { saved: true, .. }) = &outcome {
            cx.update(|cx| crate::lyrics::saved(&target.subject, &library, cx))
                .ok();
        }
        answer(match outcome {
            Ok(outcome) => Ok(outcome_json(&key, &target, &outcome, timing)),
            Err(reason) => Err(RpcError::app(reason)),
        });
    })
    .detach();
}

/// The track named by `key`, or the playing one, as the Lyrics panel would look it up.
fn asked(
    state: &AppState,
    params: &Value,
    cx: &App,
) -> Result<(TrackKey, LyricsTarget, bool), RpcError> {
    let timing = timing(params).map_err(RpcError::invalid_params)?;
    let player = state.player.read(cx);
    let playing = player.now_playing().map(|now| now.key);

    let key = match params.get("key") {
        None | Some(Value::Null) => playing
            .clone()
            .ok_or_else(|| RpcError::app("nothing is playing"))?,

        Some(Value::String(fragment)) => {
            let key = super::ipc::key_for(fragment);
            if playing.as_ref() != Some(&key) && state.library.read(cx).stored_row(&key).is_none() {
                return Err(unknown_key(fragment));
            }
            key
        }

        Some(_) => {
            return Err(RpcError::invalid_params(
                "look_up_lyrics takes {\"key\"?: \"..\", \"timing\"?: bool}",
            ));
        }
    };

    let live = (playing.as_ref() == Some(&key))
        .then(|| player.live_title())
        .flatten();
    let target = target_for(&state.library, &key, live.as_ref(), cx)
        .ok_or_else(|| RpcError::app(NO_SONG))?;

    Ok((key, target, timing))
}

/// Why nobody can be asked about the track. One from a server or a plugin always has its own
/// source to ask.
fn refusal(key: &TrackKey, target: &LyricsTarget) -> Option<&'static str> {
    if whole_file(key) {
        return Some(CUE_TRACK);
    }
    if target.plugin.is_some() {
        return None;
    }
    if !named(target) {
        return Some(NO_NAME);
    }

    (!rox_services::enrichment::lyrics_available()).then_some(NO_LYRICS_PROVIDER)
}

fn outcome_json(key: &TrackKey, target: &LyricsTarget, outcome: &Outcome, timing: bool) -> Value {
    let (lyrics, saved, reason) = match outcome {
        Outcome::Held { sheet, saved } => (sheet_json(sheet, timing), *saved, None),

        Outcome::Unsaved { sheet, error } => {
            let mut lyrics = sheet_json(sheet, timing);
            lyrics["source"] = Value::Null;
            lyrics["file"] = Value::Null;
            let reason = format!("a sure match was found but couldn't be saved: {error}");
            (lyrics, false, Some(reason))
        }

        Outcome::Marked => (
            Value::Null,
            false,
            Some("the track is marked as having no lyrics, so nothing was looked up".into()),
        ),

        Outcome::Unsure(count) => (
            Value::Null,
            false,
            Some(format!(
                "{count} found, none sure enough to save; the user can pick one in rox with \
                 Find Lyrics Online"
            )),
        ),

        Outcome::NoMatch => (
            Value::Null,
            false,
            Some("no lyrics were found for this track".into()),
        ),
    };
    let note = (whole_file(key) && !lyrics.is_null()).then_some(WHOLE_FILE);

    json!({
        "key": key.to_fragment(),
        "artist": target.query.artist,
        "title": target.query.title,
        "found": !lyrics.is_null(),
        "saved": saved,
        "lyrics": lyrics,
        "reason": reason,
        "note": note,
    })
}

/// A cue track, whose lyrics are kept with the file it shares with the rest of the disc.
fn whole_file(key: &TrackKey) -> bool {
    key.is_local() && key.sub > 0
}

const WHOLE_FILE: &str = "this is a cue track, and rox keeps one set of lyrics for the whole \
                          file, so they may belong to another track of it";

#[cfg(test)]
mod tests {
    use super::*;
    use rox_library::lyrics::{Lyrics, Source, Subject};
    use rox_net::providers::TrackQuery;

    fn target() -> LyricsTarget {
        LyricsTarget {
            subject: Subject::File("/m/disc.flac".into()),
            query: TrackQuery {
                artist: "Artist".into(),
                title: "Song".into(),
                album: String::new(),
                duration_secs: None,
            },
            plugin: None,
        }
    }

    fn sheet() -> Lyrics {
        Lyrics::from_text("[00:01.00]words".into(), Source::Tag)
    }

    #[test]
    fn an_answer_says_what_was_found_saved_and_why_not() {
        let key = TrackKey::from(std::path::PathBuf::from("/m/disc.flac"));
        let answer = |outcome| outcome_json(&key, &target(), &outcome, false);

        let held = answer(Outcome::Held {
            sheet: sheet(),
            saved: true,
        });
        assert_eq!(
            (&held["found"], &held["saved"]),
            (&json!(true), &json!(true))
        );
        assert_eq!(held["lyrics"]["text"], "words");
        assert!(held["reason"].is_null() && held["note"].is_null());

        let unsaved = answer(Outcome::Unsaved {
            sheet: sheet(),
            error: "read-only".into(),
        });
        assert_eq!(unsaved["found"], true);
        assert_eq!(unsaved["saved"], false);
        assert!(unsaved["lyrics"]["source"].is_null());
        assert!(unsaved["reason"].as_str().unwrap().contains("read-only"));

        for outcome in [Outcome::Marked, Outcome::Unsure(3), Outcome::NoMatch] {
            let none = answer(outcome);
            assert_eq!(none["found"], false);
            assert!(none["lyrics"].is_null() && none["reason"].is_string());
        }
    }

    #[test]
    fn a_cue_tracks_answer_says_the_lyrics_are_the_whole_files() {
        let mut key = TrackKey::from(std::path::PathBuf::from("/m/disc.flac"));
        key.sub = 3;
        let held = Outcome::Held {
            sheet: sheet(),
            saved: false,
        };
        assert!(outcome_json(&key, &target(), &held, true)["note"].is_string());
        assert!(outcome_json(&key, &target(), &Outcome::NoMatch, true)["note"].is_null());
    }

    #[test]
    fn cue_tracks_and_tracks_nobody_can_ask_about_are_refused() {
        let mut bare = target();
        bare.query.artist.clear();
        let mut key = TrackKey::from(std::path::PathBuf::from("/m/disc.flac"));
        assert_eq!(refusal(&key, &bare), Some(NO_NAME));

        bare.plugin = Some(rox_services::lyrics::PluginLyrics {
            source: "plugin:demo".into(),
            key: "a".into(),
            label: "Demo".into(),
        });
        assert_eq!(refusal(&key, &bare), None);

        key.sub = 2;
        assert_eq!(refusal(&key, &bare), Some(CUE_TRACK));
    }
}
