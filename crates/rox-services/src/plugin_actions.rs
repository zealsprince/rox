use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use gpui::{App, Task};
use rox_plugins::wire::{self, ActionAnswer, JobState};
use serde_json::{Value, json};

use crate::plugins::{await_first_apply, host_for, running};

pub use rox_plugins::manifest::ActionDecl;
pub use rox_plugins::wire::Outcome;

const POLL: Duration = Duration::from_secs(1);

const STOP_GRACE: Duration = Duration::from_secs(10);

static FLAGGED: LazyLock<Mutex<HashMap<String, Flagged>>> = LazyLock::new(Default::default);

static FLAGS_MOVED: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
struct Flagged {
    reports: u64,
    flags: HashMap<String, Vec<String>>,
}

pub fn flags_since(source: &str, seen: u64) -> Option<(u64, HashMap<String, Vec<String>>)> {
    let flagged = FLAGGED.lock().ok()?;
    let found = flagged.get(source)?;

    (found.reports != seen).then(|| (found.reports, found.flags.clone()))
}

pub fn known_flags(source: &str) -> HashMap<String, Vec<String>> {
    flags_since(source, u64::MAX)
        .map(|(_, flags)| flags)
        .unwrap_or_default()
}

pub fn flags_for(source: &str, item: &str) -> Option<Vec<String>> {
    FLAGGED.lock().ok()?.get(source)?.flags.get(item).cloned()
}

pub fn flags_moved() -> u64 {
    FLAGS_MOVED.load(Ordering::Relaxed)
}

pub(crate) fn bump_flags() {
    FLAGS_MOVED.fetch_add(1, Ordering::Relaxed);
}

pub fn note(source: &str, flags: &HashMap<String, Vec<String>>) {
    if flags.is_empty() {
        return;
    }

    let Ok(mut flagged) = FLAGGED.lock() else {
        return;
    };

    let found = flagged.entry(source.to_string()).or_default();
    let moved = flags
        .iter()
        .any(|(item, now)| found.flags.get(item) != Some(now));
    if !moved {
        return;
    }

    found
        .flags
        .extend(flags.iter().map(|(item, now)| (item.clone(), now.clone())));
    drop(flagged);

    bump_flags();
}

pub(crate) fn report(source: &str, flags: HashMap<String, Vec<String>>) {
    if flags.is_empty() {
        return;
    }

    if let Ok(mut flagged) = FLAGGED.lock() {
        let found = flagged.entry(source.to_string()).or_default();
        found.reports += 1;
        found.flags.extend(flags);
    }
    bump_flags();
}

pub fn actions(source: &str) -> Vec<ActionDecl> {
    running(source)
        .and_then(|running| {
            let manifest = running.host.manifest();
            manifest
                .capabilities
                .source
                .as_ref()
                .map(|cap| cap.actions.clone())
        })
        .unwrap_or_default()
}

/// The socket keeps the plain labels: they're what a script matches on.
pub fn shown_actions(source: &str) -> Vec<ActionDecl> {
    let locale = rox_i18n::locale();

    actions(source)
        .into_iter()
        .map(|action| in_language(action, locale))
        .collect()
}

fn in_language(mut action: ActionDecl, locale: &str) -> ActionDecl {
    action.label = action.labels.shown(&action.label, locale).to_string();

    for (key, texts) in &action.fields {
        let property = action
            .params
            .get_mut("properties")
            .and_then(|properties| properties.get_mut(key.as_str()));
        if let Some(property) = property {
            texts.apply(property, locale);
        }
    }

    action
}

pub enum Started {
    Done(Outcome),
    Job(Arc<Job>),
}

/// The choices for one `"format": "options"` field of an action, as `(value, label)`.
pub fn options(
    source: &str,
    action: &str,
    field: &str,
    items: Vec<String>,
    cx: &App,
) -> Task<Result<Vec<(String, String)>, String>> {
    let source = source.to_string();
    let params = json!({ "action": action, "field": field, "items": items });

    cx.background_executor().spawn(async move {
        await_first_apply(&source);
        let host = host_for(&source)?;

        ask_options(&host, params)
    })
}

