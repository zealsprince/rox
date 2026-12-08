use gpui::{App, Context, Entity, Focusable as _, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
use rox_core::settings::Settings;

use super::SettingsWindow;

/// The window's free-text fields that hold one plain settings value. They reach the file on
/// blur, Enter, a page switch, closing the window and quit, never per keystroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Typed {
    BroadcastHost,
    BroadcastPort,
    BroadcastMount,
    BroadcastUser,
    BroadcastPassword,
    BroadcastName,
    Ffmpeg,
    DiscordFirstLine,
    DiscordSecondLine,
    DiscordHoverLine,
    CapturePattern,
    CaptureAlbum,
    AcoustidKey,
}

impl Typed {
    #[cfg(test)]
    const ALL: [Typed; 13] = [
        Typed::BroadcastHost,
        Typed::BroadcastPort,
        Typed::BroadcastMount,
        Typed::BroadcastUser,
        Typed::BroadcastPassword,
        Typed::BroadcastName,
        Typed::Ffmpeg,
        Typed::DiscordFirstLine,
        Typed::DiscordSecondLine,
        Typed::DiscordHoverLine,
        Typed::CapturePattern,
        Typed::CaptureAlbum,
        Typed::AcoustidKey,
    ];

    fn read(self, s: &Settings) -> String {
        match self {
            Typed::BroadcastHost => s.broadcast.host.clone(),
            Typed::BroadcastPort => s.broadcast.port.to_string(),
            Typed::BroadcastMount => s.broadcast.mount.clone(),
            Typed::BroadcastUser => s.broadcast.user.clone(),
            Typed::BroadcastPassword => s.broadcast.password.clone(),
            Typed::BroadcastName => s.broadcast.name.clone(),
            Typed::Ffmpeg => s.convert.ffmpeg.clone(),
            Typed::DiscordFirstLine => s.accounts.discord.first_line.clone(),
            Typed::DiscordSecondLine => s.accounts.discord.second_line.clone(),
            Typed::DiscordHoverLine => s.accounts.discord.hover_line.clone(),
            Typed::CapturePattern => s.capture.pattern.clone(),
            Typed::CaptureAlbum => s.capture.album.clone(),
            Typed::AcoustidKey => s.accounts.providers.acoustid_key.clone(),
        }
    }

    fn write(self, s: &mut Settings, value: String) {
        match self {
            Typed::BroadcastHost => s.broadcast.host = value,
            Typed::BroadcastPort => s.broadcast.port = value.parse().unwrap_or(8000),
            Typed::BroadcastMount => s.broadcast.mount = value,
            Typed::BroadcastUser => s.broadcast.user = value,
            Typed::BroadcastPassword => s.broadcast.password = value,
            Typed::BroadcastName => s.broadcast.name = value,
            Typed::Ffmpeg => s.convert.ffmpeg = value,
            Typed::DiscordFirstLine => s.accounts.discord.first_line = value,
            Typed::DiscordSecondLine => s.accounts.discord.second_line = value,
            Typed::DiscordHoverLine => s.accounts.discord.hover_line = value,
            Typed::CapturePattern => s.capture.pattern = value,
            Typed::CaptureAlbum => s.capture.album = value,
            Typed::AcoustidKey => s.accounts.providers.acoustid_key = value,
        }
    }

    pub(super) fn is_broadcast(self) -> bool {
        matches!(
            self,
            Typed::BroadcastHost
                | Typed::BroadcastPort
                | Typed::BroadcastMount
                | Typed::BroadcastUser
                | Typed::BroadcastPassword
                | Typed::BroadcastName
        )
    }

    pub(super) fn is_discord(self) -> bool {
        matches!(
            self,
            Typed::DiscordFirstLine | Typed::DiscordSecondLine | Typed::DiscordHoverLine
        )
    }
}

#[derive(Default)]
pub(super) struct TypedFields {
    inputs: Vec<(Typed, Entity<InputState>)>,
    /// Typed into since the last commit. Only these are written, so closing the window can't put
    /// a field's old text back over a hand edit to the file.
    touched: Vec<Typed>,
}

impl TypedFields {
    pub(super) fn follow(
        &mut self,
        typed: Typed,
        input: &Entity<InputState>,
        cx: &mut Context<SettingsWindow>,
    ) -> Subscription {
        self.inputs.push((typed, input.clone()));

        cx.subscribe(
            input,
            move |this, input, event: &InputEvent, cx| match event {
                InputEvent::Change => this.typed_changed(typed, &input, cx),

                InputEvent::Blur | InputEvent::PressEnter { .. } => {
                    this.commit_typed(cx);
                    if typed == Typed::AcoustidKey {
                        let key = input.read(cx).value().trim().to_string();
                        this.check_acoustid_key(key, cx);
                    }
                    this.field_left(cx);
                }

                InputEvent::Focus => {}
            },
        )
    }

