use std::path::PathBuf;

use gpui::{App, Entity};
use serde_json::{Value, json};

use rox_ipc::{Request, Responder, RpcError};
use rox_library::cue::TrackKey;
use rox_panel_api::panel::AppState;
use rox_playback::Shift;
use rox_playback::pace::{PITCH_MAX, PITCH_MIN, SPEED_MAX, SPEED_MIN};
use rox_plugins::Kind;
use rox_services::player::AbState;

const SEARCH_LIMIT_DEFAULT: usize = 50;
const SEARCH_LIMIT_MAX: usize = 500;

static LISTENING_AT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Where this rox serves its control socket, which isn't the runtime folder when that was
/// unusable.
pub fn listening_at() -> PathBuf {
    LISTENING_AT
        .get()
        .cloned()
        .unwrap_or_else(|| rox_ipc::socket_path(&rox_core::settings::data_dir()))
}

pub fn serve(state: &AppState, cx: &mut App) {
    let paths = rox_ipc::socket_paths(&rox_core::settings::data_dir());
    let server = match rox_ipc::Server::bind_first(&paths) {
        Ok(server) => server,
        Err(err) => {
            log::warn!("control socket: not serving: {err}");
            return;
        }
    };
    let path = server.path().to_path_buf();
    log::info!("control socket: listening at {}", path.display());
    let _ = LISTENING_AT.set(path);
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
    speed: f32,
    keep_pitch: bool,
    pitch: f32,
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
            speed: player.speed(),
            keep_pitch: player.keep_pitch(),
            pitch: player.pitch(),
            queue_rev: player.queue_rev(),
            track: player.now_playing().map(|now| now.key),
            ab: player.ab_state(),
        }
    }
}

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
            || now.speed != seen.speed
            || now.keep_pitch != seen.keep_pitch
            || now.pitch != seen.pitch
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

/// Methods that read the library's file, refused while its open is in flight: before then the
/// file may be mid-upgrade or still locked by another program.
const READS_LIBRARY: [&str; 8] = [
    "library.search",
    "library.track",
    "library.look_up_lyrics",
    "library.history",
    "library.folders",
    "queue.list",
    "tasks.start",
    "stats.export",
];

const STILL_OPENING: &str = "the library is still opening; try again in a moment";

fn opening_refusal(method: &str, opening: bool) -> Option<RpcError> {
    (opening && READS_LIBRARY.contains(&method)).then(|| RpcError::app(STILL_OPENING))
}