fn ask_options(host: &rox_plugins::Host, params: Value) -> Result<Vec<(String, String)>, String> {
    let answer = host.call("source.options", params, host.timeouts().listing)?;
    let answer: wire::OptionsAnswer = wire::decode(answer)?;

    Ok(answer
        .options
        .into_iter()
        .map(|option| (option.value, option.label))
        .collect())
}

pub fn run(
    source: &str,
    action: &ActionDecl,
    items: Vec<String>,
    params: Value,
    cx: &App,
) -> Task<Result<Started, String>> {
    let source = source.to_string();
    let action = action.clone();

    cx.background_executor()
        .spawn(async move { start(source, action, items, params) })
}

fn start(
    source: String,
    action: ActionDecl,
    items: Vec<String>,
    params: Value,
) -> Result<Started, String> {
    await_first_apply(&source);
    let host = host_for(&source)?;

    let params = json!({ "action": action.id, "items": items, "params": params });
    let answer = host.call("source.action", params, host.timeouts().listing)?;
    if answer.is_null() {
        return Ok(Started::Done(Outcome::default()));
    }

    let mut answer: ActionAnswer = wire::decode(answer)?;
    report(&source, std::mem::take(&mut answer.flags));

    let Some(id) = answer.job.clone() else {
        return Ok(Started::Done(answer.outcome()));
    };

    let plugin = running(&source)
        .map(|running| running.label.clone())
        .unwrap_or_else(|| source.clone());

    let job = Arc::new(Job {
        serial: SERIAL.fetch_add(1, Ordering::Relaxed),
        source,
        plugin,
        label: action.label,
        id,
        done: AtomicU64::new(0),
        total: AtomicU64::new(0),
        text: Mutex::new(answer.message),
        stop: AtomicBool::new(false),
    });
    JOBS.lock().unwrap().push(job.clone());

    Ok(Started::Job(job))
}

pub struct Job {
    pub serial: u64,
    pub source: String,
    pub plugin: String,
    pub label: String,
    id: String,
    done: AtomicU64,
    total: AtomicU64,
    text: Mutex<String>,
    stop: AtomicBool,
}

