//! Looks up lyrics when a track starts, with or without a Lyrics panel to show them. Off unless
//! the user turns it on, since it's playback going online.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{Context, Entity, EventEmitter, Subscription};

use rox_core::settings::lyrics_dir;
use rox_library::cue::TrackKey;
use rox_library::lyrics::Subject;
use rox_net::providers::{self, LyricsCandidate};

use crate::catalog::Library;
use crate::lyrics::{self, LyricsTarget};
use crate::player::Player;

/// Skipping through tracks sends nothing for the ones passed over.
const SETTLE: Duration = Duration::from_secs(2);

const SURE_CONFIDENCE: f32 = 0.9;

/// A lookup wrote a sheet for this subject.
pub struct LyricsSaved(pub Subject);

#[derive(Debug, PartialEq)]
pub enum Found {
    Sure(String),
    Unsure(usize),
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Outcome {
    Settled,
    Unsure(usize),
}

/// A track, and the title revision when it's a station, whose songs are looked up one by one.
type Heard = (TrackKey, u64);

#[derive(Default)]
struct Watch {
    current: Option<Heard>,
    generation: u64,
}

impl Watch {
    /// The generation to look up under, when `now` has just started.
    fn advance(&mut self, on: bool, playing: bool, now: Option<Heard>) -> Option<u64> {
        let now = now.filter(|_| on);
        if now == self.current {
            return None;
        }

        // A track restored paused at launch waits for the user to press play.
        self.current = now.filter(|_| playing);
        self.generation += 1;

        self.current.is_some().then_some(self.generation)
    }

    fn holds(&self, generation: u64) -> bool {
        self.generation == generation && self.current.is_some()
    }

    fn restart(&mut self) {
        self.current = None;
        self.generation += 1;
    }
}

pub struct LyricsLookup {
    player: Entity<Player>,
    library: Entity<Library>,
    watch: Watch,
    /// One lookup per subject and session.
    outcomes: HashMap<Subject, Outcome>,
    _player_changed: Subscription,
}

impl EventEmitter<LyricsSaved> for LyricsLookup {}

impl LyricsLookup {
    pub fn new(player: &Entity<Player>, library: &Entity<Library>, cx: &mut Context<Self>) -> Self {
        let _player_changed =
            crate::player::observe_clock(player, cx, |this: &mut Self, _, cx| this.tick(cx));

        LyricsLookup {
            player: player.clone(),
            library: library.clone(),
            watch: Watch::default(),
            outcomes: HashMap::new(),
            _player_changed,
        }
    }

    /// How many matches a lookup found when none was sure enough to save.
    pub fn unsure(&self, subject: &Subject) -> Option<usize> {
        match self.outcomes.get(subject)? {
            Outcome::Unsure(count) => Some(*count),
            Outcome::Settled => None,
        }
    }

    /// The user asked to look again, so the session's answer no longer counts.
    pub fn forget(&mut self, subject: &Subject, cx: &mut Context<Self>) {
        if self.outcomes.remove(subject).is_some() {
            cx.notify();
        }

        self.watch.restart();
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let on = providers::lyrics_on_start();
        if !on && self.watch.current.is_none() {
            return;
        }

        let player = self.player.read(cx);
        let now = player.now_playing().map(|now| {
            let rev = match now.live {
                true => player.title_rev().unwrap_or(0),
                false => 0,
            };
            (now.key, rev)
        });

        if let Some(generation) = self.watch.advance(on, player.is_playing(), now) {
            self.start(generation, cx);
        }
    }