fn dispatch(state: &AppState, request: Request, cx: &mut App) {
    let opening = state.library.read(cx).opening();
    if let Some(refused) = opening_refusal(&request.method, opening) {
        request.respond(Err(refused));
        return;
    }

    match request.method.as_str() {
        "library.search" => return search(state, request, cx),
        "library.artwork" => return artwork(request, cx),
        "library.track" => return super::ipc_track::track(state, request, cx),
        "library.look_up_lyrics" => return super::ipc_lyrics::look_up(state, request, cx),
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
        "stats.export" => return super::ipc_documents::export_listens(state, request, cx),
        "assets.import" => return super::ipc_documents::import_asset(request, cx),
        "plugins.pack" => return super::ipc_documents::pack_package(request, Kind::Plugin, cx),
        "renderers.pack" => {
            return super::ipc_documents::pack_package(request, Kind::Renderer, cx);
        }
        "tasks.status" => return tasks_status(state, request, cx),
        "tasks.start" => return tasks_start(state, request, cx),
        "debug.frames" => return super::frames::request(request, cx),

        #[cfg(debug_assertions)]
        "debug.addons" => return super::ipc_addons::request(request, cx),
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
            state.player.update(cx, |player, cx| player.prev(cx));
            Ok(status(state, cx))
        }
        "transport.stop" => {
            state.player.update(cx, |player, cx| player.stop(cx));
            Ok(status(state, cx))
        }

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
                .ok_or_else(|| {
                    let ceiling = rox_core::settings::volume_ceiling();
                    RpcError::invalid_params(format!(
                        "set_volume takes {{\"volume\": 0..{ceiling}}}"
                    ))
                })?;
            state
                .player
                .update(cx, |player, cx| player.set_volume(volume as f32, cx));
            Ok(status(state, cx))
        }

        "transport.set_speed" => {
            let speed = params.get("speed").and_then(Value::as_f64).ok_or_else(|| {
                RpcError::invalid_params(format!(
                    "set_speed takes {{\"speed\": {SPEED_MIN}..{SPEED_MAX}}}"
                ))
            })?;
            state
                .player
                .update(cx, |player, cx| player.set_speed(speed as f32, cx));
            Ok(status(state, cx))
        }

        "transport.set_pitch" => {
            let semitones = params.get("pitch").and_then(Value::as_f64).ok_or_else(|| {
                RpcError::invalid_params(format!(
                    "set_pitch takes {{\"pitch\": {PITCH_MIN}..{PITCH_MAX}}}, in semitones"
                ))
            })?;
            state
                .player
                .update(cx, |player, cx| player.set_pitch(semitones as f32, cx));
            Ok(status(state, cx))
        }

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
        "tasks.stop" => tasks_stop(params, cx),
        "plugins.list" => Ok(super::ipc_plugins::list()),

        "ai.status" => {
            let settings = rox_core::settings::Settings::load();
            Ok(json!({
                "enabled": settings.ai_enabled,
                "mcp": settings.mcp_enabled,
                "plugins": settings.mcp_plugins,
            }))
        }
        "ctl.status" => Ok(json!({
            "enabled": rox_core::settings::Settings::load().ctl_enabled,
        })),
        "debug.settings" => {
            let mut dump = serde_json::to_value(rox_core::settings::Settings::load())
                .map_err(RpcError::app)?;
            redact(&mut dump);
            Ok(dump)
        }

        "debug.thumbs" => {
            serde_json::to_value(state.thumbs.read(cx).stats()).map_err(RpcError::app)
        }
        "debug.panels" => panel_tree(cx),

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
        other => match super::drive::handler(other) {
            Some(handler) => handler(state, params, cx),
            None => Err(RpcError::method_not_found(other)),
        },
    }
}

/// A dump lands in harness transcripts, so every secret settings field goes here.
const REDACTED: &[&str] = &["broadcast.user", "broadcast.password"];

const REDACTION: &str = "<redacted>";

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

