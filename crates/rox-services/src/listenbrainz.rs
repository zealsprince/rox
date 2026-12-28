use gpui::{Context, Entity, Subscription};

use rox_core::settings::{self, Settings};
use rox_library::text_tags::{credit_line, names_of};
use rox_net::listenbrainz::{self, Listen};

use crate::lastfm::{Crossed, Scrobbler, Started, save_account};

const BACKLOG_CAP: usize = 100;

#[derive(Clone, PartialEq)]
pub enum Status {
    Off,
    Unverified,
    Connected(String),
    Invalid,
    Failed(String),
}

pub struct ListenBrainz {
    config: settings::ListenBrainz,
    on_file: settings::ListenBrainz,
    backlog: Vec<Listen>,
    validation: u64,
    sending: bool,
    status: Status,
    _started: Subscription,
    _crossed: Subscription,
}

impl ListenBrainz {
    pub fn new(scrobbler: &Entity<Scrobbler>, cx: &mut Context<Self>) -> Self {
        let _started = cx.subscribe(scrobbler, |this: &mut Self, _, event: &Started, cx| {
            this.now_playing(event, cx);
        });
        let _crossed = cx.subscribe(scrobbler, |this: &mut Self, _, event: &Crossed, cx| {
            this.crossed(event, cx);
        });
        let config = Settings::load().accounts.listenbrainz;
        let status = if config.token.is_empty() {
            Status::Off
        } else {
            match &config.username {
                Some(name) => Status::Connected(name.clone()),
                None => Status::Unverified,
            }
        };
        let mut this = ListenBrainz {
            on_file: config.clone(),
            config,
            backlog: Vec::new(),
            validation: 0,
            sending: false,
            status,
            _started,
            _crossed,
        };

        if this.status == Status::Unverified {
            this.validate(cx);
        }
        this
    }

    pub fn config(&self) -> &settings::ListenBrainz {
        &self.config
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn pending(&self) -> usize {
        self.backlog.len()
    }

    pub fn connected(&self) -> bool {
        !self.config.token.is_empty()
    }

    fn persist(&mut self) {
        save_account(
            &mut self.on_file,
            &self.config,
            |s| &mut s.accounts.listenbrainz,
            settings::lay_changes,
        );
    }

    pub fn settled(&self, url: &str, token: &str) -> bool {
        self.config.url == url.trim()
            && self.config.token == token.trim()
            && !matches!(self.status, Status::Off | Status::Failed(_))
    }

    pub fn connect(&mut self, url: String, token: String, cx: &mut Context<Self>) {
        self.config.url = url.trim().to_string();
        self.config.token = token.trim().to_string();
        self.config.username = None;
        self.persist();
        if self.config.token.is_empty() {
            self.status = Status::Off;
            cx.notify();
            return;
        }
        self.validate(cx);
    }

    pub fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.config.token.clear();
        self.config.username = None;
        self.persist();
        self.backlog.clear();
        self.status = Status::Off;
        cx.notify();
    }

