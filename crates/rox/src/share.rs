//! Sending panels to other programs on this computer, and showing what other programs send, in
//! render targets. Spout on Windows, Syphon on macOS, nothing elsewhere: with no backend none of
//! it shows.

mod send;
mod store;

pub(crate) fn init(cx: &mut gpui::App) {
    if !rox_share::available() {
        return;
    }

    store::load();
    rox_panel_api::share::install(std::rc::Rc::new(send::Host), cx);
    send::start(cx);
}

use std::cell::RefCell;
use std::sync::Mutex;

use rox_share::{Directory, SenderId};

/// The system's name in words a user reads, never translated.
pub(crate) const SYSTEM: &str = if cfg!(windows) {
    "Spout"
} else if cfg!(target_os = "macos") {
    "Syphon"
} else {
    ""
};

thread_local! {
    static DIRECTORY: RefCell<Option<Directory>> = const { RefCell::new(None) };
}

/// The card rox draws on, once a sent panel's window has said which. Until then the receiver
/// takes the system's first card, which is the one gpui picks too.
static ADAPTER: Mutex<Option<[u8; 8]>> = Mutex::new(None);

pub(crate) fn adapter() -> Option<[u8; 8]> {
    *ADAPTER.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg_attr(not(windows), allow(dead_code))]
fn note_adapter(luid: [u8; 8]) {
    *ADAPTER.lock().unwrap_or_else(|e| e.into_inner()) = Some(luid);
}

/// Senders other programs offer now. The list is watched from the first time it's asked for.
pub(crate) fn others() -> Vec<SenderId> {
    listed().into_iter().filter(|id| !own(id)).collect()
}

fn listed() -> Vec<SenderId> {
    if !rox_share::available() {
        return Vec::new();
    }

    DIRECTORY.with_borrow_mut(|directory| directory.get_or_insert_with(Directory::watch).senders())
}

/// One of the names rox itself sends under. rox never reads its own picture back.
pub(crate) fn own(id: &SenderId) -> bool {
    let ours = id.app == rox_share::own_app() && send::own_names().contains(&id.name);

    // Where the list leaves this process out, the same name in it is a second rox's.
    ours && (rox_share::lists_own() || !listed().contains(id))
}

pub(crate) fn agreed(id: &SenderId) -> bool {
    store::agreed(id)
}

pub(crate) fn agree(id: &SenderId) {
    store::agree(id);
}