fn add_folder(state: &AppState, params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    // Trust boundary: the scan reads whatever this names.
    let folder = super::ipc_documents::dir_param(params, "path")?;
    let library = state.library.read(cx);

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

fn remove_folder(state: &AppState, params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let folder = super::ipc_documents::path_param(params)?;
    let library = state.library.read(cx);
    // A folder can go during a scan, and not during any other job.
    if let Some(busy) = library.busy()
        && !library.scanning()
    {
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
        Some(
            pass @ ("acoustic" | "replaygain" | "tempo" | "sortnames" | "romanize" | "recordings"
            | "lyrics"),
        ) => Ok(pass),
        _ => Err(RpcError::invalid_params(
            "takes {\"pass\": \"acoustic\" | \"replaygain\" | \"tempo\" | \"sortnames\" \
             | \"romanize\" | \"recordings\" | \"lyrics\"}",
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

    // A running pass counts what it took on under `total`, which stands over the library's.
    if let (Some(out), Value::Object(extra)) = (out.as_object_mut(), extra) {
        for (key, value) in extra {
            out.entry(key).or_insert(value);
        }
    }
    out
}

/// The counts are the Tasks window's read, about 100 ms on 50,000 tracks, so they run on the
/// background executor and the reply waits for them. The progress of running passes is read
/// here first.
fn tasks_status(state: &AppState, request: Request, cx: &mut App) {
    let (_, _, responder) = request.into_parts();
    let settings = rox_core::settings::Settings::load();
    let (analysis_on, tempo_on) = (settings.acoustic_analysis, settings.tempo_analysis);
    let model = rox_services::acoustic::acoustic_source().id().to_string();
    let library = state.library.read(cx);
    let projection = library.projection().cloned();
    let recordings_blocked = crate::recordings_job::unavailable(library);

    let acoustic = crate::embeddings::progress(cx).map(|p| {
        json!({
            "done": p.done(), "total": p.total(), "failed": p.failed(),
            "current": p.current(), "stopping": p.stopping(), "eta_secs": p.eta_secs(),
        })
    });
    let replaygain = crate::replaygain_job::progress(cx).map(|p| {
        json!({
            "done": p.done(), "total": p.total(), "failed": p.failed(),
            "current": p.current(), "stopping": p.stopping(), "eta_secs": p.eta_secs(),
        })
    });
    let tempo = crate::tempo_job::progress(cx).map(|p| {
        json!({
            "done": p.done(), "total": p.total(), "failed": p.failed(),
            "current": p.current(), "stopping": p.stopping(), "eta_secs": p.eta_secs(),
        })
    });
    let sortnames = crate::sortnames_job::progress(cx).map(|p| {
        json!({
            "done": p.done(), "total": p.total(), "failed": p.failed(),
            "current": p.current(), "stopping": p.stopping(), "eta_secs": p.eta_secs(),
        })
    });
    let romanizing = crate::romanize_job::progress(cx).map(|p| {
        json!({
            "done": p.done(), "total": p.total(), "failed": p.failed(),
            "current": p.current(), "stopping": p.stopping(), "eta_secs": p.eta_secs(),
        })
    });
    let recordings = crate::recordings_job::progress(cx).map(|p| {
        json!({
            "done": p.done(), "total": p.total(), "failed": p.failed(),
            "found": p.found(), "current": p.current(), "stopping": p.stopping(),
            "eta_secs": p.eta_secs(),
        })
    });
    let lyrics = crate::lyrics_job::progress(cx).map(|p| {
        json!({
            "done": p.done(), "total": p.total(), "failed": p.failed(),
            "found": p.found(), "current": p.current(), "stopping": p.stopping(),
            "eta_secs": p.eta_secs(),
        })
    });
    let lyrics_failure = crate::lyrics_job::last_failure(cx).map(|why| why.to_string());
    let lyrics_providers = rox_services::enrichment::lyrics_providers();
    let dictionary = crate::romanize_job::dictionary_installed();
    let plugin_jobs = super::ipc_plugins::jobs();

    // None while the library opens. The counts read as zero then.
    let asked = lyrics_providers.clone();
    let counts = rox_services::library_io::read(&state.library, cx, move |conn| {
        crate::tasks_window::count_tasks(conn, &model, projection.as_deref(), &asked)
    });

    cx.background_executor()
        .spawn(async move {
            let counts = match counts {
                Some(read) => read.await.unwrap_or_else(|e| {
                    log::warn!("ipc: task coverage unreadable, counting none: {e}");
                    Default::default()
                }),
                None => Default::default(),
            };
            let crate::tasks_window::TaskCounts {
                coverage:
                    rox_services::catalog::Coverage {
                        acoustic: covered,
                        gain,
                        bpm,
                        recordings: unidentified,
                    },
                sort,
                romanize,
                lyrics: sheets,
            } = counts;

            responder.respond(Ok(json!({
                "acoustic": pass_json(
                    analysis_on,
                    covered.missing() as u64,
                    json!({}),
                    acoustic,
                ),
                "replaygain": pass_json(true, gain.missing, json!({}), replaygain),
                "tempo": pass_json(
                    tempo_on,
                    bpm.missing,
                    json!({ "refused": bpm.refused }),
                    tempo,
                ),
                "sortnames": pass_json(
                    true,
                    sort.missing,
                    json!({ "unit": "artists", "non_latin": sort.non_latin, "total": sort.total }),
                    sortnames,
                ),
                "romanize": pass_json(
                    true,
                    romanize.missing,
                    json!({
                        "unit": "values",
                        "total": romanize.total,
                        "kanji": romanize.kanji,
                        "dictionary_installed": dictionary,
                        "skipped": if dictionary { 0 } else { romanize.kanji },
                    }),
                    romanizing,
                ),
                "recordings": pass_json(
                    recordings_blocked.is_none(),
                    unidentified.unwrap_or(0),
                    json!({
                        "unit": "files",
                        "blocked": recordings_blocked.map(|why| why.reason()),
                    }),
                    recordings,
                ),
                "lyrics": pass_json(
                    !lyrics_providers.is_empty(),
                    sheets.missing,
                    json!({
                        "total": sheets.total,
                        "no_match": sheets.no_match,
                        "blocked": lyrics_providers.is_empty().then_some(NO_LYRICS_PROVIDER),
                        "last_failure": lyrics_failure,
                    }),
                    lyrics,
                ),
                "plugin_jobs": plugin_jobs,
            })));
        })
        .detach();
}

/// Every pass but Sort Names counts its backlog off the UI thread and answers once the count
/// lands: about 70 ms for Romanize's walk and 18 ms for the acoustic count in a debug build on
/// 50,000 tracks. Sort Names walks the distinct artists, a few ms, and answers here.
fn tasks_start(state: &AppState, request: Request, cx: &mut App) {
    let (_, params, responder) = request.into_parts();
    let pass = match pass_param(&params) {
        Ok(pass) => pass,
        Err(e) => return responder.respond(Err(e)),
    };
    if let Some(running) = already_running(pass, cx) {
        return responder.respond(Err(running));
    }

    match pass {
        "sortnames" => responder.respond(Ok(start_sortnames(state, cx))),
        "romanize" => start_romanize(state, responder, cx),
        _ => {
            let settings = rox_core::settings::Settings::load();
            match plan_start(pass, &params, &settings, state.library.read(cx)) {
                Ok(plan) => start_counted_pass(state, plan, responder, cx),
                Err(e) => responder.respond(Err(e)),
            }
        }
    }
}

pub(super) const NO_LYRICS_PROVIDER: &str =
    "no lyrics provider is switched on; turn on LRCLIB on Settings > Providers first";

fn running_message(pass: &str) -> &'static str {
    match pass {
        "acoustic" => "the acoustic pass is already running",
        "replaygain" => "the ReplayGain pass is already running",
        "sortnames" => "the sort-name pass is already running",
        "recordings" => "the recording lookup is already running",
        "lyrics" => "the lyrics lookup is already running",
        "romanize" => "the romanization pass is already running",
        _ => "the tempo pass is already running",
    }
}

fn already_running(pass: &str, cx: &App) -> Option<RpcError> {
    let running = match pass {
        "acoustic" => crate::embeddings::progress(cx).is_some(),
        "replaygain" => crate::replaygain_job::progress(cx).is_some(),
        "sortnames" => crate::sortnames_job::progress(cx).is_some(),
        "recordings" => crate::recordings_job::progress(cx).is_some(),
        "romanize" => crate::romanize_job::progress(cx).is_some(),
        "lyrics" => crate::lyrics_job::progress(cx).is_some(),
        _ => crate::tempo_job::progress(cx).is_some(),
    };
    running.then(|| RpcError::app(running_message(pass)))
}

/// Answers once `count` lands, checking again that the pass isn't running: another start can
/// land while this one counts.
fn start_counted<C: 'static>(
    pass: &'static str,
    count: gpui::Task<C>,
    start: impl FnOnce(C, &mut App) -> Value + 'static,
    responder: Responder,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let counted = count.await;
        let result = cx.update(|cx| match already_running(pass, cx) {
            Some(running) => Err(running),
            None => Ok(start(counted, cx)),
        });
        responder.respond(result.unwrap_or_else(|_| Err(RpcError::app("rox is shutting down"))));
    })
    .detach();
}

