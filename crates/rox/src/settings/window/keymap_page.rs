//! Recording needs a keystroke interceptor: a plain listener never sees bound keys.

use super::*;

use crate::integrations::global_keys::{self, Held};
use crate::keymap::{self, Command, Group, Reach};

impl SettingsWindow {
    pub(super) fn keymap_page(&self, q: &Query, cx: &mut Context<Self>) -> PageBody {
        let mut page = PageBody::new();
        for group in Group::ALL {
            let group = *group;
            page = page.section(Section::new(
                q,
                group.icon(),
                group.label(),
                None,
                |mut rows| {
                    for command in keymap::bindable().filter(|c| c.group == group) {
                        rows = self.command_row(command, rows, cx);
                    }
                    rows
                },
            ));
        }
        page.section(Section::new(
            q,
            icons::MOVE_HORIZONTAL,
            rox_i18n::t!("settings-keymap-section-dragging"),
            None,
            drag_rows,
        ))
        .section(Section::new(
            q,
            icons::REFRESH_CW,
            rox_i18n::t!("settings-keymap-section-defaults"),
            None,
            |rows| {
                rows.keyed(
                    "settings-keymap-restore-all",
                    &["reset", "restore", "revert", "keymap"],
                    small_button(
                        rox_i18n::t!("settings-keymap-restore"),
                        icons::REFRESH_CW,
                        self.keymap.is_empty(),
                        cx.listener(|this, _, _, cx| {
                            this.keymap_undo = Some(this.keymap.clone());
                            keymap::reset_all(cx);
                            this.keymap_changed(cx);
                        }),
                    ),
                )
                .keyed(
                    "settings-keymap-undo-last",
                    &["undo", "reset", "restore", "keymap"],
                    small_button(
                        rox_i18n::t!("settings-keymap-undo"),
                        icons::SEEK_BACK,
                        self.keymap_undo.is_none(),
                        cx.listener(|this, _, _, cx| {
                            let Some(map) = this.keymap_undo.take() else {
                                return;
                            };
                            keymap::restore(map, cx);
                            this.keymap_changed(cx);
                        }),
                    ),
                )
            },
        ))
    }

