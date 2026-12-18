//! A render target showing another program's picture through `rox_share`, in place of a
//! renderer. The picture is opened on a device and thread of the receiver's own and only its
//! copied pixels reach here, so nothing of the other program's touches gpui.
//!
//! A sender named in a workspace isn't opened until the user agrees to it on this computer, the
//! same gate a renderer's Switch On is: a workspace from elsewhere can name one, never open it.

use rox_share::{Receiver, SenderId};

use super::*;

const PREFIX: &str = "share:";

/// How often the view looks for a new frame with no frame rate limit.
const POLL: Duration = Duration::from_millis(8);

/// The owner string a canvas item, the Renderer panel or the backdrop saves for a sender: both
/// halves of its name, so a sender another system tells apart by program is found again.
pub(crate) fn share_owner(id: &SenderId) -> String {
    let pair = serde_json::to_string(&[&id.app, &id.name]).unwrap_or_default();
    format!("{PREFIX}{pair}")
}

pub(crate) fn share_id(owner: &str) -> Option<SenderId> {
    let pair = owner.strip_prefix(PREFIX)?;
    let [app, name]: [String; 2] = serde_json::from_str(pair).ok()?;
    // A Syphon server may have no name, and is told apart by its app alone.
    if name.is_empty() && app.is_empty() || name.len() >= 256 || app.len() >= 256 {
        return None;
    }
    Some(SenderId { app, name })
}