/// What a database-counting pass answers with besides its backlog.
struct StartPlan {
    name: &'static str,
    pass: crate::pass_prompt::Pass,
    workers: usize,
    pace: f32,
    detail: Value,
}

/// The checks and reply detail for acoustic, ReplayGain, tempo, recordings and lyrics, read before the
/// count. Any other name is tempo, as `pass_param` leaves nothing else.
fn plan_start(
    pass: &str,
    params: &Value,
    settings: &rox_core::settings::Settings,
    library: &rox_services::catalog::Library,
) -> Result<StartPlan, RpcError> {
    use crate::pass_prompt::Pass;

    match pass {
        "acoustic" => {
            if !settings.acoustic_analysis {
                return Err(RpcError::app(
                    "acoustic analysis is switched off; turn on \"Describe How Tracks \
                     Sound\" on Settings > Library first",
                ));
            }
            let source = rox_services::acoustic::acoustic_source();
            let pace = settings
                .session
                .acoustic_pace
                .get(source.id())
                .copied()
                .unwrap_or_default();
            Ok(StartPlan {
                name: "acoustic",
                pass: Pass::Acoustic,
                workers: settings.acoustic_workers.max(1),
                pace,
                detail: json!({ "model": source.label(), "save": settings.acoustic_save }),
            })
        }

        "replaygain" => Ok(StartPlan {
            name: "replaygain",
            pass: Pass::ReplayGain,
            workers: settings.replaygain_workers.max(1),
            pace: settings.session.replaygain_pace,
            detail: json!({ "save": settings.replay_gain.save }),
        }),

        "recordings" => {
            if let Some(why) = crate::recordings_job::unavailable(library) {
                return Err(RpcError::app(why.reason()));
            }
            Ok(StartPlan {
                name: "recordings",
                pass: Pass::Recordings,
                workers: 1,
                pace: crate::recordings_job::PACE,
                detail: json!({ "unit": "files" }),
            })
        }

        "lyrics" => {
            if !rox_services::enrichment::lyrics_available() {
                return Err(RpcError::app(NO_LYRICS_PROVIDER));
            }
            Ok(StartPlan {
                name: "lyrics",
                pass: Pass::Lyrics,
                workers: 1,
                pace: crate::lyrics_job::PACE,
                detail: json!({ "save": settings.accounts.providers.lyrics_save }),
            })
        }

        _ => {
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
            Ok(StartPlan {
                name: "tempo",
                pass: Pass::Tempo { retry_refused },
                workers: settings.tempo_workers.max(1),
                pace: settings.session.tempo_pace,
                detail: json!({ "retry_refused": retry_refused }),
            })
        }
    }
}