    /// A field that holds the file's own value isn't marked, so a follow from the file never is.
    pub(super) fn touch(&mut self, typed: Typed, text: &str) {
        if !self.touched.contains(&typed) && marks(&Settings::load(), typed, text) {
            self.touched.push(typed);
        }
    }

    pub(super) fn follow_file(&self, saved: &Settings, window: &mut Window, cx: &mut App) {
        for (typed, input) in &self.inputs {
            let state = input.read(cx);
            let focused = state.focus_handle(cx).is_focused(window);
            let touched = self.touched.contains(typed);

            if let Some(value) = follows(saved, *typed, &state.value(), touched, focused) {
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
    }

    /// One write for every touched field that differs from the file. Returns which did.
    pub(super) fn commit(&mut self, cx: &App) -> Vec<Typed> {
        let touched = std::mem::take(&mut self.touched);
        if touched.is_empty() {
            return Vec::new();
        }

        let typed = self
            .inputs
            .iter()
            .map(|(typed, input)| (*typed, input.read(cx).value().trim().to_string()))
            .collect();
        let changed = changed_in(&Settings::load(), &touched, typed);
        if changed.is_empty() {
            return Vec::new();
        }

        let kinds = changed.iter().map(|(typed, _)| *typed).collect();
        Settings::update(move |s| {
            for (typed, value) in changed {
                typed.write(s, value);
            }
        });

        kinds
    }
}

fn marks(saved: &Settings, typed: Typed, text: &str) -> bool {
    typed.read(saved) != text.trim()
}

/// The file's value for a field, when the field should take it. A field typed into keeps its
/// text until it's committed, and a focused one waits for focus to leave so text never moves
/// under the cursor.
fn follows(
    saved: &Settings,
    typed: Typed,
    text: &str,
    touched: bool,
    focused: bool,
) -> Option<String> {
    let value = typed.read(saved);
    (!touched && !focused && text.trim() != value).then_some(value)
}

fn changed_in(
    saved: &Settings,
    touched: &[Typed],
    typed: Vec<(Typed, String)>,
) -> Vec<(Typed, String)> {
    typed
        .into_iter()
        .filter(|(typed, value)| touched.contains(typed) && typed.read(saved) != *value)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(typed: Typed) -> String {
        match typed {
            Typed::BroadcastPort => "8123".to_string(),
            other => format!("{other:?} typed"),
        }
    }

    #[test]
    fn each_field_writes_only_its_own_value() {
        let base = Settings::default();

        for typed in Typed::ALL {
            let mut edited = base.clone();
            typed.write(&mut edited, probe(typed));
            assert_eq!(typed.read(&edited), probe(typed), "{typed:?}");

            for other in Typed::ALL.into_iter().filter(|other| *other != typed) {
                assert_eq!(
                    other.read(&edited),
                    other.read(&base),
                    "{typed:?} moved {other:?}"
                );
            }
        }
    }

    #[test]
    fn only_a_field_that_differs_from_the_file_is_written() {
        let mut saved = Settings::default();
        Typed::Ffmpeg.write(&mut saved, "/opt/ffmpeg".to_string());

        let typed = vec![
            (Typed::Ffmpeg, "/opt/ffmpeg".to_string()),
            (Typed::CaptureAlbum, "Tapes".to_string()),
        ];

        assert_eq!(
            changed_in(&saved, &[Typed::Ffmpeg, Typed::CaptureAlbum], typed),
            [(Typed::CaptureAlbum, "Tapes".to_string())]
        );
    }

    #[test]
    fn a_field_nobody_typed_into_is_never_written() {
        let saved = Settings::default();
        let typed = vec![
            (Typed::Ffmpeg, "the window's old text".to_string()),
            (Typed::CaptureAlbum, "Tapes".to_string()),
        ];

        assert_eq!(
            changed_in(&saved, &[Typed::CaptureAlbum], typed),
            [(Typed::CaptureAlbum, "Tapes".to_string())]
        );
    }

    #[test]
    fn a_field_holding_the_files_value_isnt_marked_typed_into() {
        let mut saved = Settings::default();
        Typed::BroadcastHost.write(&mut saved, "radio.example".to_string());

        assert!(!marks(&saved, Typed::BroadcastHost, "radio.example "));
        assert!(marks(&saved, Typed::BroadcastHost, "radio.example.org"));
    }

    #[test]
    fn only_an_untouched_unfocused_field_follows_the_file() {
        let mut saved = Settings::default();
        Typed::CaptureAlbum.write(&mut saved, "Tapes".to_string());
        let takes =
            |text, touched, focused| follows(&saved, Typed::CaptureAlbum, text, touched, focused);

        assert_eq!(takes("Old", false, false), Some("Tapes".to_string()));
        assert_eq!(takes("Old", true, false), None);
        assert_eq!(takes("Old", false, true), None);
        assert_eq!(takes("Tapes", false, false), None);
    }
}