    fn start(&mut self, generation: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;

            let due = this.update(cx, |this, cx| this.due(generation, cx));
            let Ok(Some((target, linked))) = due else {
                return;
            };

            let subject = target.subject.clone();
            let online = crate::enrichment::lyrics_available();
            let found = cx
                .background_executor()
                .spawn({
                    let linked = linked.clone();
                    async move {
                        let (sheet, marked) =
                            lyrics::find_sheet(&target.subject, &linked, &lyrics_dir());
                        if sheet.is_some() || marked {
                            return None;
                        }

                        Some(search(&target, online))
                    }
                })
                .await;
            let Some(found) = found else {
                return;
            };

            let landed = this.update(cx, |this, cx| this.land(generation, &subject, &found, cx));
            let (Ok(true), Found::Sure(text)) = (landed, found) else {
                return;
            };

            let saved = cx
                .background_executor()
                .spawn({
                    let subject = subject.clone();
                    async move {
                        let target = lyrics::save_target(&subject);
                        lyrics::save_if_bare(&subject, &linked, &target, &text, &lyrics_dir())
                    }
                })
                .await;

            match saved {
                Ok(true) => {
                    this.update(cx, |_, cx| cx.emit(LyricsSaved(subject))).ok();
                }

                Ok(false) => {}

                Err(e) => log::warn!(
                    "lyrics lookup: saving failed: {}",
                    crate::tag_errors::describe_lyrics(&e)
                ),
            }
        })
        .detach();
    }

    fn due(&self, generation: u64, cx: &Context<Self>) -> Option<(LyricsTarget, Vec<Subject>)> {
        if !self.watch.holds(generation) || !providers::lyrics_on_start() {
            return None;
        }

        let (key, rev) = self.watch.current.as_ref()?;
        let song = (*rev > 0)
            .then(|| self.player.read(cx).live_title())
            .flatten();
        let target = lyrics::target_for(&self.library, key, song.as_ref(), cx)?;

        if self.outcomes.contains_key(&target.subject)
            || !askable(&target, crate::enrichment::lyrics_available())
        {
            return None;
        }

        let linked = lyrics::linked_subjects(&self.library, &target.subject, cx);
        Some((target, linked))
    }

    /// False for an answer whose track has gone. It leaves no outcome, so the track is looked up
    /// again when it next plays.
    fn land(
        &mut self,
        generation: u64,
        subject: &Subject,
        found: &Found,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.watch.holds(generation) || !providers::lyrics_on_start() {
            return false;
        }

        let outcome = match found {
            Found::Unsure(count) => Outcome::Unsure(*count),
            Found::Sure(_) | Found::Nothing => Outcome::Settled,
        };
        self.outcomes.insert(subject.clone(), outcome);
        cx.notify();

        true
    }
}

/// Whether there's an artist and a title to ask the providers by.
pub fn named(target: &LyricsTarget) -> bool {
    !target.query.artist.is_empty() && !target.query.title.is_empty()
}

fn askable(target: &LyricsTarget, online: bool) -> bool {
    target.plugin.is_some() || (online && named(target))
}

fn search(target: &LyricsTarget, online: bool) -> Found {
    let own = target
        .plugin
        .as_ref()
        .and_then(|plugin| lyrics::ask_own(plugin, &target.query));

    decide(own, || {
        if !online || !named(target) {
            return Ok(Vec::new());
        }

        crate::enrichment::search_lyrics(&target.query)
    })
}

/// The track's own source answers for this very track, so its sheet clears the bar by itself and
/// the providers aren't asked.
fn decide(
    own: Option<LyricsCandidate>,
    ask: impl FnOnce() -> Result<Vec<LyricsCandidate>, String>,
) -> Found {
    if let Some(own) = own {
        return Found::Sure(own.text);
    }

    let found = ask().unwrap_or_else(|e| {
        log::warn!("lyrics lookup: {e}");
        Vec::new()
    });

    judge(found)
}