fn start_counted_pass(state: &AppState, plan: StartPlan, responder: Responder, cx: &mut App) {
    use crate::pass_prompt::Pass;

    let library = state.library.clone();

    // A failed count answers as no backlog and the pass still starts, which is how Library's own
    // counts read a failure. None is the library opening, which the dispatch refuses first.
    let read = crate::pass_prompt::count_backlog(&library, plan.pass, cx);
    let count = cx.background_executor().spawn(async move {
        match read {
            Some(read) => read.await.unwrap_or_else(|e| {
                log::warn!("ipc: counting the backlog failed, answering none: {e}");
                0
            }),
            None => 0,
        }
    });

    let name = plan.name;
    start_counted(
        name,
        count,
        move |missing, cx| {
            match plan.pass {
                Pass::Acoustic => crate::embeddings::start(library, cx),
                Pass::ReplayGain => crate::replaygain_job::start(library, cx),
                Pass::Tempo { retry_refused } => {
                    crate::tempo_job::start(library, retry_refused, cx)
                }
                Pass::Lyrics => crate::lyrics_job::start(library, cx),
                _ => crate::recordings_job::start(library, cx),
            }
            started_reply(missing, plan.workers, plan.pace, plan.detail)
        },
        responder,
        cx,
    );
}

fn start_romanize(state: &AppState, responder: Responder, cx: &mut App) {
    let pace = rox_core::settings::Settings::load().session.romanize_pace;
    let library = state.library.clone();
    let (projection, db_path) = {
        let library = library.read(cx);
        (library.projection().cloned(), library.db_path())
    };
    let counted = cx.background_executor().spawn(async move {
        crate::romanize_job::coverage(projection.as_deref(), &crate::romanize_job::stale(&db_path))
    });

    start_counted(
        "romanize",
        counted,
        move |coverage, cx| {
            let skipped = if crate::romanize_job::dictionary_installed() {
                0
            } else {
                coverage.kanji
            };
            crate::romanize_job::start(library, cx);
            started_reply(
                coverage.missing,
                1,
                pace,
                json!({ "unit": "values", "kanji": coverage.kanji, "skipped": skipped }),
            )
        },
        responder,
        cx,
    );
}