    fn command_row<'a>(
        &self,
        command: &'static Command,
        rows: Rows<'a>,
        cx: &mut Context<Self>,
    ) -> Rows<'a> {
        let chords = keymap::chords(command, &self.keymap);

        let label = keymap::action_label(command.id);
        let description = command.description();
        let mut keywords: Vec<String> = vec![label.to_string(), description.to_string()];
        keywords.extend(chords.iter().map(|chord| chord.to_string()));
        keywords.extend(chords.iter().map(|chord| keymap::display(chord)));
        keywords.push("shortcut".into());
        keywords.push("chord".into());
        keywords.push("binding".into());
        keywords.push("global".into());

        let global = self.global_keys.get(command.id);
        if let Some(chord) = global {
            keywords.push(chord.clone());
            keywords.push(keymap::display(chord));
        }
        let keywords: Vec<&str> = keywords.iter().map(String::as_str).collect();

        let recording = self.recording == Some(command.id);
        let is_default = keymap::is_default(command, &self.keymap);

        let clashes: Vec<(String, SharedString)> = chords
            .iter()
            .filter_map(|chord| {
                keymap::clash(command, chord, &self.keymap)
                    .map(|other| (keymap::display(chord), other))
            })
            .collect();

        let mut notes: Vec<SharedString> = clashes
            .into_iter()
            .map(|(chord, other)| {
                rox_i18n::t!(
                    "settings-keymap-clash",
                    chord = chord,
                    other = other.to_string()
                )
            })
            .collect();
        notes.extend(global.and_then(|chord| self.global_note(command, chord, cx)));

        let control = self.chord_control(command, &chords, recording, is_default, cx);
        rows.custom(&keywords, move || {
            let mut row = div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .child(panel::setting_row(label, Some(description), control));
            for note in notes {
                row = row.child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(note),
                );
            }
            row.into_any_element()
        })
    }

    /// What's wrong with a command's global key, if anything.
    fn global_note(&self, command: &Command, chord: &str, cx: &App) -> Option<SharedString> {
        let other = self
            .global_keys
            .iter()
            .find(|(id, held)| *id != command.id && *held == chord);
        if let Some((other, _)) = other {
            return Some(rox_i18n::t!(
                "settings-keymap-clash",
                chord = keymap::display(chord),
                other = keymap::action_label(other).to_string()
            ));
        }

        if global_keys::unavailable(cx) {
            return Some(rox_i18n::t!("settings-keymap-global-unavailable"));
        }

        let refused = global_keys::held(command.id, cx) == Some(Held::No);
        refused.then(|| {
            rox_i18n::t!(
                "settings-keymap-global-refused",
                chord = keymap::display(chord)
            )
        })
    }

    fn chord_control(
        &self,
        command: &'static Command,
        chords: &[String],
        recording: bool,
        is_default: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // No wrap: a content-sized slot with a wrapping box lays children out one per line.
        let mut control = div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(tokens::SPACE_XS);

        if chords.is_empty() {
            control = control.child(
                div()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(rox_i18n::t!("settings-keymap-not-bound")),
            );
        }
        for chord in chords {
            control = control.child(self.chord_chip(command, chord, cx));
        }
        if let Some(chord) = self.global_keys.get(command.id) {
            control = control.child(self.global_chip(command, chord, cx));
        }
        if recording {
            let ask = match self.recording_global {
                true => rox_i18n::t!("settings-keymap-global-recording"),
                false if command.holds() => rox_i18n::t!("settings-keymap-recording-held"),
                false => rox_i18n::t!("settings-keymap-recording"),
            };
            return control
                .child(div().text_xs().text_color(palette::text()).child(ask))
                .child(small_button(
                    rox_i18n::t!("workspace-dialog-cancel"),
                    icons::CLOSE,
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.recording = None;
                        cx.notify();
                    }),
                ))
                .into_any_element();
        }
        control
            .child(icon_button(
                icons::PLUS,
                false,
                cx.listener(move |this, _, window, cx| {
                    this.recording = Some(command.id);
                    this.recording_global = false;
                    this.recorded_modifiers = Default::default();

                    // The button takes the focus with it when the prompt replaces it, and
                    // modifiers only reach what's above the focus.
                    let focus = this.focus.clone();
                    window.defer(cx, move |window, _| window.focus(&focus));
                    cx.notify();
                }),
            ))
            .when(
                global_keys::supported() && command.reach == Reach::Global,
                |control| {
                    control.child(
                        div()
                            .id(SharedString::from(format!("keymap-global-{}", command.id)))
                            .child(icon_button(
                                icons::GLOBE,
                                false,
                                cx.listener(move |this, _, _, cx| {
                                    this.recording = Some(command.id);
                                    this.recording_global = true;
                                    cx.notify();
                                }),
                            ))
                            .tooltip(|window, cx| {
                                gpui_component::tooltip::Tooltip::new(rox_i18n::t!(
                                    "settings-keymap-global"
                                ))
                                .build(window, cx)
                            }),
                    )
                },
            )
            .child(icon_button(
                icons::REFRESH_CW,
                is_default,
                cx.listener(move |this, _, _, cx| {
                    if keymap::is_default(command, &this.keymap) {
                        return;
                    }
                    this.keymap_undo = Some(this.keymap.clone());
                    keymap::reset(command.id, cx);
                    this.keymap_changed(cx);
                }),
            ))
            .into_any_element()
    }

    fn chord_chip(&self, command: &'static Command, chord: &str, cx: &mut Context<Self>) -> Div {
        let held = chord.to_string();
        let drop = cx.listener(move |this, _: &MouseDownEvent, _, cx| {
            this.keymap_undo = None;
            keymap::remove(command.id, &held, cx);
            this.keymap_changed(cx);
        });

        kbd(keymap::display(chord).into())
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.))
            .child(chip_close(drop))
    }

    /// The global key, worded by the desktop where the desktop chose it.
    fn global_chip(&self, command: &'static Command, chord: &str, cx: &mut Context<Self>) -> Div {
        let shown = match global_keys::held(command.id, cx) {
            Some(Held::Yes(Some(key))) => key,
            _ => keymap::display(chord),
        };
        let drop = cx.listener(move |this, _: &MouseDownEvent, _, cx| {
            global_keys::set(command.id, None, cx);
            this.keymap_changed(cx);
        });

        let globe = svg()
            .path(icons::GLOBE)
            .flex_none()
            .size(px(10.))
            .text_color(palette::text_muted());

        kbd(shown.into())
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.))
            .child(globe)
            .child(chip_close(drop))
    }

    pub(super) fn keymap_changed(&mut self, cx: &mut Context<Self>) {
        let settings = Settings::load();
        self.keymap = settings.keymap.clone();
        self.global_keys = settings.global_keys.clone();
        cx.notify();
    }

    /// Records modifiers alone, for a command that's held: the most of them that were down
    /// together, taken as they're let go.
    pub(super) fn record_modifiers(&mut self, now: gpui::Modifiers, cx: &mut Context<Self>) {
        let Some(id) = self.recording.filter(|_| !self.recording_global) else {
            return;
        };
        if !keymap::command(id).is_some_and(Command::holds) {
            return;
        }

        if now.number_of_modifiers() >= self.recorded_modifiers.number_of_modifiers() {
            self.recorded_modifiers = now;
            return;
        }

        // Too few to be a shortcut leaves the row asking.
        let held = std::mem::take(&mut self.recorded_modifiers);
        if let Some(chord) = keymap::held_chord(held) {
            self.recording = None;
            self.keymap_undo = None;
            keymap::add(id, chord, cx);
            self.keymap_changed(cx);
        }
    }

    pub(super) fn record_keys(window: &mut Window, cx: &mut Context<Self>) -> gpui::Subscription {
        let this = cx.weak_entity();
        let handle = window.window_handle();
        cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != handle {
                return;
            }
            let Some(this) = this.upgrade() else {
                return;
            };
            if this.read(cx).recording.is_none() {
                return;
            }
            let keystroke = event.keystroke.clone();

            if matches!(
                keystroke.key.as_str(),
                "control" | "shift" | "alt" | "platform" | "function"
            ) {
                return;
            }
            cx.stop_propagation();
            this.update(cx, |this, cx| {
                let Some(id) = this.recording.take() else {
                    return;
                };

                if keystroke.key == "escape" && !keystroke.modifiers.modified() {
                    cx.notify();
                    return;
                }

                if this.recording_global {
                    let chord = keystroke.unparse();
                    match global_keys::usable(&chord) {
                        true => {
                            global_keys::set(id, Some(chord), cx);
                            this.keymap_changed(cx);
                        }
                        // The row still says what it takes.
                        false => this.recording = Some(id),
                    }
                    return;
                }
                this.keymap_undo = None;
                keymap::add(id, keystroke.unparse(), cx);
                this.keymap_changed(cx);
            });
        })
    }
}