impl Job {
    pub fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    pub fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }

    pub fn text(&self) -> String {
        self.text.lock().unwrap().clone()
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

static JOBS: LazyLock<Mutex<Vec<Arc<Job>>>> = LazyLock::new(|| Mutex::new(Vec::new()));

static SERIAL: AtomicU64 = AtomicU64::new(1);

pub fn jobs() -> Vec<Arc<Job>> {
    JOBS.lock().unwrap().clone()
}

pub fn job(serial: u64) -> Option<Arc<Job>> {
    jobs().into_iter().find(|job| job.serial == serial)
}

pub enum JobEnd {
    Finished(Outcome),
    Failed(String),
    Stopped,
}

pub fn watch(job: Arc<Job>, cx: &App) -> Task<JobEnd> {
    let executor = cx.background_executor().clone();

    cx.background_executor().spawn(async move {
        let mut stop_sent: Option<Instant> = None;

        let end = loop {
            executor.timer(POLL).await;

            if job.stopping() && stop_sent.is_none() {
                stop_sent = Some(Instant::now());

                if let Err(e) = call(&job, "source.cancel") {
                    log::warn!("{}: cancel job {}: {e}", job.source, job.id);
                }
            }

            let mut state = match call(&job, "source.job").and_then(wire::decode::<JobState>) {
                Ok(state) => state,
                Err(_) if stop_sent.is_some() => break JobEnd::Stopped,
                Err(e) => break JobEnd::Failed(e),
            };

            report(&job.source, std::mem::take(&mut state.flags));

            job.done.store(state.done, Ordering::Relaxed);
            job.total.store(state.total, Ordering::Relaxed);
            *job.text.lock().unwrap() = state.text.clone();

            match (state.error.clone(), state.finished) {
                (Some(_), _) if stop_sent.is_some() => break JobEnd::Stopped,
                (Some(error), _) => break JobEnd::Failed(error),
                (None, true) => break JobEnd::Finished(state.outcome()),
                (None, false) => {}
            }

            if stop_sent.is_some_and(|sent| sent.elapsed() > STOP_GRACE) {
                break JobEnd::Stopped;
            }
        };

        JOBS.lock()
            .unwrap()
            .retain(|running| !Arc::ptr_eq(running, &job));

        end
    })
}

fn call(job: &Job, method: &'static str) -> Result<Value, String> {
    let host = host_for(&job.source)?;
    host.call(method, json!({ "job": job.id }), host.timeouts().listing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(item: &str, now: &[&str]) -> HashMap<String, Vec<String>> {
        HashMap::from([(
            item.to_string(),
            now.iter().map(|f| f.to_string()).collect(),
        )])
    }

    #[test]
    fn a_library_row_reads_the_newest_flags_listed_or_reported() {
        let source = "plugin:flags-test";
        assert!(known_flags(source).is_empty());

        note(source, &flags("t1", &["online"]));
        assert_eq!(known_flags(source)["t1"], ["online"]);
        assert_eq!(
            flags_since(source, 0),
            None,
            "a listing isn't news to the panel that listed it"
        );

        report(source, flags("t1", &["favourite", "online"]));
        assert_eq!(known_flags(source)["t1"], ["favourite", "online"]);
        assert_eq!(flags_since(source, 0).map(|(seen, _)| seen), Some(1));
    }

    #[test]
    fn a_fields_options_come_from_the_plugin_as_values_with_labels() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = crate::plugin_ratings::tests::echo(&tmp, json!({})) else {
            return;
        };

        let asked = json!({ "action": "add", "field": "playlist", "items": ["t1", "t2"] });
        assert_eq!(
            ask_options(&host, asked).unwrap(),
            [
                ("playlist-1".to_string(), "One of 2".to_string()),
                ("playlist-2".to_string(), "playlist-2".to_string()),
            ],
            "an option with no label shows its value"
        );
        host.stop("test over");

        let refusing =
            crate::plugin_ratings::tests::echo(&tmp, json!({ "refuse": "source.options" }))
                .unwrap();
        let asked = json!({ "action": "add", "field": "playlist", "items": [] });
        assert!(ask_options(&refusing, asked).is_err());
        refusing.stop("test over");
    }

    #[test]
    fn an_action_is_shown_in_rox_language_and_keeps_its_id_and_schema() {
        let document = json!({
            "id": "tones", "name": "Tones", "version": "1.0.0", "api": 1,
            "entry": { "script": { "path": "tones.py", "interpreter": "python3" } },
            "capabilities": { "source": { "label": "Tones", "actions": [{
                "id": "export", "label": "Export WAV", "on": ["track"],
                "params": { "type": "object", "properties": {
                    "seconds": { "type": "integer", "title": "Length", "minimum": 1 } } }
            }] } },
            "translations": { "de": { "actions": { "export": {
                "label": "WAV exportieren",
                "params": { "seconds": { "title": "Länge" } }
            } } } },
        });
        let manifest = rox_plugins::manifest::parse(&document.to_string()).unwrap();
        let action = manifest.capabilities.source.unwrap().actions.remove(0);

        let german = in_language(action.clone(), "de");
        assert_eq!(german.id, "export");
        assert_eq!(german.label, "WAV exportieren");
        assert_eq!(german.params["properties"]["seconds"]["title"], "Länge");
        assert_eq!(german.params["properties"]["seconds"]["minimum"], 1);

        let french = in_language(action, "fr");
        assert_eq!(french.label, "Export WAV");
        assert_eq!(french.params["properties"]["seconds"]["title"], "Length");
    }
}