fn start_sortnames(state: &AppState, cx: &mut App) -> Value {
    let library = state.library.clone();
    let scope = crate::sortnames_job::Scope::NonLatin;
    let missing =
        crate::sortnames_job::coverage(library.read(cx).projection().map(|p| p.as_ref())).non_latin;
    crate::sortnames_job::start(library, scope, cx);
    started_reply(
        missing,
        1,
        crate::sortnames_job::PACE,
        json!({ "scope": "non-latin", "unit": "artists" }),
    )
}

fn started_reply(missing: u64, workers: usize, pace: f32, detail: Value) -> Value {
    let mut reply = json!({
        "started": true,
        "missing": missing,
        "workers": workers,
        "estimate": rox_core::pace::estimate(pace, missing, workers),
    });
    if let (Value::Object(reply), Value::Object(detail)) = (&mut reply, detail) {
        reply.extend(detail);
    }
    reply
}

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
        "recordings" => crate::recordings_job::progress(cx).is_some(),
        "lyrics" => crate::lyrics_job::progress(cx).is_some(),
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
        "recordings" => crate::recordings_job::stop(cx),
        "lyrics" => crate::lyrics_job::stop(cx),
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

fn status(state: &AppState, cx: &App) -> Value {
    let player = state.player.read(cx);
    let now = player.now_playing();
    let track = now.as_ref().map(|now| playing_row(state, &now.key, cx));
    json!({
        "playing": player.is_playing(),
        "active": player.is_active(),
        "live": now.as_ref().is_some_and(|n| n.live),
        "position_secs": now.as_ref().map(|n| n.position_secs),
        "duration_secs": now.as_ref().and_then(|n| n.duration_secs),
        "volume": player.volume(),
        "muted": player.muted(),
        "speed": player.speed(),
        "keep_pitch": player.keep_pitch(),
        "pitch": player.pitch(),
        "stop_after": player.stop_after(),
        "queue_rev": player.queue_rev(),
        "ab": ab_json(player.ab_state()),
        "shift": now.as_ref().and_then(|now| now.shift).map(shift_json),
        "track": track,
    })
}

fn shift_json(shift: Shift) -> Value {
    json!({
        "behind_secs": shift.behind_secs,
        "window_secs": shift.window_secs,
        "cap_secs": shift.cap_secs,
        "timeshifted": shift.behind_secs > 0.0,
    })
}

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

    track["position_secs"] = json!(now.position_secs);
    track["duration_secs"] = json!(now.duration_secs);
    track["live"] = json!(now.live);
    track["shift"] = now.shift.map(shift_json).unwrap_or(Value::Null);
    track
}

fn playing_row(state: &AppState, key: &TrackKey, cx: &App) -> Value {
    let row = state.library.read(cx).stored_row(key);
    let mut track = super::ipc_track::row_json(key, row.as_ref());
    if let Some(title) = state.player.read(cx).live_title() {
        super::ipc_track::overlay_live(&mut track, &title);
    }
    track
}

#[derive(Debug, PartialEq)]
enum AddTarget {
    Row(TrackKey),
    Station(TrackKey),
    Subsong(TrackKey),
    Path(PathBuf),
}

impl AddTarget {
    /// A file adds while the library opens. A library key has nothing to be found in yet.
    fn needs_library(&self) -> bool {
        matches!(self, AddTarget::Row(_) | AddTarget::Station(_))
    }
}