fn chip_close(drop: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> Div {
    div()
        .flex_none()
        .cursor_pointer()
        .text_color(palette::text_faint())
        .hover(|d| d.text_color(palette::text()))
        .child(
            svg()
                .path(icons::CLOSE)
                .size(px(9.))
                .text_color(palette::text_faint()),
        )
        .on_mouse_down(MouseButton::Left, drop)
}

/// The dock's drags sit on fixed buttons, so these rows only show them.
fn drag_rows(rows: Rows<'_>) -> Rows<'_> {
    let keys = |labels: Vec<SharedString>| {
        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(tokens::SPACE_XS)
            .children(labels.into_iter().map(kbd))
    };

    let alt_click = SharedString::from(format!(
        "{}+{}",
        rox_i18n::t!("keymap-mod-alt"),
        rox_i18n::t!("welcome-key-left-click")
    ));

    rows.keyed(
        "settings-keymap-drag-panel",
        &["drag", "move", "panel", "alt", "middle", "mouse", "design"],
        keys(vec![rox_i18n::t!("welcome-key-middle-mouse"), alt_click]),
    )
    .keyed(
        "settings-keymap-drag-tab",
        &["drag", "move", "tab", "mouse", "design"],
        keys(vec![rox_i18n::t!("welcome-key-left-click")]),
    )
    .keyed(
        "settings-keymap-drag-cancel",
        &["drag", "cancel", "escape", "esc"],
        keys(vec![rox_i18n::t!("keymap-key-esc")]),
    )
}
