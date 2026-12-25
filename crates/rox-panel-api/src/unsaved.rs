//! Asks before a window that holds unsaved changes closes.

use gpui::{App, Context, Div, FocusHandle, Render, SharedString, Window};
use rox_panel_kit::ui::{UnsavedText, unsaved_confirm};

/// The question's own state, kept by the window that asks it.
pub struct Leaving {
    asking: bool,
    focus: FocusHandle,
    back: Option<FocusHandle>,
}

impl Leaving {
    pub fn new(cx: &mut App) -> Self {
        Leaving {
            asking: false,
            focus: cx.focus_handle(),
            back: None,
        }
    }

    fn ask(&mut self, window: &Window, cx: &App) {
        if !self.asking {
            self.asking = true;
            self.back = window.focused(cx);
        }
    }

    /// Takes the question away. A save starts with this, so an error it runs into can be read.
    pub fn stop(&mut self, window: &mut Window) {
        if !std::mem::take(&mut self.asking) {
            return;
        }

        if let Some(back) = self.back.take() {
            window.focus(&back);
        }
    }
}

pub trait Draft: Render + Sized {
    /// False while a save runs: it closes the window itself.
    fn unsaved(&self, cx: &App) -> bool;

    fn leaving(&mut self) -> &mut Leaving;

    /// Saves and closes the window, or leaves it open with the reason it couldn't.
    fn save_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>);

    /// Runs when the window goes without a save.
    fn before_close(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn save_label(&self) -> SharedString {
        rox_i18n::t!("dialog-save")
    }
}

/// Has every close of the window ask first while something is unsaved.
pub fn guard<T: Draft>(window: &Window, cx: &mut Context<T>) {
    let draft = cx.weak_entity();

    crate::windows::on_close(window, cx, move |window, cx| {
        draft
            .update(cx, |draft, cx| {
                if draft.unsaved(cx) {
                    draft.leaving().ask(window, cx);
                    cx.notify();
                    return false;
                }

                draft.before_close(window, cx);
                true
            })
            .unwrap_or(true)
    });
}

/// Closes the window from inside its own view. Deferred, since the guard reads the view.
pub fn close(window: &mut Window, cx: &mut App) {
    window.defer(cx, crate::windows::close);
}

/// The question, as the last child of the window's root.
pub fn prompt<T: Draft>(draft: &mut T, window: &mut Window, cx: &mut Context<T>) -> Option<Div> {
    if !draft.leaving().asking {
        return None;
    }

    let focus = draft.leaving().focus.clone();
    let text = UnsavedText {
        title: rox_i18n::t!("unsaved-title"),
        body: rox_i18n::t!("unsaved-body"),
        save: draft.save_label(),
        discard: rox_i18n::t!("unsaved-discard"),
    };

    let (stay, save, discard) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
    Some(unsaved_confirm(
        &focus,
        text,
        move |window, cx| {
            let _ = stay.update(cx, |draft, cx| {
                draft.leaving().stop(window);
                cx.notify();
            });
        },
        move |window, cx| {
            let _ = save.update(cx, |draft, cx| draft.save_and_close(window, cx));
        },
        move |window, cx| {
            let _ = discard.update(cx, |draft, cx| draft.before_close(window, cx));
            window.remove_window();
        },
        window,
        cx,
    ))
}