/// What to make of a lookup's matches: the one sure enough to save, if any.
pub fn judge(found: Vec<LyricsCandidate>) -> Found {
    let count = found.len();

    // A word-timed sheet can be ranked ahead of a slightly better match, so the first one over
    // the bar isn't always the first.
    match found.into_iter().find(|c| c.confidence >= SURE_CONFIDENCE) {
        Some(sure) => Found::Sure(sure.text),
        None if count > 0 => Found::Unsure(count),
        None => Found::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use rox_net::providers::TrackQuery;

    use super::*;
    use crate::lyrics::PluginLyrics;

    fn heard(name: &str) -> Option<Heard> {
        Some((TrackKey::from(PathBuf::from(name)), 0))
    }

    fn candidate(text: &str, confidence: f32) -> LyricsCandidate {
        LyricsCandidate {
            provider: "test".into(),
            artist: String::new(),
            title: String::new(),
            album: String::new(),
            duration_secs: None,
            synced: false,
            text: text.to_string(),
            confidence,
            hint: None,
        }
    }

    fn target(artist: &str, plugin: bool) -> LyricsTarget {
        LyricsTarget {
            subject: Subject::File("/music/a.flac".into()),
            query: TrackQuery {
                artist: artist.to_string(),
                title: "Song".to_string(),
                album: String::new(),
                duration_secs: None,
            },
            plugin: plugin.then(|| PluginLyrics {
                source: "plugin:demo".into(),
                key: "a".into(),
                label: "Demo".into(),
            }),
        }
    }

    #[test]
    fn a_track_is_due_once_as_it_starts() {
        let mut watch = Watch::default();

        let first = watch.advance(true, true, heard("a")).expect("a start");
        assert!(watch.holds(first));
        assert_eq!(watch.advance(true, true, heard("a")), None, "still on it");
        assert_eq!(watch.advance(true, false, heard("a")), None);
        assert!(watch.holds(first), "a pause keeps the lookup");
    }

    #[test]
    fn a_skip_drops_the_lookup_it_passed() {
        let mut watch = Watch::default();
        let first = watch.advance(true, true, heard("a")).unwrap();
        let second = watch.advance(true, true, heard("b")).unwrap();

        assert!(!watch.holds(first));
        assert!(watch.holds(second));

        assert_eq!(watch.advance(true, true, None), None);
        assert!(!watch.holds(second), "and so does playback ending");
    }

    #[test]
    fn nothing_is_due_while_off_or_paused() {
        let mut watch = Watch::default();
        assert_eq!(watch.advance(false, true, heard("a")), None);
        assert_eq!(watch.advance(true, false, heard("a")), None);

        let started = watch
            .advance(true, true, heard("a"))
            .expect("due on pressing play");
        assert_eq!(watch.advance(false, true, heard("a")), None);
        assert!(!watch.holds(started), "turning it off drops the lookup");
    }

    #[test]
    fn a_stations_next_song_is_a_new_start() {
        let mut watch = Watch::default();
        let station = TrackKey::from(PathBuf::from("station"));

        let first = watch
            .advance(true, true, Some((station.clone(), 1)))
            .unwrap();
        assert!(watch.advance(true, true, Some((station, 2))).is_some());
        assert!(!watch.holds(first));
    }

    #[test]
    fn looking_again_makes_the_playing_track_due() {
        let mut watch = Watch::default();
        let first = watch.advance(true, true, heard("a")).unwrap();
        watch.restart();

        assert!(!watch.holds(first));
        assert!(watch.advance(true, true, heard("a")).is_some());
    }

    #[test]
    fn a_track_needs_a_name_or_its_own_source() {
        assert!(askable(&target("Artist", false), true));
        assert!(!askable(&target("", false), true));
        assert!(!askable(&target("Artist", false), false), "providers off");
        assert!(askable(&target("", true), false));
    }

    #[test]
    fn only_a_best_match_at_the_bar_is_sure() {
        let sure = decide(None, || {
            Ok(vec![
                candidate("best", SURE_CONFIDENCE),
                candidate("next", 0.5),
            ])
        });
        assert_eq!(sure, Found::Sure("best".into()));

        let unsure = decide(None, || {
            Ok(vec![candidate("best", 0.89), candidate("next", 0.5)])
        });
        assert_eq!(unsure, Found::Unsure(2));

        assert_eq!(decide(None, || Ok(Vec::new())), Found::Nothing);
        assert_eq!(decide(None, || Err("offline".into())), Found::Nothing);
    }

    #[test]
    fn a_tracks_own_sheet_keeps_the_providers_out() {
        let own = decide(Some(candidate("own", 1.0)), || {
            panic!("the providers were asked")
        });
        assert_eq!(own, Found::Sure("own".into()));
    }
}