/// The senders other programs offer right now, for a target's picker. Empty where rox has no
/// backend, and never one of rox's own.
pub(crate) fn share_choices() -> Vec<Choice> {
    crate::share::others()
        .into_iter()
        .map(|id| Choice {
            owner: share_owner(&id),
            label: rox_i18n::t!(
                "canvas-target-share-choice",
                name = id.to_string(),
                system = crate::share::SYSTEM
            )
            .to_string(),
            ready: Readiness::Ready,
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    /// Not agreed to on this computer yet.
    Asks(String),
    /// Agreed, and no program is sending it.
    Waiting(String),
    /// One of rox's own senders, which rox never reads back.
    Own(String),
    Refused(String, rox_share::Error),
}

impl Held {
    pub(crate) fn words(&self) -> SharedString {
        let system = crate::share::SYSTEM;
        match self {
            Held::Asks(name) => rox_i18n::t!(
                "canvas-target-share-asks",
                name = name.as_str(),
                system = system
            ),
            Held::Waiting(name) => {
                rox_i18n::t!("canvas-target-share-waiting", name = name.as_str())
            }
            Held::Own(name) => rox_i18n::t!("canvas-target-share-own", name = name.as_str()),
            Held::Refused(name, rox_share::Error::OtherAdapter) => {
                rox_i18n::t!("canvas-target-share-other-card", name = name.as_str())
            }
            Held::Refused(name, rox_share::Error::TooLarge { width, height }) => rox_i18n::t!(
                "canvas-target-share-too-large",
                name = name.as_str(),
                width = *width as u64,
                height = *height as u64,
                max = rox_share::MAX_SIDE as u64
            ),
            Held::Refused(name, rox_share::Error::DeviceLost) => {
                rox_i18n::t!("canvas-target-share-device-lost", name = name.as_str())
            }
            Held::Refused(name, e) => rox_i18n::t!(
                "canvas-target-share-failed",
                name = name.as_str(),
                error = e.to_string()
            ),
        }
    }

    pub(crate) fn fix(&self) -> Option<Fix> {
        match self {
            Held::Asks(_) => Some(Fix::Agree),
            Held::Refused(_, rox_share::Error::DeviceLost) => Some(Fix::StartAgain),
            _ => None,
        }
    }
}

/// Records the user's agreement to show this owner's sender here, from the target's own button.
pub(crate) fn agree(owner: &str) {
    if let Some(id) = share_id(owner) {
        crate::share::agree(&id);
    }
}

struct Seen {
    receiver: Option<Receiver>,
    picture: Option<Picture>,
    serial: u64,
    counts: Counts,
    max_fps: Option<u32>,
    rest: bool,
}

pub(crate) struct Incoming {
    id: SenderId,
    seen: Arc<Mutex<Seen>>,
    _wake: Task<()>,
}

impl Incoming {
    pub(super) fn new<V: 'static>(
        id: SenderId,
        max_fps: Option<u32>,
        cx: &mut Context<V>,
    ) -> Incoming {
        let seen = Arc::new(Mutex::new(Seen {
            receiver: None,
            picture: None,
            serial: 0,
            counts: Counts::default(),
            max_fps,
            rest: false,
        }));

        // Wakes the view when a new frame has been copied, at most at its frame rate.
        let watched = seen.clone();
        let wake = cx.spawn(async move |this, cx| {
            loop {
                let gap = {
                    let seen = watched.lock().unwrap_or_else(|e| e.into_inner());
                    match seen.max_fps.filter(|fps| *fps > 0) {
                        Some(fps) => Duration::from_secs_f64(1.0 / fps as f64).max(POLL),
                        None => POLL,
                    }
                };
                cx.background_executor().timer(gap).await;

                let fresh = {
                    let seen = watched.lock().unwrap_or_else(|e| e.into_inner());
                    !seen.rest
                        && seen
                            .receiver
                            .as_ref()
                            .is_some_and(|receiver| receiver.frame(seen.serial).is_some())
                };
                if fresh && this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
                if this.upgrade().is_none() {
                    break;
                }
            }
        });

        Incoming {
            id,
            seen,
            _wake: wake,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Opens the receiver once the sender is agreed to and isn't rox's own.
    fn held(&self) -> Option<Held> {
        let name = self.id.to_string();
        if !crate::share::agreed(&self.id) {
            return Some(Held::Asks(name));
        }
        if crate::share::own(&self.id) {
            return Some(Held::Own(name));
        }
        None
    }

    pub(super) fn take(&self) -> Option<Picture> {
        if self.held().is_some() {
            // A receiver opened again counts its frames from the start.
            let mut seen = self.lock();
            seen.receiver = None;
            seen.picture = None;
            seen.serial = 0;
            return None;
        }

        let mut seen = self.lock();
        if seen.receiver.is_none() {
            seen.receiver = Receiver::open(&self.id, crate::share::adapter())
                .inspect_err(|e| log::warn!("receiving {}: {e}", self.id))
                .ok();
        }

        let after = seen.serial;
        let frame = seen
            .receiver
            .as_ref()
            .and_then(|receiver| receiver.frame(after));
        if let Some(frame) = frame {
            seen.counts.announced += frame.serial.saturating_sub(after);
            seen.counts.shown += 1;
            seen.serial = frame.serial;
            seen.picture = Some(Picture::Frame(Frame {
                width: frame.width,
                height: frame.height,
                rgba8: frame.rgba.clone(),
                seq: frame.serial,
            }));
        }
        seen.picture.clone()
    }

    pub(super) fn lender(&self) -> Arc<dyn Lender> {
        Arc::new(NoLender)
    }

    pub(super) fn rest(&self, on: bool) {
        self.lock().rest = on;
    }

    pub(super) fn max_fps(&self, max_fps: Option<u32>) {
        self.lock().max_fps = max_fps;
    }

    pub(super) fn counts(&self) -> Counts {
        self.lock().counts
    }

    pub(super) fn name(&self) -> Option<String> {
        Some(self.id.to_string())
    }

    pub(super) fn status(&self) -> Status {
        if let Some(held) = self.held() {
            return Status::Held(held);
        }

        let name = self.id.to_string();
        let seen = self.lock();
        match seen.receiver.as_ref().map(Receiver::status) {
            None | Some(rox_share::Status::Waiting) => Status::Held(Held::Waiting(name)),
            Some(rox_share::Status::Live { .. }) if seen.rest => Status::Resting,
            Some(rox_share::Status::Live { .. }) => Status::Running,
            Some(rox_share::Status::Stopped(e)) => Status::Held(Held::Refused(name, e)),
        }
    }

    /// A receiver whose device hung leaves its thread behind, so another starts on a new one.
    pub(super) fn start_again(&self) {
        let mut seen = self.lock();
        seen.receiver = None;
        seen.picture = None;
        seen.serial = 0;
    }
}

/// Only pixels come from another program, so nothing is ever lent a texture.
struct NoLender;

impl Lender for NoLender {
    fn asked(&self) -> Option<(u32, u32)> {
        None
    }

    fn lend(&self, _made: Result<gpui::ExternalTexture, String>) {}

    fn lost(&self) {}

    fn released(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owner_names_both_halves_and_reads_back() {
        let id = SenderId {
            app: "Resolume".into(),
            name: "a \"quoted\" name/with:parts".into(),
        };
        let owner = share_owner(&id);
        assert!(owner.starts_with(PREFIX));
        assert_eq!(share_id(&owner), Some(id));

        assert_eq!(share_id("plugin:aurora"), None);
        assert_eq!(share_id("share:[\"\",\"\"]"), None);
        assert_eq!(share_id("share:not json"), None);
        assert!(renderer_id(&owner).is_none());
    }
}
