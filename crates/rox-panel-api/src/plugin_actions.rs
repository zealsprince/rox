use std::collections::HashMap;
use std::path::Path;

use gpui::{
    AnyWindowHandle, App, Bounds, Context, Entity, SharedString, Window, div, prelude::*, px, size,
};
use gpui_component::Icon;
use gpui_component::input::{Input, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::ui::{select_field, small_button};
use rox_services::plugin_actions::{self, ActionDecl, JobEnd, Outcome, Started};
use serde_json::{Map, Value};

use crate::panel::{AppState, Tone, plugin_item};
use crate::toast::Toast;

pub fn items(menu: PopupMenu, state: &AppState, ids: &[i64], cx: &mut App) -> PopupMenu {
    // Actions need every row from one plugin, which a single known local row already rules out.
    let library = state.library.read(cx);
    if library.plugin_ids(ids).len() != ids.len() {
        return menu;
    }

    let keys = library.keys_for(ids).unwrap_or_default();
    let rows: Vec<(String, String)> = keys.iter().filter_map(plugin_item).collect();

    let Some((source, _)) = rows.first() else {
        return menu;
    };
    if rows.len() != keys.len() || rows.iter().any(|(s, _)| s != source) {
        return menu;
    }

    let source = source.clone();
    let items = rows.into_iter().map(|(_, key)| key).collect();

    let flags = plugin_actions::known_flags(&source);
    offer(menu, &source, "track", items, &flags)
}

pub fn offers(source: &str, target: &str) -> bool {
    plugin_actions::actions(source)
        .iter()
        .any(|action| action.offered_on(target))
}

pub fn offer(
    menu: PopupMenu,
    source: &str,
    target: &str,
    items: Vec<String>,
    flags: &HashMap<String, Vec<String>>,
) -> PopupMenu {
    plugin_actions::shown_actions(source)
        .into_iter()
        .filter(|action| action.offered_on(target))
        .filter(|action| {
            items.is_empty()
                || items
                    .iter()
                    .any(|item| action.applies_to(flags.get(item).map(Vec::as_slice)))
        })
        .fold(menu, |menu, action| {
            let (source, items) = (source.to_string(), items.clone());
            let icon = rox_services::plugins::action_icon(&source, &action.id)
                .unwrap_or_else(|| icons::PLUG.into());

            menu.item(
                PopupMenuItem::new(action.label.clone())
                    .icon(Icon::default().path(icon))
                    .on_click(move |_, window, cx| {
                        pick(source.clone(), action.clone(), items.clone(), window, cx);
                    }),
            )
        })
}

pub fn pick(
    source: String,
    action: ActionDecl,
    items: Vec<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let origin = window.window_handle();

    if action.param_fields().is_empty() {
        run(source, action, items, Value::Object(Map::new()), origin, cx);
        return;
    }

    let title = SharedString::from(action.label.clone());
    let rows = action.param_fields().len() as f32;
    let bounds = Bounds::centered(None, size(px(420.), px(110. + rows * 64.)), cx);

    crate::panel::open_fixed_window(
        cx,
        move || title.clone(),
        bounds,
        move |window, cx| cx.new(|cx| ActionForm::new(source, action, items, origin, window, cx)),
    );
}

fn run(
    source: String,
    action: ActionDecl,
    items: Vec<String>,
    params: Value,
    origin: AnyWindowHandle,
    cx: &mut App,
) {
    let task = plugin_actions::run(&source, &action, items, params, cx);
    let label = action.label;

    cx.spawn(async move |cx| {
        let started = task.await;

        cx.update(|cx| match started {
            Ok(Started::Done(outcome)) => finished(&label, outcome, true, origin, cx),

            Ok(Started::Job(job)) => {
                crate::openers::task_started(cx);
                watch(job, label, true, origin, cx);
            }

            Err(e) => {
                log::warn!("{source}: action {label}: {e}");
                failed(&label, e, origin, cx);
            }
        })
        .ok();
    })
    .detach();
}

pub fn client_ran(label: &str, outcome: Outcome, origin: AnyWindowHandle, cx: &mut App) {
    finished(label, outcome, false, origin, cx);
}

pub fn client_failed(label: &str, error: String, origin: AnyWindowHandle, cx: &mut App) {
    failed(label, error, origin, cx);
}

pub fn watch_client_job(
    job: std::sync::Arc<plugin_actions::Job>,
    label: String,
    origin: AnyWindowHandle,
    cx: &mut App,
) {
    crate::openers::task_started(cx);
    watch(job, label, false, origin, cx);
}

fn watch(
    job: std::sync::Arc<plugin_actions::Job>,
    label: String,
    asked: bool,
    origin: AnyWindowHandle,
    cx: &mut App,
) {
    let task = plugin_actions::watch(job, cx);

    cx.spawn(async move |cx| {
        let end = task.await;

        cx.update(|cx| match end {
            JobEnd::Finished(outcome) => finished(&label, outcome, asked, origin, cx),
            JobEnd::Failed(e) => failed(&label, e, origin, cx),

            JobEnd::Stopped => {
                Toast::new(
                    Tone::Info,
                    rox_i18n::t!("plugin-action-stopped", action = label),
                )
                .post(origin, cx);
            }
        })
        .ok();
    })
    .detach();
}

fn finished(label: &str, outcome: Outcome, asked: bool, origin: AnyWindowHandle, cx: &mut App) {
    // An MCP client never gets a file manager opened without the user's click.
    if asked
        && outcome.message.is_empty()
        && outcome.link.is_none()
        && let Some(path) = &outcome.reveal
    {
        reveal(path, cx);
        return;
    }

    let message: SharedString = match outcome.message.is_empty() {
        true => rox_i18n::t!("plugin-action-done", action = label.to_string()),
        false => outcome.message.into(),
    };

    let pinned = outcome.reveal.is_some() || outcome.link.is_some();
    let mut toast = Toast::new(Tone::Good, message).pinned(pinned);

    if !asked {
        toast = toast.title(rox_i18n::t!(
            "plugin-action-by-client",
            action = label.to_string()
        ));
    }

    if let Some(path) = outcome.reveal {
        toast = toast.action(
            rox_i18n::t!("plugin-action-show-in-folder"),
            icons::FOLDER,
            move |_, cx| reveal(&path, cx),
        );
    }

    if let Some(url) = outcome.link {
        toast = toast.action(
            rox_i18n::t!("plugin-action-open-link"),
            icons::EXTERNAL_LINK,
            move |_, cx| rox_core::desktop::open_url(cx, "plugin action: open link", &url),
        );
    }

    toast.post(origin, cx);
}

fn failed(label: &str, error: String, origin: AnyWindowHandle, cx: &mut App) {
    Toast::new(Tone::Bad, error)
        .title(rox_i18n::t!(
            "plugin-action-failed",
            action = label.to_string()
        ))
        .post(origin, cx);
}

/// The plugin's path; the wire made sure it's absolute. Only shown in the file manager.
fn reveal(path: &str, cx: &mut App) {
    let path = Path::new(path);
    if !rox_library::open_files::may_look_at(path) {
        log::warn!("show in folder: a plugin named another computer, nothing opened");
        return;
    }

    match path.exists() {
        true => rox_core::desktop::reveal_path(cx, "plugin action: reveal folder", path),
        false => log::warn!("show in folder: {} is gone", path.display()),
    }
}

struct ActionForm {
    source: String,
    action: ActionDecl,
    items: Vec<String>,
    origin: AnyWindowHandle,
    fields: Vec<FormField>,
}

struct FormField {
    key: String,
    label: SharedString,
    description: Option<SharedString>,
    required: bool,
    value: FieldValue,
}

enum FieldValue {
    Text {
        input: Entity<InputState>,
        number: Option<Number>,
    },
    Toggle(bool),
    Choice {
        options: Vec<Value>,
        picked: Value,
    },
    /// A choice whose options the plugin lists when the form opens.
    Asked {
        options: Asked,
        picked: Option<String>,
        default: String,
    },
}

enum Asked {
    Waiting,
    Listed(Vec<(String, String)>),
    Failed(SharedString),
}

#[derive(Clone, Copy)]
enum Number {
    Integer,
    Float,
}

impl ActionForm {
    fn new(
        source: String,
        action: ActionDecl,
        items: Vec<String>,
        origin: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let required: Vec<String> = action.params["required"]
            .as_array()
            .map(|keys| {
                keys.iter()
                    .filter_map(|k| k.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();

        let fields: Vec<FormField> = action
            .param_fields()
            .into_iter()
            .map(|(key, schema)| {
                let label = schema["title"].as_str().unwrap_or(&key).to_string().into();
                let description = schema["description"].as_str().map(|d| d.to_string().into());
                let value = field_value(&schema, window, cx);

                FormField {
                    required: required.contains(&key),
                    key,
                    label,
                    description,
                    value,
                }
            })
            .collect();

        for (index, field) in fields.iter().enumerate() {
            if matches!(field.value, FieldValue::Asked { .. }) {
                Self::ask(index, &source, &action.id, &field.key, &items, cx);
            }
        }

        ActionForm {
            source,
            action,
            items,
            origin,
            fields,
        }
    }

    fn ask(
        index: usize,
        source: &str,
        action: &str,
        field: &str,
        items: &[String],
        cx: &mut Context<Self>,
    ) {
        let listing = plugin_actions::options(source, action, field, items.to_vec(), cx);
        let source = source.to_string();

        cx.spawn(async move |this, cx| {
            let listed = listing.await;

            this.update(cx, |this, cx| {
                let Some(FieldValue::Asked {
                    options,
                    picked,
                    default,
                }) = this.fields.get_mut(index).map(|f| &mut f.value)
                else {
                    return;
                };

                if let Err(e) = &listed {
                    log::warn!("{source}: listing an action's options: {e}");
                }

                (*options, *picked) = settle(listed, default);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn params(&self, cx: &App) -> Option<Value> {
        let mut params = Map::new();

        for field in &self.fields {
            let value = match &field.value {
                FieldValue::Toggle(on) => Some(Value::Bool(*on)),
                FieldValue::Choice { picked, .. } => (!picked.is_null()).then(|| picked.clone()),
                FieldValue::Asked { picked, .. } => picked.clone().map(Value::String),

                FieldValue::Text { input, number } => {
                    let text = input.read(cx).value().trim().to_string();

                    match (text.is_empty(), number) {
                        (true, _) => None,
                        (false, None) => Some(Value::String(text)),
                        (false, Some(Number::Integer)) => Some(text.parse::<i64>().ok()?.into()),
                        (false, Some(Number::Float)) => Some(text.parse::<f64>().ok()?.into()),
                    }
                }
            };

            match value {
                Some(value) => {
                    params.insert(field.key.clone(), value);
                }
                None if field.required => return None,
                None => {}
            }
        }

        Some(Value::Object(params))
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(params) = self.params(cx) else {
            return;
        };

        let (source, action, items) =
            (self.source.clone(), self.action.clone(), self.items.clone());
        run(source, action, items, params, self.origin, cx);

        window.remove_window();
    }

    fn control(&self, index: usize, field: &FormField, cx: &mut Context<Self>) -> gpui::AnyElement {
        match &field.value {
            FieldValue::Text { input, .. } => Input::new(input).w(px(220.)).into_any_element(),

            FieldValue::Toggle(on) => crate::panel::toggle(
                *on,
                move |this: &mut Self, on, cx| {
                    if let Some(FieldValue::Toggle(value)) =
                        this.fields.get_mut(index).map(|f| &mut f.value)
                    {
                        *value = on;
                    }
                    cx.notify();
                },
                cx,
            )
            .into_any_element(),

            FieldValue::Choice { options, picked } => {
                let form = cx.entity().downgrade();
                let options = options.clone();
                let current = picked.clone();

                select_field(
                    SharedString::from(format!("action-param-{}", field.key)),
                    plain(picked),
                    picked.is_null(),
                )
                .dropdown_menu(move |mut menu, _, _| {
                    for option in &options {
                        let (form, value) = (form.clone(), option.clone());

                        menu = menu.item(
                            PopupMenuItem::new(plain(option))
                                .checked(*option == current)
                                .on_click(move |_, _, cx| {
                                    form.update(cx, |this, cx| {
                                        if let Some(FieldValue::Choice { picked, .. }) =
                                            this.fields.get_mut(index).map(|f| &mut f.value)
                                        {
                                            *picked = value.clone();
                                        }
                                        cx.notify();
                                    })
                                    .ok();
                                }),
                        );
                    }

                    menu
                })
                .into_any_element()
            }

            FieldValue::Asked {
                options: Asked::Waiting,
                ..
            } => asked_note(rox_i18n::t!("plugin-action-options-waiting")),

            FieldValue::Asked {
                options: Asked::Failed(reason),
                ..
            } => asked_note(reason.clone()),

            FieldValue::Asked {
                options: Asked::Listed(options),
                picked,
                ..
            } => {
                let form = cx.entity().downgrade();
                let options = options.clone();
                let current = picked.clone();
                let shown = options
                    .iter()
                    .find(|(value, _)| Some(value) == current.as_ref())
                    .map(|(_, label)| label.clone())
                    .unwrap_or_else(|| rox_i18n::t!("plugin-action-options-none").to_string());

                select_field(
                    SharedString::from(format!("action-param-{}", field.key)),
                    shown,
                    current.is_none(),
                )
                .dropdown_menu(move |mut menu, _, _| {
                    for (value, label) in &options {
                        let (form, value) = (form.clone(), value.clone());

                        menu = menu.item(
                            PopupMenuItem::new(label.clone())
                                .checked(Some(&value) == current.as_ref())
                                .on_click(move |_, _, cx| {
                                    form.update(cx, |this, cx| {
                                        if let Some(FieldValue::Asked { picked, .. }) =
                                            this.fields.get_mut(index).map(|f| &mut f.value)
                                        {
                                            *picked = Some(value.clone());
                                        }
                                        cx.notify();
                                    })
                                    .ok();
                                }),
                        );
                    }

                    menu
                })
                .into_any_element()
            }
        }
    }
}

fn asked_note(text: impl Into<SharedString>) -> gpui::AnyElement {
    div()
        .w(px(220.))
        .text_sm()
        .text_color(palette::text_muted())
        .child(text.into())
        .into_any_element()
}

/// An asked field once the plugin answers: the default picked when it's listed, else the first
/// option, and nothing picked when the plugin listed none or failed.
fn settle(listed: Result<Vec<(String, String)>, String>, default: &str) -> (Asked, Option<String>) {
    match listed {
        Ok(listed) => {
            let picked = listed
                .iter()
                .find(|(value, _)| value == default)
                .or(listed.first())
                .map(|(value, _)| value.clone());

            (Asked::Listed(listed), picked)
        }

        Err(e) => (Asked::Failed(e.into()), None),
    }
}

fn field_value(schema: &Value, window: &mut Window, cx: &mut Context<ActionForm>) -> FieldValue {
    let default = &schema["default"];

    if let Some(options) = schema["enum"].as_array() {
        let picked = match options.contains(default) {
            true => default.clone(),
            false => options.first().cloned().unwrap_or(Value::Null),
        };

        return FieldValue::Choice {
            options: options.clone(),
            picked,
        };
    }

    if schema["format"] == "options" {
        return FieldValue::Asked {
            options: Asked::Waiting,
            picked: None,
            default: plain(default),
        };
    }

    let number = match schema["type"].as_str() {
        Some("boolean") => return FieldValue::Toggle(default.as_bool().unwrap_or(false)),
        Some("integer") => Some(Number::Integer),
        Some("number") => Some(Number::Float),
        _ => None,
    };

    let secret = schema["format"] == "password";
    let text = plain(default);
    let input = cx.new(|cx| {
        InputState::new(window, cx)
            .masked(secret)
            .default_value(text)
    });

    cx.observe(&input, |_, _, cx| cx.notify()).detach();

    FieldValue::Text { input, number }
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

impl Render for ActionForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.params(cx).is_some();

        let rows: Vec<_> = (0..self.fields.len())
            .map(|index| {
                let field = &self.fields[index];
                let (label, description) = (field.label.clone(), field.description.clone());
                let control = self.control(index, &self.fields[index], cx);

                crate::panel::setting_row(label, description, control)
            })
            .collect();

        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_t_1()
            .border_color(palette::border())
            .bg(palette::bg_panel())
            .child(small_button(
                rox_i18n::t!("plugin-action-run"),
                icons::PLAY,
                !ready,
                cx.listener(|this, _, window, cx| this.submit(window, cx)),
            ))
            .child(small_button(
                rox_i18n::t!("settings-common-cancel"),
                icons::CLOSE,
                false,
                cx.listener(|_, _, window, _| window.remove_window()),
            ));

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .child(
                div()
                    .id("plugin-action-fields")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(tokens::SPACE_MD)
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_SM)
                    .children(rows),
            )
            .child(footer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(values: &[&str]) -> Result<Vec<(String, String)>, String> {
        Ok(values
            .iter()
            .map(|value| (value.to_string(), value.to_uppercase()))
            .collect())
    }

    #[test]
    fn an_asked_field_picks_its_default_or_the_first_option_or_nothing() {
        let (options, picked) = settle(listed(&["a", "b"]), "b");
        assert!(matches!(options, Asked::Listed(ref l) if l.len() == 2));
        assert_eq!(picked.as_deref(), Some("b"));

        let (_, picked) = settle(listed(&["a", "b"]), "gone");
        assert_eq!(picked.as_deref(), Some("a"), "a default it doesn't list");

        let (_, picked) = settle(listed(&[]), "a");
        assert_eq!(picked, None);

        let (options, picked) = settle(Err("the service is down".into()), "a");
        assert!(matches!(options, Asked::Failed(ref why) if why.as_ref() == "the service is down"));
        assert_eq!(picked, None);
    }
}