    fn validate(&mut self, cx: &mut Context<Self>) {
        if self.config.token.is_empty() {
            return;
        }
        self.validation += 1;
        let validation = self.validation;
        self.status = Status::Unverified;
        cx.notify();
        let root = listenbrainz::api_root(&self.config.url);
        let token = self.config.token.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { listenbrainz::validate_token(&root, &token) })
                .await;
            this.update(cx, |this, cx| {
                if this.validation != validation {
                    return;
                }
                match result {
                    Ok(Some(name)) => {
                        this.config.username = Some(name.clone());
                        this.status = Status::Connected(name);
                        this.persist();
                    }
                    Ok(None) => {
                        this.config.username = None;
                        this.status = Status::Invalid;
                        this.persist();
                    }
                    Err(e) => {
                        log::warn!("listenbrainz: validate: {e}");
                        this.status = Status::Failed(e.message);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn now_playing(&mut self, event: &Started, cx: &mut Context<Self>) {
        if !self.connected() || event.artist.is_empty() || event.title.is_empty() {
            return;
        }
        let listen = credited(
            Listen::new(
                credit_line(&event.artist),
                event.title.clone(),
                event.album.clone(),
                event.duration_secs,
                None,
            ),
            &event.artist,
            &event.artist_ids,
        );
        let root = listenbrainz::api_root(&self.config.url);
        let token = self.config.token.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { listenbrainz::submit(&root, &token, "playing_now", &[listen]) })
                .await;
            if let Err(e) = result {
                let rejected = e.token_rejected();
                log::warn!("listenbrainz: playing now: {e}");
                if rejected {
                    this.update(cx, |this, cx| this.token_rejected(cx)).ok();
                }
            }
        })
        .detach();
    }

    fn crossed(&mut self, event: &Crossed, cx: &mut Context<Self>) {
        if !self.connected() || event.artist.is_empty() || event.title.is_empty() {
            return;
        }
        enqueue(
            &mut self.backlog,
            credited(
                Listen::new(
                    credit_line(&event.artist),
                    event.title.clone(),
                    event.album.clone(),
                    event.duration_secs,
                    Some(event.started),
                ),
                &event.artist,
                &event.artist_ids,
            ),
        );
        self.flush(cx);
    }

    fn flush(&mut self, cx: &mut Context<Self>) {
        if self.sending || self.backlog.is_empty() || !self.connected() {
            return;
        }
        self.sending = true;
        let batch = self.backlog.clone();
        let count = batch.len();
        let listen_type = if count == 1 { "single" } else { "import" };
        let root = listenbrainz::api_root(&self.config.url);
        let token = self.config.token.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { listenbrainz::submit(&root, &token, listen_type, &batch) })
                .await;
            this.update(cx, |this, cx| {
                this.sending = false;
                match result {
                    Ok(()) => {
                        landed(&mut this.backlog, count);
                        if !matches!(this.status, Status::Connected(_)) {
                            this.validate(cx);
                        }
                        if !this.backlog.is_empty() {
                            this.flush(cx);
                        }
                    }
                    Err(e) if e.token_rejected() => {
                        log::warn!("listenbrainz: submit: {e}");
                        this.token_rejected(cx);
                    }
                    Err(e) => {
                        log::warn!("listenbrainz: submit: {e}");

                        if !e.retryable() {
                            landed(&mut this.backlog, count);
                        }
                        this.status = Status::Failed(e.message);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn token_rejected(&mut self, cx: &mut Context<Self>) {
        self.config.username = None;
        self.persist();
        self.status = Status::Invalid;
        cx.notify();
    }
}

fn enqueue(backlog: &mut Vec<Listen>, listen: Listen) {
    backlog.push(listen);
    if backlog.len() > BACKLOG_CAP {
        backlog.drain(..backlog.len() - BACKLOG_CAP);
    }
}

fn landed(backlog: &mut Vec<Listen>, count: usize) {
    backlog.drain(..count.min(backlog.len()));
}

/// Names every artist on the listen, and gives their MusicBrainz ids when the file has them.
fn credited(mut listen: Listen, artist: &str, ids: &str) -> Listen {
    let info = &mut listen.track_metadata.additional_info;
    info.artist_names = names_of(artist).into_iter().map(str::to_string).collect();
    info.artist_mbids = listenbrainz::artist_mbids(ids);

    listen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_validated_name_leaves_a_hand_edited_token_alone() {
        let was = settings::ListenBrainz {
            token: "first".into(),
            ..Default::default()
        };
        let mut now = was.clone();
        now.username = Some("listener".into());

        let mut file = was.clone();
        file.token = "second".into();
        settings::lay_changes(&mut file, &was, &now);
        assert_eq!(file.token, "second");
        assert_eq!(file.username, now.username);
    }

    fn listen(title: &str) -> Listen {
        Listen::new(
            "Boards of Canada".into(),
            title.into(),
            "Geogaddi".into(),
            Some(300.0),
            Some(1_700_000_000),
        )
    }

    #[test]
    fn a_listen_names_every_artist() {
        let artist = "Lord Huron; Allison Ponthier";
        let listen = Listen::new(
            credit_line(artist),
            "I Lied".into(),
            String::new(),
            None,
            None,
        );
        let meta = credited(listen, artist, "").track_metadata;

        assert_eq!(meta.artist_name, "Lord Huron & Allison Ponthier");
        assert_eq!(
            meta.additional_info.artist_names,
            ["Lord Huron", "Allison Ponthier"]
        );
        assert!(meta.additional_info.artist_mbids.is_empty());
    }

    fn titles(backlog: &[Listen]) -> Vec<&str> {
        backlog
            .iter()
            .map(|l| l.track_metadata.track_name.as_str())
            .collect()
    }

    #[test]
    fn a_failed_send_keeps_its_listens_in_order() {
        let mut backlog = Vec::new();
        enqueue(&mut backlog, listen("Dawn Chorus"));
        enqueue(&mut backlog, listen("Julie and Candy"));
        assert_eq!(titles(&backlog), vec!["Dawn Chorus", "Julie and Candy"]);
    }

    #[test]
    fn a_success_clears_what_it_sent_and_nothing_else() {
        let mut backlog = Vec::new();
        enqueue(&mut backlog, listen("Dawn Chorus"));
        enqueue(&mut backlog, listen("Julie and Candy"));
        let sent = backlog.len();
        enqueue(&mut backlog, listen("Alpha and Omega"));
        landed(&mut backlog, sent);
        assert_eq!(
            titles(&backlog),
            vec!["Alpha and Omega"],
            "the one that arrived mid-flight is still owed"
        );
        let sent = backlog.len();
        landed(&mut backlog, sent);
        assert!(backlog.is_empty());
    }

    #[test]
    fn the_cap_drops_the_oldest() {
        let mut backlog = Vec::new();
        for n in 0..BACKLOG_CAP + 5 {
            enqueue(&mut backlog, listen(&format!("track {n}")));
        }
        assert_eq!(backlog.len(), BACKLOG_CAP);
        assert_eq!(
            titles(&backlog).first().copied(),
            Some("track 5"),
            "the five oldest went, the newest stayed"
        );
        let newest = format!("track {}", BACKLOG_CAP + 4);
        assert_eq!(titles(&backlog).last().copied(), Some(newest.as_str()));
    }
}
