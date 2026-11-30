//! The control socket's app side (ADR 22): rox-ipc owns the wire, this
//! module owns the answers. Requests drain on the foreground executor and
//! drive the same player and library entities the panels do, so the socket
//! can never say something the UI wouldn't.
//!
//! Surface, version 1: `transport.*`, `queue.*`, `library.*`, `tasks.*`,
//! `plugins.*`, `workspace.*`, `assets.import`, `objects.*`, `settings.*`,
//! `ai.status`, and `event.*` pushes after `subscribe`. `debug.*` is the
//! runtime test surface; its input half is the sibling `drive` module and its
//! frame timer is `frames`.

use std::path::PathBuf;

use gpui::{App, Entity};
use serde_json::{Value, json};

use rox_ipc::{Request, RpcError};
use rox_library::cue::TrackKey;
use rox_panel_api::panel::AppState;
use rox_panels::milkdrop::MilkdropPanel;
use rox_playback::Shift;
use rox_plugins::Kind;
use rox_services::player::AbState;

/// Each row costs a keyed read, so the cap bounds one greedy query.
const SEARCH_LIMIT_DEFAULT: usize = 50;
const SEARCH_LIMIT_MAX: usize = 500;

/// A failed bind logs and returns; rox runs on without the surface.
pub fn serve(state: &AppState, cx: &mut App) {
    let path = rox_ipc::socket_path(&rox_core::settings::data_dir());
    let server = match rox_ipc::Server::bind(&path) {
        Ok(server) => server,
        Err(err) => {
            log::warn!("control socket: not serving: {err}");
            return;
        }
    };
    log::info!("control socket: listening at {}", path.display());
    let (requests, events, cleanup) = server.spawn();
    publish_events(state, events, cx);
    let state = state.clone();
    cx.spawn(async move |cx| {
        while let Ok(request) = requests.recv().await {
            if cx.update(|cx| dispatch(&state, request, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
    cx.on_app_quit(move |_| {
        let cleanup = cleanup.clone();
        async move { cleanup.remove() }
    })
    .detach();
}

struct Snapshot {
    playing: bool,
    active: bool,
    volume: f32,
    muted: bool,
    queue_rev: Option<u64>,
    track: Option<TrackKey>,
    ab: AbState,
}

impl Snapshot {
    fn take(state: &AppState, cx: &App) -> Snapshot {
        let player = state.player.read(cx);
        Snapshot {
            playing: player.is_playing(),
            active: player.is_active(),
            volume: player.volume(),
            muted: player.muted(),
            queue_rev: player.queue_rev(),
            track: player.now_playing().map(|now| now.key),
            ab: player.ab_state(),
        }
    }
}

/// Diffs a small snapshot on every player notify and emits only what moved.
/// The emit never blocks: rox-ipc cuts off a consumer that can't keep up.
fn publish_events(state: &AppState, events: rox_ipc::Events, cx: &mut App) {
    let state = state.clone();
    let player = state.player.clone();
    let mut seen = Snapshot::take(&state, cx);
    cx.observe(&player, move |_, cx| {
        let now = Snapshot::take(&state, cx);
        if now.track != seen.track {
            events.emit("event.track", now_playing(&state, cx));
        }
        if (now.playing, now.active, now.muted) != (seen.playing, seen.active, seen.muted)
            || now.volume != seen.volume
            || now.ab != seen.ab
        {
            events.emit("event.playback", status(&state, cx));
        }
        if now.queue_rev != seen.queue_rev {
            events.emit("event.queue", json!({ "queue_rev": now.queue_rev }));
        }
        seen = now;
    })
    .detach();
}

/// The blocking answers (art reads, search, track and history reads, the
/// queue's rows, plugin calls) respond from the background executor.
fn dispatch(state: &AppState, request: Request, cx: &mut App) {
    match request.method.as_str() {
        "library.search" => return search(state, request, cx),
        "library.artwork" => return artwork(request, cx),
        "library.track" => return super::ipc_track::track(state, request, cx),
        "library.history" => return super::ipc_track::history(state, request, cx),
        "queue.list" => return super::ipc_track::queue_list(state, request, cx),
        "plugins.browse" => return super::ipc_plugins::browse(state, request, cx),
        "plugins.search" => return super::ipc_plugins::search(state, request, cx),
        "plugins.action" => return super::ipc_plugins::action(request, cx),
        "plugins.install" => {
            return super::ipc_documents::install_package(request, Kind::Plugin, cx);
        }
        "renderers.install" => {
            return super::ipc_documents::install_package(request, Kind::Renderer, cx);
        }
        "workspace.import" => return super::ipc_documents::import_workspace(request, cx),
        "workspace.save" => return super::ipc_documents::save_workspace(request, cx),
        "workspace.export" => return super::ipc_documents::export_workspace(request, cx),
        "assets.import" => return super::ipc_documents::import_asset(request, cx),
        "plugins.pack" => return super::ipc_documents::pack_package(request, Kind::Plugin, cx),
        "renderers.pack" => {
            return super::ipc_documents::pack_package(request, Kind::Renderer, cx);
        }
        "debug.frames" => return super::frames::request(request, cx),
        // Debug builds only, like the origin override it drives.
        #[cfg(debug_assertions)]
        "debug.catalog" => return super::ipc_catalog::request(request, cx),
        _ => {}
    }
    let result = route(state, &request.method, &request.params, cx);
    request.respond(result);
}

fn route(state: &AppState, method: &str, params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    match method {
        "transport.status" => Ok(status(state, cx)),
        // Stored, not placed: placing goes through a canvas's confirm.
        "objects.install" => {
            let path = super::ipc_documents::path_param(params)?;
            let name = crate::objects::install(&path).map_err(RpcError::app)?;
            Ok(json!({ "name": name }))
        }
        "objects.export" => super::ipc_documents::export_object(params, cx),
        "transport.toggle" => {
            state.player.read(cx).toggle_pause();
            Ok(status(state, cx))
        }
        "transport.play" => {
            let player = state.player.read(cx);
            if !player.is_playing() {
                player.toggle_pause();
            }
            Ok(status(state, cx))
        }
        "transport.pause" => {
            let player = state.player.read(cx);
            if player.is_playing() {
                player.toggle_pause();
            }
            Ok(status(state, cx))
        }
        "transport.next" => {
            state.player.update(cx, |player, cx| player.next(cx));
            Ok(status(state, cx))
        }
        "transport.prev" => {
            state.player.read(cx).prev();
            Ok(status(state, cx))
        }
        "transport.stop" => {
            state.player.update(cx, |player, cx| player.stop(cx));
            Ok(status(state, cx))
        }
        // On a station there's no position, only the tape: `to` means seconds behind
        // live and `by` keeps its direction. `behind` says so outright and refuses
        // anything that isn't live.
        "transport.seek" => {
            let player = state.player.read(cx);
            let now = player.now_playing();
            let live = now.as_ref().is_some_and(|now| now.live);
            if let Some(behind) = params.get("behind").and_then(Value::as_f64) {
                if !live {
                    return Err(RpcError::app(
                        "nothing live is playing; \"behind\" only means something on a station",
                    ));
                }
                player.seek_live(behind);
            } else if let Some(to) = params.get("to").and_then(Value::as_f64) {
                match live {
                    true => player.seek_live(to),
                    false => player.seek_to(to),
                }
            } else if let Some(by) = params.get("by").and_then(Value::as_f64) {
                // The player knows which timeline is playing, and reads the distance off
                // the tape, which keeps growing under a pause.
                player.seek_by(by);
            } else {
                return Err(RpcError::invalid_params(
                    "seek takes {\"to\": seconds}, {\"by\": seconds}, or \
                     {\"behind\": seconds} on a station",
                ));
            }
            Ok(status(state, cx))
        }
        "transport.set_volume" => {
            let volume = params
                .get("volume")
                .and_then(Value::as_f64)
                .ok_or_else(|| RpcError::invalid_params("set_volume takes {\"volume\": 0..2}"))?;
            state
                .player
                .update(cx, |player, cx| player.set_volume(volume as f32, cx));
            Ok(status(state, cx))
        }
        // `mark` steps the button's three-press cycle, `clear` drops it, two
        // positions set it outright. Nothing playing is a refusal.
        "transport.ab" => {
            let a = params.get("a").and_then(Value::as_f64);
            let b = params.get("b").and_then(Value::as_f64);
            let action = params.get("action").and_then(Value::as_str);
            match (action, a, b) {
                (None, Some(a), Some(b)) | (Some("set"), Some(a), Some(b)) => {
                    state
                        .player
                        .update(cx, |player, cx| player.ab_set(a, b, cx))
                        .map_err(RpcError::app)?;
                }
                (Some("mark"), None, None) => {
                    if state.player.read(cx).now_playing().is_none() {
                        return Err(RpcError::app("nothing is playing"));
                    }
                    state.player.update(cx, |player, cx| player.ab_mark(cx));
                }
                (Some("clear"), None, None) => {
                    state.player.update(cx, |player, cx| player.ab_clear(cx));
                }
                _ => {
                    return Err(RpcError::invalid_params(
                        "ab takes {\"action\": \"mark\"|\"clear\"} or {\"a\": secs, \"b\": secs}",
                    ));
                }
            }
            Ok(status(state, cx))
        }
        "queue.add" => queue_add(state, params, cx),
        "queue.remove" => {
            let ids = id_list(params)?;
            state.player.read(cx).remove_many_from_queue(ids);
            Ok(Value::Null)
        }
        "queue.move" => {
            let id = params
                .get("id")
                .and_then(Value::as_u64)
                .ok_or_else(|| RpcError::invalid_params("move takes {\"id\", \"after\"?}"))?;
            let after = params.get("after").and_then(Value::as_u64);
            state.player.read(cx).move_in_queue(id, after);
            Ok(Value::Null)
        }
        "queue.jump" => {
            let id = params
                .get("id")
                .and_then(Value::as_u64)
                .ok_or_else(|| RpcError::invalid_params("jump takes {\"id\"}"))?;
            state.player.read(cx).jump_to(id);
            Ok(Value::Null)
        }
        "library.now_playing" => Ok(now_playing(state, cx)),
        // Refused while the library is busy: rescan() would silently no-op.
        "library.rescan" => {
            let library = state.library.read(cx);
            if let Some(busy) = library.busy() {
                return Err(RpcError::app(format!("the library is busy: {busy}")));
            }
            if !library.can_rescan() {
                return Err(RpcError::app(
                    "no library folders to rescan; open one in rox first",
                ));
            }
            state.library.update(cx, |library, cx| library.rescan(cx));
            Ok(json!({ "started": true }))
        }
        "library.folders" => Ok(library_folders(state, cx)),
        "library.add_folder" => add_folder(state, params, cx),
        "library.remove_folder" => remove_folder(state, params, cx),
        "settings.list" => Ok(super::ipc_settings::list()),
        "settings.get" => super::ipc_settings::get(params),
        "settings.set" => super::ipc_settings::set(params, cx),
        "tasks.status" => Ok(tasks_status(state, cx)),
        "tasks.start" => tasks_start(state, params, cx),
        "tasks.stop" => tasks_stop(params, cx),
        "plugins.list" => Ok(super::ipc_plugins::list()),
        // rox-mcp asks this before each tool call (ADR 22). The socket stays up
        // either way; the toggles only gate AI tooling.
        "ai.status" => {
            let settings = rox_core::settings::Settings::load();
            Ok(json!({
                "enabled": settings.ai_enabled,
                "mcp": settings.mcp_enabled,
                "plugins": settings.mcp_plugins,
            }))
        }
        "debug.settings" => {
            let mut dump = serde_json::to_value(rox_core::settings::Settings::load())
                .map_err(RpcError::app)?;
            redact(&mut dump);
            Ok(dump)
        }
        // Cumulative, never reset: sample twice and diff for rates.
        "debug.thumbs" => {
            serde_json::to_value(state.thumbs.read(cx).stats()).map_err(RpcError::app)
        }
        "debug.panels" => panel_tree(cx),
        // Step through looks by name without driving the settings dialog.
        "debug.workspace" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| RpcError::invalid_params("workspace takes {\"name\"}"))?;
            if crate::workspaces::resolve(name).is_none() {
                return Err(RpcError::app(format!("no workspace named {name}")));
            }
            crate::workspace::apply_workspace_to_front(name, cx);
            Ok(Value::Null)
        }
        // Every canvas drawn at one moment of its clock, to compare two builds'
        // pixels. Null lets the clocks run on.
        "debug.canvas_clock" => {
            let seconds = match params.get("seconds") {
                None | Some(Value::Null) => None,
                Some(value) => Some(value.as_f64().filter(|s| s.is_finite()).ok_or_else(|| {
                    RpcError::invalid_params("canvas_clock takes {\"seconds\": number|null}")
                })?),
            };
            crate::canvas::routes::hold_clock(seconds);
            cx.refresh_windows();
            Ok(Value::Null)
        }
        // The preset-authoring loop. `frame` is the engine's own readback, free of
        // the panel's tint and grade.
        "debug.milkdrop" => milkdrop(params, cx),
        // Entity counts by type for leak hunting; rides the vendored entity-map accessor.
        "debug.entities" => {
            let counts = cx.entity_diagnostic_counts();
            let total: usize = counts.iter().map(|(_, n)| n).sum();
            Ok(json!({
                "total": total,
                "by_type": counts
                    .into_iter()
                    .map(|(name, n)| json!([name, n]))
                    .collect::<Vec<_>>(),
            }))
        }
        // Fault the output the way an unplugged device would, so the recovery path
        // can be exercised on purpose.
        "debug.device_lost" => {
            let faulted = state.player.read(cx).fault_output();
            if !faulted {
                return Err(RpcError::app("nothing is playing"));
            }
            Ok(json!({ "faulted": true }))
        }
        // What a finished Last.fm backfill does, so a test can write listens straight
        // into the database and publish them.
        "debug.reload_plays" => {
            state
                .library
                .update(cx, |library, cx| library.reload_plays(cx));
            Ok(Value::Null)
        }
        other => super::drive::route(other, params, cx)
            .unwrap_or_else(|| Err(RpcError::method_not_found(other))),
    }
}

/// Credentials `debug.settings` blanks out, as dotted paths into the dump.
/// A dump lands in every transcript of a harness run, so a secret field added
/// to the settings goes here too; the test below fails on one named like a
/// secret that isn't listed.
const REDACTED: &[&str] = &["broadcast.user", "broadcast.password"];

const REDACTION: &str = "<redacted>";

/// An unset value stays as it was, so the dump still tells set from unset.
fn redact(dump: &mut Value) {
    for path in REDACTED {
        let pointer = format!("/{}", path.replace('.', "/"));
        let Some(value) = dump.pointer_mut(&pointer) else {
            continue;
        };

        let unset = value.is_null() || value.as_str().is_some_and(str::is_empty);
        if !unset {
            *value = Value::String(REDACTION.into());
        }
    }
}

fn library_folders(state: &AppState, cx: &App) -> Value {
    let library = state.library.read(cx);
    let folders: Vec<Value> = library
        .root_stats()
        .into_iter()
        .map(|(path, stats)| {
            json!({
                "path": path,
                "reachable": path.is_dir(),
                "tracks": stats.tracks,
                "albums": stats.albums,
                "bytes": stats.bytes,
            })
        })
        .collect();

    json!({
        "folders": folders,
        "busy": library.busy().map(|busy| busy.to_string()),
        "watching": library.watching(),
    })
}

/// The folder a picker would hand the Library panel, the launcher and the
/// Settings library page, given to the same `add_root` they end in, so it's
/// scanned, watched and saved alike. The list never nests: a folder inside
/// one already listed is rescanned rather than added, and one holding listed
/// folders takes their place.
fn add_folder(state: &AppState, params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    // A trust boundary: the scan reads whatever this names, so it has to
    // be a real folder, absolute and spelled plainly.
    let folder = super::ipc_documents::dir_param(params, "path")?;
    let library = state.library.read(cx);
    // add_root does nothing while the library is busy, so say so instead.
    if let Some(busy) = library.busy() {
        return Err(RpcError::app(format!("the library is busy: {busy}")));
    }

    let roots = library.roots();
    let covered_by = roots.iter().find(|root| folder.starts_with(root)).cloned();
    let absorbed: Vec<PathBuf> = match covered_by {
        Some(_) => Vec::new(),
        None => roots
            .iter()
            .filter(|root| root.starts_with(&folder))
            .cloned()
            .collect(),
    };

    state
        .library
        .update(cx, |library, cx| library.add_root(folder.clone(), cx));

    Ok(json!({
        "path": folder,
        "added": covered_by.is_none(),
        "covered_by": covered_by,
        "absorbed": absorbed,
        "scanning": true,
    }))
}

/// The Settings library page's remove: the folder leaves the list and its
/// tracks leave the library. The files stay where they are.
fn remove_folder(state: &AppState, params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let folder = super::ipc_documents::path_param(params)?;
    let library = state.library.read(cx);
    if let Some(busy) = library.busy() {
        return Err(RpcError::app(format!("the library is busy: {busy}")));
    }
    if !library.roots().contains(&folder) {
        return Err(RpcError::app(format!(
            "{} isn't a library folder; library.folders lists them",
            folder.display()
        )));
    }

    state
        .library
        .update(cx, |library, cx| library.remove_root(&folder, cx));

    Ok(json!({ "removed": folder }))
}

fn pass_param(params: &Value) -> Result<&str, RpcError> {
    match params.get("pass").and_then(Value::as_str) {
        Some(pass @ ("acoustic" | "replaygain" | "tempo" | "sortnames" | "romanize")) => Ok(pass),
        _ => Err(RpcError::invalid_params(
            "takes {\"pass\": \"acoustic\" | \"replaygain\" | \"tempo\" | \"sortnames\" \
             | \"romanize\"}",
        )),
    }
}

fn pass_json(enabled: bool, missing: u64, extra: Value, progress: Option<Value>) -> Value {
    let mut out = match progress {
        Some(Value::Object(mut fields)) => {
            fields.insert("running".into(), json!(true));
            fields.insert("enabled".into(), json!(enabled));
            fields.insert("missing".into(), json!(missing));
            Value::Object(fields)
        }
        _ => json!({ "running": false, "enabled": enabled, "missing": missing }),
    };
    // Merged flat so a pass's own numbers sit at the same depth as `missing`.
    if let (Some(out), Value::Object(extra)) = (out.as_object_mut(), extra) {
        out.extend(extra);
    }
    out
}

/// The library scan isn't here: it has `library.rescan`.
fn tasks_status(state: &AppState, cx: &App) -> Value {
    let settings = rox_core::settings::Settings::load();
    let source = rox_services::acoustic::acoustic_source();
    let library = state.library.read(cx);
    let bpm = library.bpm_breakdown();
    let sort = crate::sortnames_job::coverage(library.projection().map(|p| p.as_ref()));
    let romanize = crate::romanize_job::coverage(
        library.projection().map(|p| p.as_ref()),
        &crate::romanize_job::stale(&library.db_path()),
    );
    json!({
        "acoustic": pass_json(
            settings.acoustic_analysis,
            library.acoustic_coverage(source.id()).missing() as u64,
            json!({}),
            crate::embeddings::progress(cx).map(|p| json!({
                "done": p.done(), "total": p.total(), "failed": p.failed(),
                "current": p.current(), "stopping": p.stopping(), "eta_secs": p.eta_secs(),
            })),
        ),
        "replaygain": pass_json(
            true,
            library.replaygain_breakdown().missing,
            json!({}),
            crate::replaygain_job::progress(cx).map(|p| json!({
                "done": p.done(), "total": p.total(), "failed": p.failed(),
                "current": p.current(), "stopping": p.stopping(), "eta_secs": p.eta_secs(),
            })),
        ),
        "tempo": pass_json(
            settings.tempo_analysis,
            bpm.missing,
            // Heard with no beat: neither missing nor measured.
            json!({ "refused": bpm.refused }),
            crate::tempo_job::progress(cx).map(|p| json!({
                "done": p.done(), "total": p.total(), "failed": p.failed(),
                "current": p.current(), "stopping": p.stopping(), "eta_secs": p.eta_secs(),
            })),
        ),
        "sortnames": pass_json(
            true,
            sort.missing,
            // In artists, split by what the default (non-Latin) scope reaches.
            json!({ "unit": "artists", "non_latin": sort.non_latin, "total": sort.total }),
            crate::sortnames_job::progress(cx).map(|p| json!({
                "done": p.done(), "total": p.total(), "failed": p.failed(),
                "current": p.current(), "stopping": p.stopping(), "eta_secs": p.eta_secs(),
            })),
        ),
        "romanize": pass_json(
            true,
            romanize.missing,
            // In values, not tracks. Without the dictionary the kanji values are
            // skipped and the rest still runs.
            json!({
                "unit": "values",
                "total": romanize.total,
                "kanji": romanize.kanji,
                "dictionary_installed": crate::romanize_job::dictionary_installed(),
                "skipped": if crate::romanize_job::dictionary_installed() {
                    0
                } else {
                    romanize.kanji
                },
            }),
            crate::romanize_job::progress(cx).map(|p| json!({
                "done": p.done(), "total": p.total(), "failed": p.failed(),
                "current": p.current(), "stopping": p.stopping(), "eta_secs": p.eta_secs(),
            })),
        ),
        "plugin_jobs": super::ipc_plugins::jobs(),
    })
}

/// The tasks window's start button without its prompt, so the reply carries
/// what the prompt would show, and the passes' silent no-ops become errors.
/// The tempo pass takes an optional `retry_refused`.
fn tasks_start(state: &AppState, params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let pass = pass_param(params)?;
    let settings = rox_core::settings::Settings::load();
    let library = state.library.clone();
    let (missing, workers, pace, detail) = match pass {
        "acoustic" => {
            if crate::embeddings::progress(cx).is_some() {
                return Err(RpcError::app("the acoustic pass is already running"));
            }
            if !settings.acoustic_analysis {
                return Err(RpcError::app(
                    "acoustic analysis is switched off; turn on \"Describe How Tracks \
                     Sound\" on Settings > Library first",
                ));
            }
            let source = rox_services::acoustic::acoustic_source();
            let missing = library.read(cx).acoustic_coverage(source.id()).missing() as u64;
            let pace = settings
                .session
                .acoustic_pace
                .get(source.id())
                .copied()
                .unwrap_or_default();
            let detail = json!({ "model": source.label(), "save": settings.acoustic_save });
            crate::embeddings::start(library, cx);
            (missing, settings.acoustic_workers.max(1), pace, detail)
        }
        "replaygain" => {
            if crate::replaygain_job::progress(cx).is_some() {
                return Err(RpcError::app("the ReplayGain pass is already running"));
            }
            let missing = library.read(cx).replaygain_breakdown().missing;
            let detail = json!({ "save": settings.replay_gain.save });
            crate::replaygain_job::start(library, cx);
            (
                missing,
                settings.replaygain_workers.max(1),
                settings.session.replaygain_pace,
                detail,
            )
        }
        "sortnames" => {
            if crate::sortnames_job::progress(cx).is_some() {
                return Err(RpcError::app("the sort-name pass is already running"));
            }
            // The narrow scope: the wide one is an hour and a half.
            let scope = crate::sortnames_job::Scope::NonLatin;
            let missing =
                crate::sortnames_job::coverage(library.read(cx).projection().map(|p| p.as_ref()))
                    .non_latin;
            crate::sortnames_job::start(library, scope, cx);
            (
                missing,
                1,
                crate::sortnames_job::PACE,
                json!({ "scope": "non-latin", "unit": "artists" }),
            )
        }
        "romanize" => {
            if crate::romanize_job::progress(cx).is_some() {
                return Err(RpcError::app("the romanization pass is already running"));
            }
            let coverage = {
                let library = library.read(cx);
                crate::romanize_job::coverage(
                    library.projection().map(|p| p.as_ref()),
                    &crate::romanize_job::stale(&library.db_path()),
                )
            };
            let skipped = if crate::romanize_job::dictionary_installed() {
                0
            } else {
                coverage.kanji
            };
            crate::romanize_job::start(library, cx);
            (
                coverage.missing,
                1,
                settings.session.romanize_pace,
                json!({ "unit": "values", "kanji": coverage.kanji, "skipped": skipped }),
            )
        }
        _ => {
            if crate::tempo_job::progress(cx).is_some() {
                return Err(RpcError::app("the tempo pass is already running"));
            }
            if !settings.tempo_analysis {
                return Err(RpcError::app(
                    "tempo analysis is switched off; turn on \"Work Out How Fast Tracks \
                     Run\" on Settings > Library first",
                ));
            }
            let retry_refused = params
                .get("retry_refused")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let split = library.read(cx).bpm_breakdown();
            let missing = if retry_refused {
                split.refused
            } else {
                split.missing
            };
            crate::tempo_job::start(library, retry_refused, cx);
            (
                missing,
                settings.tempo_workers.max(1),
                settings.session.tempo_pace,
                json!({ "retry_refused": retry_refused }),
            )
        }
    };
    let mut reply = json!({
        "started": true,
        "missing": missing,
        "workers": workers,
        "estimate": rox_core::pace::estimate(pace, missing, workers),
    });
    if let (Value::Object(reply), Value::Object(detail)) = (&mut reply, detail) {
        reply.extend(detail);
    }
    Ok(reply)
}

/// Workers drop out at the next file, hence "stopping". `{"job": n}` stops a
/// plugin action's job instead.
fn tasks_stop(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    if let Some(serial) = params.get("job").and_then(Value::as_u64) {
        return super::ipc_plugins::stop_job(serial);
    }

    let pass = pass_param(params)?;
    let running = match pass {
        "acoustic" => crate::embeddings::progress(cx).is_some(),
        "replaygain" => crate::replaygain_job::progress(cx).is_some(),
        "sortnames" => crate::sortnames_job::progress(cx).is_some(),
        "romanize" => crate::romanize_job::progress(cx).is_some(),
        _ => crate::tempo_job::progress(cx).is_some(),
    };
    if !running {
        return Err(RpcError::app(format!("the {pass} pass isn't running")));
    }
    match pass {
        "acoustic" => crate::embeddings::stop(cx),
        "replaygain" => crate::replaygain_job::stop(cx),
        "sortnames" => crate::sortnames_job::stop(cx),
        "romanize" => crate::romanize_job::stop(cx),
        _ => crate::tempo_job::stop(cx),
    }
    Ok(json!({ "stopping": true }))
}

fn panel_tree(cx: &mut App) -> Result<Value, RpcError> {
    let workspace = workspace_for(None, cx)?;
    let dump = workspace.read(cx).dock().read(cx).dump(cx);
    serde_json::to_value(dump).map_err(RpcError::app)
}

pub(super) fn workspace_for(
    id: Option<u64>,
    cx: &mut App,
) -> Result<Entity<crate::workspace::Workspace>, RpcError> {
    cx.default_global::<rox_panel_api::windows::WorkspaceWindows>()
        .open
        .iter()
        .filter(|open| id.is_none_or(|id| open.handle.window_id().as_u64() == id))
        .find_map(|open| open.workspace.upgrade())
        .and_then(|any| any.downcast::<crate::workspace::Workspace>().ok())
        .ok_or_else(|| RpcError::app("no workspace window open"))
}

/// Every op but `frame` answers with the panel's snapshot.
fn milkdrop(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let op = params.get("op").and_then(Value::as_str).unwrap_or("status");
    let workspace = workspace_for(params.get("window").and_then(Value::as_u64), cx)?;
    // A Milkdrop inside a canvas's grid counts. One in a composite's slot
    // doesn't: the dock's walk stops at the composite.
    let panel = workspace
        .read(cx)
        .docks(cx)
        .iter()
        .find_map(|dock| dock.read(cx).panel_named("milkdrop", cx))
        .and_then(|panel| panel.view().downcast::<MilkdropPanel>().ok())
        .ok_or_else(|| RpcError::app("no Milkdrop panel in the front workspace"))?;
    match op {
        "status" => {}
        "load" => {
            let path = params
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| RpcError::invalid_params("load takes {\"path\": \"..\"}"))?;
            let path = PathBuf::from(path);
            if !path.is_file() {
                return Err(RpcError::app(format!(
                    "no preset file at {}",
                    path.display()
                )));
            }
            panel.update(cx, |panel, cx| panel.load_preset(path, cx));
        }
        "lock" => {
            let on = params
                .get("on")
                .and_then(Value::as_bool)
                .ok_or_else(|| RpcError::invalid_params("lock takes {\"on\": true|false}"))?;
            panel.update(cx, |panel, cx| panel.set_locked(on, cx));
        }
        "rescan" => panel.update(cx, |panel, cx| panel.rescan_presets(cx)),
        "next" => panel.read(cx).next_preset(),
        "prev" => panel.read(cx).previous_preset(),
        "frame" => {
            let frame = panel
                .read(cx)
                .latest_frame()
                .ok_or_else(|| RpcError::app("no frame rendered yet"))?;
            let png = rox_milkdrop::thumbs::encode_png(&frame).map_err(RpcError::app)?;
            use base64::Engine as _;
            return Ok(json!({
                "width": frame.width,
                "height": frame.height,
                "seq": frame.seq,
                "mime": "image/png",
                "data_base64": base64::engine::general_purpose::STANDARD.encode(png),
            }));
        }
        other => {
            return Err(RpcError::invalid_params(format!(
                "unknown op {other:?}: status, load, lock, rescan, next, prev, or frame"
            )));
        }
    }
    let snapshot = panel.update(cx, |panel, _| panel.snapshot());
    serde_json::to_value(snapshot).map_err(RpcError::app)
}

/// Every transport verb replies with this.
fn status(state: &AppState, cx: &App) -> Value {
    let player = state.player.read(cx);
    let now = player.now_playing();
    let track = now.as_ref().map(|now| playing_row(state, &now.key, cx));
    json!({
        "playing": player.is_playing(),
        "active": player.is_active(),
        // Tells a null `duration_secs` still resolving from one that never will.
        "live": now.as_ref().is_some_and(|n| n.live),
        "position_secs": now.as_ref().map(|n| n.position_secs),
        "duration_secs": now.as_ref().and_then(|n| n.duration_secs),
        "volume": player.volume(),
        "muted": player.muted(),
        "queue_rev": player.queue_rev(),
        "ab": ab_json(player.ab_state()),
        // On a station `position_secs` counts the listen; this says where in the tape.
        "shift": now.as_ref().and_then(|now| now.shift).map(shift_json),
        "track": track,
    })
}

/// `timeshifted` is the seek strip's exact compare: the engine snaps to zero
/// at the edge, so rounding here would add a second, flickering boundary.
fn shift_json(shift: Shift) -> Value {
    json!({
        "behind_secs": shift.behind_secs,
        "window_secs": shift.window_secs,
        "cap_secs": shift.cap_secs,
        "timeshifted": shift.behind_secs > 0.0,
    })
}

/// Seconds are track-relative, on the `position_secs` clock.
fn ab_json(ab: AbState) -> Value {
    match ab {
        AbState::Off => Value::Null,
        AbState::ASet(a) => json!({ "a": a }),
        AbState::Looping(a, b) => json!({ "a": a, "b": b }),
    }
}

fn now_playing(state: &AppState, cx: &App) -> Value {
    let player = state.player.read(cx);
    let Some(now) = player.now_playing() else {
        return Value::Null;
    };
    let mut track = playing_row(state, &now.key, cx);
    // Playback-scoped keys stay out of the shared row.
    track["position_secs"] = json!(now.position_secs);
    track["duration_secs"] = json!(now.duration_secs);
    track["live"] = json!(now.live);
    track["shift"] = now.shift.map(shift_json).unwrap_or(Value::Null);
    track
}

/// The playing track's row: one keyed read through the catalog, then the
/// station's announced song over it, so a station reports what's on.
fn playing_row(state: &AppState, key: &TrackKey, cx: &App) -> Value {
    let row = state.library.read(cx).stored_row(key);
    let mut track = super::ipc_track::row_json(key, row.as_ref());
    if let Some(title) = state.player.read(cx).live_title() {
        super::ipc_track::overlay_live(&mut track, &title);
    }
    track
}

/// Parsed apart from the library lookup so it tests without an app.
#[derive(Debug, PartialEq)]
enum AddTarget {
    /// A [`TrackKey::to_fragment`] key, as `library.search` returns it.
    Row(TrackKey),
    /// A bare stream URL, a station row's own identity.
    Station(TrackKey),
    Subsong(TrackKey),
    Path(PathBuf),
}

/// A real file whose name holds `|` or ends in `#2` beats the fragment reading.
fn add_target(s: &str, is_file: impl Fn(&str) -> bool) -> AddTarget {
    let key = TrackKey::from_fragment(s, &is_file);

    if !key.is_local() {
        return AddTarget::Row(key);
    }

    // Only after the disk check: the callback knows what's really on this machine.
    if (s.starts_with("http://") || s.starts_with("https://")) && !is_file(s) {
        return AddTarget::Station(TrackKey {
            source: rox_library::cue::source_id(rox_library::stations::SOURCE),
            path: PathBuf::from(s),
            sub: 0,
        });
    }

    match key.sub > 0 {
        true => AddTarget::Subsong(key),
        false => AddTarget::Path(PathBuf::from(s)),
    }
}

/// The track a `key` param names, read the way `queue.add` reads one. A
/// folder or a missing file still comes back as a local key, which the
/// caller's library lookup refuses.
pub(super) fn key_for(s: &str) -> TrackKey {
    match add_target(s, |p| std::path::Path::new(p).is_file()) {
        AddTarget::Row(key) | AddTarget::Station(key) | AddTarget::Subsong(key) => key,
        AddTarget::Path(path) => TrackKey::from(path),
    }
}

/// `mode`: "end" (default), "next", or "now". Paths filter to audio and
/// folders walk; `path#N` is a cue track; `source|path` fragments and bare
/// stream URLs name library rows and are refused when no such row exists,
/// since nothing here can fetch a stream or a server's catalog.
fn queue_add(state: &AppState, params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let paths = params
        .get("paths")
        .and_then(Value::as_array)
        .ok_or_else(|| RpcError::invalid_params("add takes {\"paths\": [..], \"mode\"?}"))?;
    let mut keys = Vec::new();
    {
        let library = state.library.read(cx);
        for path in paths {
            let Some(s) = path.as_str() else {
                return Err(RpcError::invalid_params("paths are strings"));
            };

            match add_target(s, |p| std::path::Path::new(p).is_file()) {
                AddTarget::Row(key) => {
                    if library.id_for_key(&key).is_none() {
                        return Err(RpcError::app(format!(
                            "nothing in the library under {s}; \
                             see the key field of library.search"
                        )));
                    }
                    keys.push(key);
                }

                AddTarget::Station(key) => {
                    if library.id_for_key(&key).is_none() {
                        return Err(RpcError::app(format!(
                            "no station in the library at {s}; \
                             add it on Settings > Sources first"
                        )));
                    }
                    keys.push(key);
                }

                // The engine resolves the span off the library at insert.
                AddTarget::Subsong(key) => keys.push(key),

                AddTarget::Path(path) => keys.extend(
                    rox_library::open_files::resolve_audio_paths([path])
                        .into_iter()
                        .map(TrackKey::from),
                ),
            }
        }
    }
    if keys.is_empty() {
        return Err(RpcError::app("no playable files in the batch"));
    }
    let queued = keys.len();
    let mode = params.get("mode").and_then(Value::as_str).unwrap_or("end");
    state.player.update(cx, |player, cx| {
        match mode {
            "end" => player.enqueue(keys, cx),
            "next" => player.play_next(keys, cx),
            "now" => player.play_now(keys, cx),
            other => {
                return Err(RpcError::invalid_params(format!(
                    "unknown mode {other:?}: end, next, or now"
                )));
            }
        }
        Ok(())
    })?;
    Ok(json!({ "queued": queued }))
}

fn id_list(params: &Value) -> Result<Vec<u64>, RpcError> {
    if let Some(id) = params.get("id").and_then(Value::as_u64) {
        return Ok(vec![id]);
    }
    params
        .get("ids")
        .and_then(Value::as_array)
        .map(|ids| ids.iter().filter_map(Value::as_u64).collect())
        .filter(|ids: &Vec<u64>| !ids.is_empty())
        .ok_or_else(|| RpcError::invalid_params("remove takes {\"ids\": [..]}"))
}

/// The panels' scan widened to stations, whose hits come after the tracks.
/// The scan and the row reads both run on the background executor.
fn search(state: &AppState, request: Request, cx: &mut App) {
    let (_, params, responder) = request.into_parts();
    let Some(query) = params.get("query").and_then(Value::as_str) else {
        responder.respond(Err(RpcError::invalid_params(
            "search takes {\"query\": \"..\", \"limit\"?}",
        )));
        return;
    };
    let Some(projection) = state.library.read(cx).projection().cloned() else {
        responder.respond(Err(RpcError::app("no library loaded")));
        return;
    };
    let query = query.to_owned();
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .map(|l| l as usize)
        .unwrap_or(SEARCH_LIMIT_DEFAULT)
        .min(SEARCH_LIMIT_MAX);
    let db_path = state.library.read(cx).db_path();
    cx.background_executor()
        .spawn(async move {
            let scanned = projection.search_all(&query);
            let total = scanned.len();
            let ids: Vec<i64> = scanned
                .into_iter()
                .take(limit)
                .map(|row| projection.db_id[row as usize])
                .collect();
            let result = super::ipc_track::search_rows(&db_path, &ids)
                .map(|tracks| json!({ "total": total, "tracks": tracks }));
            responder.respond(result);
        })
        .detach();
}

fn artwork(request: Request, cx: &mut App) {
    use base64::Engine as _;

    let (_, params, responder) = request.into_parts();
    let Some(path) = params.get("path").and_then(Value::as_str) else {
        responder.respond(Err(RpcError::invalid_params(
            "artwork takes {\"path\": \"..\"}",
        )));
        return;
    };
    let path = PathBuf::from(path);
    cx.background_executor()
        .spawn(async move {
            match rox_library::art::cover_art(&path) {
                Some((bytes, mime)) => responder.respond(Ok(json!({
                    "mime": mime,
                    "data_base64": base64::engine::general_purpose::STANDARD.encode(bytes),
                }))),
                None => responder.respond(Err(RpcError::app("no artwork for that path"))),
            }
        })
        .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    use rox_core::settings::{LocalModel, Settings};

    fn key_paths(value: &Value, prefix: &str, out: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    let path = if prefix.is_empty() {
                        key.clone()
                    } else {
                        format!("{prefix}.{key}")
                    };
                    out.push(path.clone());
                    key_paths(child, &path, out);
                }
            }

            Value::Array(items) => {
                for item in items {
                    key_paths(item, prefix, out);
                }
            }

            _ => {}
        }
    }

    fn named_like_a_secret(path: &str) -> bool {
        let leaf = path.rsplit('.').next().unwrap_or(path).to_ascii_lowercase();

        [
            "pass",
            "token",
            "secret",
            "session",
            "credential",
            "cookie",
            "auth",
        ]
        .iter()
        .any(|word| leaf.contains(word))
            || leaf.ends_with("key")
            || matches!(leaf.as_str(), "user" | "username" | "login")
    }

    /// Fields that only serialize when set are filled, so their names show.
    fn full_dump() -> Value {
        let mut settings = Settings::default();
        settings.language = Some("de".into());
        settings.acoustic_local_model = Some(LocalModel {
            path: PathBuf::from("/m/model.onnx"),
            id: "local".into(),
            bytes: 1,
            mtime: 1,
        });
        settings
            .keymap
            .insert("toggle_playback".into(), vec!["space".into()]);

        serde_json::to_value(&settings).unwrap()
    }

    #[test]
    fn every_secret_in_the_settings_dump_is_redacted() {
        let mut paths = Vec::new();
        key_paths(&full_dump(), "", &mut paths);

        for path in paths.iter().filter(|path| named_like_a_secret(path)) {
            assert!(
                REDACTED.contains(&path.as_str()),
                "{path} looks like a secret and debug.settings would print it"
            );
        }

        for path in REDACTED {
            assert!(
                paths.iter().any(|known| known == path),
                "{path} is redacted but no longer in the dump"
            );
        }
    }

    #[test]
    fn a_set_secret_reads_as_the_marker_and_an_unset_one_stays_empty() {
        let mut settings = Settings::default();
        settings.broadcast.password = "hunter2".into();
        settings.broadcast.user = String::new();

        let mut dump = serde_json::to_value(&settings).unwrap();
        redact(&mut dump);

        assert_eq!(dump["broadcast"]["password"], REDACTION);
        assert_eq!(dump["broadcast"]["user"], "");
        assert_eq!(dump["broadcast"]["port"], settings.broadcast.port);
    }

    fn on_disk(paths: &'static [&'static str]) -> impl Fn(&str) -> bool {
        move |p| paths.contains(&p)
    }

    #[test]
    fn a_local_argument_reads_the_way_it_always_did() {
        let disk = on_disk(&["/m/album.flac", "/m/odd#2"]);
        assert_eq!(
            add_target("/m/album.flac", &disk),
            AddTarget::Path(PathBuf::from("/m/album.flac"))
        );
        assert_eq!(
            add_target("/m/album.flac#3", &disk),
            AddTarget::Subsong(TrackKey {
                source: rox_library::cue::local(),
                path: PathBuf::from("/m/album.flac"),
                sub: 3,
            })
        );
        assert_eq!(
            add_target("/m/odd#2", &disk),
            AddTarget::Path(PathBuf::from("/m/odd#2"))
        );
        assert_eq!(
            add_target("/m/gone.flac", &disk),
            AddTarget::Path(PathBuf::from("/m/gone.flac"))
        );
    }

    #[test]
    fn a_stream_url_names_a_station() {
        let disk = on_disk(&[]);
        let expect = |url: &str| {
            AddTarget::Station(TrackKey {
                source: rox_library::cue::source_id(rox_library::stations::SOURCE),
                path: PathBuf::from(url),
                sub: 0,
            })
        };
        assert_eq!(
            add_target("http://127.0.0.1:8767/stream", &disk),
            expect("http://127.0.0.1:8767/stream")
        );
        assert_eq!(
            add_target("https://stream.example/live.mp3", &disk),
            expect("https://stream.example/live.mp3")
        );
        assert_eq!(
            add_target("file:///m/album.flac", &disk),
            AddTarget::Path(PathBuf::from("file:///m/album.flac"))
        );
    }

    #[test]
    fn a_source_fragment_names_the_row_it_came_from() {
        let disk = on_disk(&[]);
        for key in [
            TrackKey {
                source: rox_library::cue::source_id("subsonic:9f2c"),
                path: PathBuf::from("tr-1801"),
                sub: 0,
            },
            TrackKey {
                source: rox_library::cue::source_id(rox_library::stations::SOURCE),
                path: PathBuf::from("http://127.0.0.1:8767/stream"),
                sub: 0,
            },
        ] {
            assert_eq!(
                add_target(&key.to_fragment(), &disk),
                AddTarget::Row(key.clone()),
                "{}",
                key.to_fragment()
            );
        }
    }

    #[test]
    fn a_pipe_in_a_filename_is_not_a_source_prefix() {
        let disk = on_disk(&["/m/a|b.flac"]);
        assert_eq!(
            add_target("/m/a|b.flac", &disk),
            AddTarget::Path(PathBuf::from("/m/a|b.flac"))
        );
    }

    #[test]
    fn the_shift_block_reports_the_tape_and_the_edge() {
        let tape = |behind| Shift {
            behind_secs: behind,
            window_secs: 240.0,
            cap_secs: 600.0,
            bytes_per_sec: 16_000.0,
            song_secs: None,
            song_len_secs: None,
        };

        let live = shift_json(tape(0.0));
        assert_eq!(live["window_secs"], json!(240.0));
        assert_eq!(live["cap_secs"], json!(600.0));
        assert_eq!(live["timeshifted"], json!(false));

        let back = shift_json(tape(45.5));
        assert_eq!(back["behind_secs"], json!(45.5));
        assert_eq!(back["timeshifted"], json!(true));
    }
}
