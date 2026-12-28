//! The lookup of one track that somebody asked for by name, by the rules of a run: only a sure
//! match is saved, never over a sheet that's there, and its request takes a turn among a run's.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rox_core::settings::lyrics_dir;
use rox_library::lyrics::{Lyrics, Subject};
use rox_net::providers::{LyricsAnswer, LyricsProvider as _, lrclib::Lrclib};
use rox_services::lyrics::{self, LyricsTarget};
use rox_services::lyrics_lookup::{Found, judge, named};

use super::{Desk, Progress, ask_paced};

pub enum Outcome {
    /// The track's sheet, and whether this lookup is what saved it.
    Held {
        sheet: Lyrics,
        saved: bool,
    },
    /// A sure match that couldn't be written.
    Unsaved {
        sheet: Lyrics,
        error: String,
    },
    /// The user marked the track as having no lyrics.
    Marked,
    /// How many matches there were, none of them sure enough to save.
    Unsure(usize),
    NoMatch,
}

static ASKING: AtomicBool = AtomicBool::new(false);

/// Held by the one lookup that may be out at a time.
pub struct Turn(());

impl Turn {
    pub fn take() -> Option<Turn> {
        (!ASKING.swap(true, Ordering::AcqRel)).then_some(Turn(()))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        ASKING.store(false, Ordering::Release);
    }
}

/// What the track has already, which needs nobody asked.
pub fn held(subject: &Subject, linked: &[Subject], dir: &Path) -> Option<Outcome> {
    match lyrics::find_sheet(subject, linked, dir) {
        (Some(sheet), _) => Some(Outcome::Held {
            sheet,
            saved: false,
        }),
        (None, true) => Some(Outcome::Marked),
        (None, false) => None,
    }
}

/// Blocks on the network. An error is why nobody could answer for the track.
pub fn look_up_live(target: &LyricsTarget, linked: &[Subject]) -> Result<Outcome, String> {
    look_up(target, linked, &Desk::live(&lyrics_dir(), &|_| {}))
}

pub(super) fn look_up(
    target: &LyricsTarget,
    linked: &[Subject],
    desk: &Desk,
) -> Result<Outcome, String> {
    let subject = &target.subject;
    if let Some(held) = held(subject, linked, desk.dir) {
        return Ok(held);
    }

    // With its drive unplugged, a track's own sheet can't be told from one it never had.
    if target.file().is_some_and(|file| !file.is_file()) {
        return Err("the track's file isn't there right now, so nothing was looked up".into());
    }

    let text = match find(target, desk)? {
        Found::Sure(text) => text,
        Found::Unsure(count) => return Ok(Outcome::Unsure(count)),
        Found::Nothing => return Ok(Outcome::NoMatch),
    };

    let into = (desk.target)(subject);
    let saved = match lyrics::save_if_bare(subject, linked, &into, &text, desk.dir) {
        Ok(saved) => saved,

        Err(e) => {
            return Ok(Outcome::Unsaved {
                sheet: Lyrics::from_text(text, into),
                error: e.to_string(),
            });
        }
    };

    match held(subject, linked, desk.dir) {
        Some(Outcome::Held { sheet, .. }) => Ok(Outcome::Held { sheet, saved }),
        Some(other) => Ok(other),
        None => Err("the lyrics were saved but couldn't be read back".into()),
    }
}

/// The track's own source first, whose answer is sure by itself, then the providers.
fn find(target: &LyricsTarget, desk: &Desk) -> Result<Found, String> {
    let mut failed = None;
    if let Some(plugin) = &target.plugin {
        match plugin.ask(&target.query) {
            Ok(Some(own)) => return Ok(Found::Sure(own.text)),
            Ok(None) => {}
            Err(e) => failed = Some(format!("{}: {e}", plugin.label)),
        }
    }

    let providers = (desk.providers)();
    let mut found = Found::Nothing;
    if !providers.is_empty() && named(target) {
        if providers.contains(&Lrclib.name().into_owned())
            && let Some(left) = quiet_for(desk)
        {
            return Err(format!(
                "the lyrics provider asked rox to wait another {} s before the next request",
                left.as_secs() + 1
            ));
        }

        let answer = ask_paced(&target.query, desk, &Progress::default())
            .ok_or("the lookup was stopped")?
            .map_err(|e| format!("the lookup failed: {e}"))?;
        let LyricsAnswer {
            found: matches,
            failed: extra,
        } = answer;
        found = judge(matches);
        failed = failed.or(extra);
    }

    match (found, failed) {
        (Found::Sure(text), _) => Ok(Found::Sure(text)),
        (_, Some(error)) => Err(format!("the lookup failed: {error}")),
        (found, None) => Ok(found),
    }
}

fn quiet_for(desk: &Desk) -> Option<Duration> {
    let until = desk.pacer.lock().unwrap().quiet_until?;

    until.checked_duration_since(Instant::now())
}