fn add_target(s: &str, is_file: impl Fn(&str) -> bool) -> AddTarget {
    let key = TrackKey::from_fragment(s, &is_file);

    if !key.is_local() {
        return AddTarget::Row(key);
    }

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

pub(super) fn key_for(s: &str) -> TrackKey {
    match add_target(s, |p| std::path::Path::new(p).is_file()) {
        AddTarget::Row(key) | AddTarget::Station(key) | AddTarget::Subsong(key) => key,
        AddTarget::Path(path) => TrackKey::from(path),
    }
}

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

            let target = add_target(s, |p| std::path::Path::new(p).is_file());

            if target.needs_library() && library.opening() {
                return Err(RpcError::app(STILL_OPENING));
            }

            match target {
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

    // The replies tasks.start gave while it counted on the UI thread, read off a running rox
    // with these settings. The prompt never opens, so nothing loads or writes the settings file.
    #[gpui::test]
    fn the_counted_passes_answer_as_they_did_on_the_ui_thread(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext as _;

        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let conn = rox_library::store::open(&db).unwrap();
        rox_library::store::init_schema(&conn).unwrap();
        let library =
            cx.new(|cx| rox_services::catalog::Library::at(db.clone(), Settings::default(), cx));
        cx.run_until_parked();

        let mut on = Settings::default();
        on.acoustic_analysis = true;
        on.tempo_analysis = true;
        on.acoustic_workers = 4;
        on.replaygain_workers = 4;
        on.tempo_workers = 4;
        let mut off = on.clone();
        off.acoustic_analysis = false;
        off.tempo_analysis = false;

        let cases: [(&str, Value, &Settings, u64, &str); 7] = [
            (
                "acoustic",
                json!({}),
                &on,
                1,
                concat!(
                    r#"{"started":true,"missing":1,"workers":4,"estimate":null,"#,
                    r#""model":"Timbre sketch","save":"database"}"#,
                ),
            ),
            (
                "replaygain",
                json!({}),
                &on,
                50001,
                concat!(
                    r#"{"started":true,"missing":50001,"workers":4,"estimate":null,"#,
                    r#""save":"database"}"#,
                ),
            ),
            (
                "tempo",
                json!({}),
                &on,
                50001,
                concat!(
                    r#"{"started":true,"missing":50001,"workers":4,"estimate":null,"#,
                    r#""retry_refused":false}"#,
                ),
            ),
            (
                "tempo",
                json!({ "retry_refused": true }),
                &on,
                3183,
                concat!(
                    r#"{"started":true,"missing":3183,"workers":4,"estimate":null,"#,
                    r#""retry_refused":true}"#,
                ),
            ),
            (
                "acoustic",
                json!({}),
                &off,
                0,
                "acoustic analysis is switched off; turn on \"Describe How Tracks Sound\" on \
                 Settings > Library first",
            ),
            (
                "tempo",
                json!({}),
                &off,
                0,
                "tempo analysis is switched off; turn on \"Work Out How Fast Tracks Run\" on \
                 Settings > Library first",
            ),
            (
                "recordings",
                json!({}),
                &on,
                0,
                "linking is switched off; turn on \"Link matching recordings\" on Settings > \
                 Library first",
            ),
        ];

        cx.update(|cx| {
            let library = library.read(cx);
            for (pass, params, settings, missing, expected) in cases {
                let answered = match plan_start(pass, &params, settings, library) {
                    Ok(plan) => serde_json::to_string(&started_reply(
                        missing,
                        plan.workers,
                        plan.pace,
                        plan.detail,
                    ))
                    .unwrap(),
                    Err(e) => e.message,
                };
                assert_eq!(answered, expected, "{pass} {params}");
            }
        });

        for (pass, message) in [
            ("acoustic", "the acoustic pass is already running"),
            ("replaygain", "the ReplayGain pass is already running"),
            ("tempo", "the tempo pass is already running"),
            ("recordings", "the recording lookup is already running"),
            ("lyrics", "the lyrics lookup is already running"),
            ("romanize", "the romanization pass is already running"),
            ("sortnames", "the sort-name pass is already running"),
        ] {
            assert_eq!(running_message(pass), message);
        }
    }

    #[test]
    fn a_running_passs_total_isnt_the_librarys() {
        let extra = json!({ "total": 900, "no_match": 4 });
        let running = pass_json(
            true,
            6,
            extra.clone(),
            Some(json!({ "done": 2, "total": 6 })),
        );
        assert_eq!(running["total"], 6);
        assert_eq!(running["no_match"], 4);
        assert_eq!(pass_json(true, 6, extra, None)["total"], 900);
    }

    #[test]
    fn library_reads_wait_out_the_open_and_the_transport_never_does() {
        let refused = opening_refusal("library.search", true).expect("refused while opening");
        assert_eq!(refused.message, STILL_OPENING);

        assert!(opening_refusal("library.search", false).is_none());
        for method in [
            "player.toggle",
            "player.status",
            "queue.add",
            "library.artwork",
        ] {
            assert!(opening_refusal(method, true).is_none(), "{method}");
        }
        for method in READS_LIBRARY {
            assert!(opening_refusal(method, true).is_some(), "{method}");
        }
    }

    #[test]
    fn only_a_library_key_waits_to_be_queued() {
        let file = |p: &str| p == "/music/a.flac";
        assert!(!add_target("/music/a.flac", file).needs_library());
        assert!(add_target("http://127.0.0.1:8767/stream", file).needs_library());
    }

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
        settings
            .global_keys
            .insert("toggle_playback".into(), "ctrl-alt-p".into());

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

    /// Method names as the routers match them, read from source: `dispatch` and `route` here and
    /// the debug table in drive.rs. The flag says whether `#[cfg(debug_assertions)]` gates the arm.
    fn routed_methods() -> std::collections::BTreeMap<String, bool> {
        let ipc = include_str!("ipc.rs");
        let drive = include_str!("drive.rs");
        let mut routed = std::collections::BTreeMap::new();

        for (source, signature) in [
            (ipc, "\nfn dispatch("),
            (ipc, "\nfn route("),
            (drive, "\npub fn handler("),
        ] {
            // A top-level fn ends at the first closing brace in column 0.
            let start = source.find(signature).expect(signature);
            let body = &source[start..];
            let body = &body[..body.find("\n}\n").expect("the fn closes")];

            let mut gated = false;
            for line in body.lines().map(str::trim).filter(|line| !line.is_empty()) {
                if line == "#[cfg(debug_assertions)]" {
                    gated = true;
                    continue;
                }

                if let Some(name) = arm_name(line) {
                    routed.insert(name.to_string(), gated);
                }
                gated = false;
            }
        }

        // The socket server answers this one itself, before a router sees the request.
        routed.insert("subscribe".to_string(), false);
        routed
    }

    fn arm_name(line: &str) -> Option<&str> {
        let rest = line.strip_prefix('"')?;
        let (name, after) = rest.split_once('"')?;
        let method = name.contains('.')
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == '_' || c == '.');

        (method && after.trim_start().starts_with("=>")).then_some(name)
    }

    /// The README's methods table, each name with whether its row says debug builds only.
    fn documented_methods() -> std::collections::BTreeMap<String, bool> {
        let readme = include_str!("../../../../README_IPC.md");
        let table = readme
            .split("\n## Methods\n")
            .nth(1)
            .expect("a methods section");
        let table = table.split("\n## ").next().unwrap_or(table);
        let mut documented = std::collections::BTreeMap::new();

        for row in table.lines().filter(|line| line.starts_with("| `")) {
            let debug_only = row.contains("debug builds only");
            let cell = row.split('|').nth(1).unwrap_or_default();

            // `transport.toggle` `.play` names transport.play too.
            let mut namespace = "";
            for name in cell.split('`').skip(1).step_by(2) {
                let name = match name.strip_prefix('.') {
                    Some(verb) => format!("{namespace}.{verb}"),
                    None => {
                        namespace = name.split('.').next().unwrap_or(name);
                        name.to_string()
                    }
                };
                documented.insert(name, debug_only);
            }
        }
        documented
    }

    #[test]
    fn the_readme_lists_every_routed_method_and_no_other() {
        let routed = routed_methods();
        let documented = documented_methods();

        let undocumented: Vec<_> = routed
            .keys()
            .filter(|m| !documented.contains_key(*m))
            .collect();
        let unrouted: Vec<_> = documented
            .keys()
            .filter(|m| !routed.contains_key(*m))
            .collect();
        assert!(
            undocumented.is_empty() && unrouted.is_empty(),
            "routed but not in README_IPC.md: {undocumented:?}; \
             in README_IPC.md but not routed: {unrouted:?}"
        );

        let mislabelled: Vec<_> = routed
            .iter()
            .filter(|(method, gated)| documented.get(*method) != Some(*gated))
            .map(|(method, gated)| (method, if *gated { "debug only" } else { "every build" }))
            .collect();
        assert!(
            mislabelled.is_empty(),
            "README rows that miss the build they answer in: {mislabelled:?}"
        );
    }
}
