//! Commands for what otherwise takes a menu or a trip to the settings: a set volume, a playlist by
//! name, a sleep timer, and what can be done with the track that's playing. The keymap lists them
//! under their ids, and this module says what each one's argument can be and runs it.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use gpui::{App, Context, Entity, SharedString, Window, actions};

use rox_core::settings::{self, Settings, ShuffleMode, declared};
use rox_library::cue::{LOCAL, TrackKey};
use rox_library::playlists::PlaylistKind;
use rox_library::projection::Projection;
use rox_panel_api::buttons::{
    self, DAYCORE, DEFAULT_DEVICE, NIGHTCORE, minutes_arg, percent_arg, pitch_arg, shuffle_name,
    stars_arg, theme_name,
};
use rox_panel_api::grouping_adds;
use rox_panel_api::panel::{self, AppState, CopyText, Tone};
use rox_panel_api::pin::Pin;
use rox_panel_api::toast::{self, Toast};
use rox_panel_api::{openers, panel_settings, position_bound};
use rox_panels::transport::{PITCHES, pitch_label};
use rox_playback::output::{self, Device, Mode};
use rox_services::catalog::{Library, LibraryEvent};
use rox_services::player::similar_ready;

use crate::eq_presets;
use crate::keymap::{self, Takes};
use crate::settings::window as settings_window;
use crate::workspace::{Workspace, WorkspaceTarget, with_front_workspace};
use crate::workspaces;

actions!(
    rox,
    [
        Nightcore,
        Daycore,
        NormalSpeed,
        PitchUp,
        PitchDown,
        ResetPitch,
        RestartTrack,
        UndoQueue,
        EditPlayingTags,
        CopyPlaying,
        RevealPlaying,
        ShowPlayingAlbum,
        ShowPlayingArtist,
    ]
);

macro_rules! carried {
    ($($name:ident),* $(,)?) => {
        $(
            #[derive(Clone, Default, PartialEq, Eq, gpui::Action)]
            #[action(namespace = rox, no_json)]
            pub(crate) struct $name {
                pub(crate) arg: String,
            }
        )*
    };
}

carried!(
    SetPitch,
    SetVolume,
    EqPreset,
    OutputDevice,
    PlayPlaylist,
    PlayGenre,
    SleepTimer,
    ShuffleBy,
    RatePlaying,
    AddPlayingToPlaylist,
    OpenSettingsPage,
    OpenWorkspace,
    SetTheme,
);

const VOLUMES: [&str; 5] = ["0", "25", "50", "75", "100"];
const SLEEPS: [&str; 4] = ["15", "30", "60", "90"];
const STARS: [&str; 6] = ["5", "4", "3", "2", "1", "0"];
const THEMES: [settings::Theme; 3] = [
    settings::Theme::Light,
    settings::Theme::Dark,
    settings::Theme::System,
];

// ── What an argument can be ──

/// The arguments known ahead of time, which each get a row on the Keymap page. None for a kind
/// that depends on what's saved, connected or in the library.
pub(crate) fn fixed(takes: Takes) -> Vec<&'static str> {
    match takes {
        Takes::Pitch => PITCHES.to_vec(),

        Takes::Volume => VOLUMES.to_vec(),

        Takes::Minutes => SLEEPS.to_vec(),

        Takes::Rating => STARS.to_vec(),

        Takes::ShuffleOrder => ShuffleMode::ALL.map(shuffle_name).to_vec(),

        Takes::Theme => THEMES.map(theme_name).to_vec(),

        Takes::SettingsPage => settings_window::pages().map(|(page, _)| page).collect(),

        _ => Vec::new(),
    }
}

/// An argument in words. One that names nothing is shown as written.
pub(crate) fn named(takes: Takes, arg: &str) -> SharedString {
    let label = match takes {
        Takes::Pitch => pitch_arg(arg).map(|semitones| pitch_label(semitones).into()),

        Takes::Volume => percent_arg(arg).map(|volume| {
            rox_i18n::format::format_percent(f64::from(volume * 100.0).round()).into()
        }),

        Takes::Minutes => minutes_arg(arg)
            .map(|time| rox_i18n::t!("commands-minutes", minutes = time.as_secs() / 60)),

        Takes::Rating => stars_arg(arg).map(|rating| match rating / 20 {
            0 => rox_i18n::t!("commands-no-rating"),
            stars => rox_i18n::t!("commands-stars", count = u64::from(stars)),
        }),

        Takes::ShuffleOrder => shuffle_order(arg).map(|mode| match mode {
            ShuffleMode::Random => rox_i18n::t!("button-state-shuffle-random"),
            ShuffleMode::Similar => rox_i18n::t!("button-state-shuffle-similar"),
            ShuffleMode::Albums => rox_i18n::t!("button-state-shuffle-albums"),
        }),

        Takes::Theme => theme(arg).map(|theme| match theme {
            settings::Theme::Light => rox_i18n::t!("settings-appearance-theme-light"),
            settings::Theme::Dark => rox_i18n::t!("settings-appearance-theme-dark"),
            settings::Theme::System => rox_i18n::t!("settings-appearance-theme-system"),
        }),

        Takes::SettingsPage => settings_window::pages()
            .find(|(page, _)| *page == arg)
            .map(|(_, label)| rox_i18n::t!(label)),

        Takes::OutputDevice if arg == DEFAULT_DEVICE => {
            Some(rox_i18n::t!("settings-audio-output-device-system-default"))
        }

        Takes::OutputDevice => outputs()
            .devices
            .iter()
            .find(|device| device.id == arg)
            .map(|device| device.name.clone().into()),

        Takes::Playlist | Takes::OwnPlaylist => Some(match playlist(arg) {
            Some(playlist) => playlist.label,
            None => rox_i18n::t!("commands-missing-playlist"),
        }),

        Takes::Workspace => Some(workspaces::display_title(arg).into()),

        _ => None,
    };

    label.unwrap_or_else(|| arg.to_string().into())
}

/// The arguments on offer as things stand, each with its name.
fn offered(takes: Takes) -> Vec<(String, SharedString)> {
    let plain = |names: Vec<String>| -> Vec<(String, SharedString)> {
        names
            .into_iter()
            .map(|name| (name.clone(), name.into()))
            .collect()
    };

    match takes {
        Takes::EqPreset => plain(eq_presets::list()),

        Takes::Genre => genres(),

        Takes::Playlist | Takes::OwnPlaylist => playlists()
            .iter()
            .filter(|playlist| takes == Takes::Playlist || playlist.takes_tracks)
            .map(|playlist| (playlist.id.to_string(), playlist.label.clone()))
            .collect(),

        Takes::OutputDevice => {
            std::iter::once((DEFAULT_DEVICE.to_string(), named(takes, DEFAULT_DEVICE)))
                .chain(
                    outputs()
                        .devices
                        .iter()
                        .map(|device| (device.id.clone(), device.name.clone().into())),
                )
                .collect()
        }

        Takes::Workspace => workspaces::all()
            .into_iter()
            .map(|entry| (entry.name, entry.title))
            .collect(),

        Takes::SettingsPage => {
            let ai = Settings::load().ai_enabled;
            fixed(takes)
                .into_iter()
                .filter(|page| ai || !settings_window::AI_PAGES.contains(page))
                .map(|page| (page.to_string(), named(takes, page)))
                .collect()
        }

        _ => fixed(takes)
            .into_iter()
            .map(|arg| (arg.to_string(), named(takes, arg)))
            .collect(),
    }
}

/// What a picker lists, none first. An argument that isn't on offer, such as a playlist that's
/// gone, stays listed, so the picker still shows what's held.
pub(crate) fn options(takes: Takes, current: Option<&str>) -> Vec<(String, SharedString)> {
    let mut offered = offered(takes);
    if let Some(current) = current
        && !offered.iter().any(|(arg, _)| arg == current)
    {
        offered.insert(0, (current.to_string(), named(takes, current)));
    }
    offered.insert(0, (String::new(), rox_i18n::t!("commands-choose")));

    offered
}

/// Whether a command run before can be listed again. Cheap where [`offered`] isn't: devices
/// aren't asked for, so one that's gone says so when it's picked.
pub(crate) fn still_there(takes: Takes, arg: &str) -> bool {
    match takes {
        Takes::OutputDevice => true,

        Takes::EqPreset => eq_presets::exists(arg),

        Takes::Playlist => playlist(arg).is_some(),

        Takes::OwnPlaylist => playlist(arg).is_some_and(|playlist| playlist.takes_tracks),

        Takes::Pitch => pitch_arg(arg).is_some(),

        Takes::Volume => percent_arg(arg).is_some(),

        Takes::Minutes => minutes_arg(arg).is_some(),

        _ => offered(takes).iter().any(|(held, _)| held == arg),
    }
}

fn shuffle_order(arg: &str) -> Option<ShuffleMode> {
    ShuffleMode::ALL
        .into_iter()
        .find(|mode| shuffle_name(*mode) == arg)
}

fn theme(arg: &str) -> Option<settings::Theme> {
    THEMES.into_iter().find(|theme| theme_name(*theme) == arg)
}

// ── Playlists and genres ──

#[derive(Clone)]
struct Listed {
    id: i64,
    /// Its name behind its folder's.
    label: SharedString,
    takes_tracks: bool,
}

/// Held here because a button's tooltip and a Keymap row are worded with no library at hand.
static PLAYLISTS: Mutex<Vec<Listed>> = Mutex::new(Vec::new());

static LIBRARY: Mutex<Weak<Projection>> = Mutex::new(Weak::new());

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps the names of a library's playlists and genres for the commands that take one.
pub(crate) fn watch(library: &Entity<Library>, cx: &mut App) {
    read_playlists(library.read(cx));
    read_genres(library.read(cx));

    cx.subscribe(library, |library, event, cx| match event {
        LibraryEvent::PlaylistsChanged => read_playlists(library.read(cx)),

        LibraryEvent::Updated => {
            read_playlists(library.read(cx));
            read_genres(library.read(cx));
        }

        _ => {}
    })
    .detach();
}

fn read_playlists(library: &Library) {
    let folders = library.playlist_folders();
    let listed = library
        .playlists()
        .into_iter()
        .map(|playlist| {
            // The same ones the Add to Playlist menu offers.
            let takes_tracks = playlist.kind == PlaylistKind::Static
                && (playlist.source.is_none()
                    || library
                        .mirror_edits(playlist.id)
                        .is_some_and(|edits| edits.items));

            Listed {
                id: playlist.id,
                label: folders.playlist_path(playlist.id, &playlist.name).into(),
                takes_tracks,
            }
        })
        .collect();

    *lock(&PLAYLISTS) = listed;
}

fn read_genres(library: &Library) {
    *lock(&LIBRARY) = library.projection().map(Arc::downgrade).unwrap_or_default();
}

fn playlists() -> Vec<Listed> {
    lock(&PLAYLISTS).clone()
}

fn playlist(arg: &str) -> Option<Listed> {
    let id: i64 = arg.parse().ok()?;

    lock(&PLAYLISTS)
        .iter()
        .find(|playlist| playlist.id == id)
        .cloned()
}

fn genres() -> Vec<(String, SharedString)> {
    let Some(projection) = lock(&LIBRARY).upgrade() else {
        return Vec::new();
    };
    let names = projection.genre_terms();

    let mut listed: Vec<u32> = projection
        .distinct_genres()
        .iter()
        .filter(|genre| genre.tracks > 0)
        .map(|genre| genre.genre)
        .collect();
    listed.sort_by(|a, b| names.lower[*a as usize].cmp(&names.lower[*b as usize]));

    listed
        .into_iter()
        .map(|genre| &names.strings[genre as usize])
        .filter(|name| !name.is_empty())
        .map(|name| (name.clone(), name.clone().into()))
        .collect()
}

// ── Output devices ──

/// How long a list of devices stands before a picker asks for a new one.
const DEVICES_FOR: Duration = Duration::from_secs(10);

struct Outputs {
    mode: Mode,
    at: Option<Instant>,
    asking: bool,
    devices: Vec<Device>,
    /// Counts the lists taken, so an open step knows to read again.
    lists: u64,
}

static OUTPUTS: Mutex<Outputs> = Mutex::new(Outputs {
    mode: Mode::Shared,
    at: None,
    asking: false,
    devices: Vec::new(),
    lists: 0,
});

fn outputs() -> MutexGuard<'static, Outputs> {
    lock(&OUTPUTS)
}

pub(crate) fn device_lists() -> u64 {
    outputs().lists
}

fn output_mode(exclusive: bool) -> Mode {
    match exclusive {
        true => Mode::Exclusive,
        false => Mode::Shared,
    }
}

/// Asks for the output devices in the background when `action` takes one and the list held is
/// old. Listing opens every sound card with exclusive output on, and a busy sound server can keep
/// it waiting. The windows draw again once the list is in.
pub(crate) fn prepare(action: &str, cx: &App) {
    let takes = keymap::command(keymap::split(action).0).and_then(|command| command.takes);
    if takes != Some(Takes::OutputDevice) {
        return;
    }

    let mode = output_mode(Settings::load().output.exclusive);
    {
        let mut held = outputs();
        let fresh = held.mode == mode && held.at.is_some_and(|at| at.elapsed() < DEVICES_FOR);
        if held.asking || fresh {
            return;
        }
        held.asking = true;
    }

    cx.spawn(async move |cx| {
        let devices = cx
            .background_executor()
            .spawn(async move { output::devices(mode) })
            .await;

        took_devices(mode, devices);
        cx.update(|cx| cx.refresh_windows()).ok();
    })
    .detach();
}

fn took_devices(mode: Mode, devices: Vec<Device>) {
    let mut held = outputs();
    held.mode = mode;
    held.at = Some(Instant::now());
    held.asking = false;
    held.devices = devices;
    held.lists += 1;
}

// ── Whether one would do anything ──

/// Whether running a command would do anything as things stand. None for one that isn't here, or
/// that says itself why it can't.
pub(crate) fn ready(id: &str, arg: Option<&str>, state: &AppState, cx: &App) -> Option<bool> {
    let player = state.player.read(cx);
    let library = state.library.read(cx);
    let playing = || player.now_playing().map(|now| now.key);
    let listed = || playing().and_then(|key| library.id_for_key(&key));

    Some(match id {
        "restart_track" => playing().is_some() && position_bound::allowed(state, cx),

        "copy_playing" => playing().is_some(),

        "reveal_playing" => playing().is_some_and(|key| *key.source == *LOCAL),

        "edit_playing_tags" => listed().is_some_and(|id| !library.local_ids(&[id]).is_empty()),

        "rate_playing" | "add_playing_to_playlist" => listed().is_some(),

        "show_playing_album" => listed().is_some_and(|id| library.shared_album(&[id]).is_some()),

        "show_playing_artist" => listed().is_some_and(|id| library.shared_artist(&[id]).is_some()),

        "shuffle_by" => arg != Some(shuffle_name(ShuffleMode::Similar)) || similar_ready(),

        "eq_preset" if arg.is_none() => !eq_presets::list().is_empty(),

        "play_playlist" if arg.is_none() => !lock(&PLAYLISTS).is_empty(),

        "play_genre" if arg.is_none() => lock(&LIBRARY)
            .upgrade()
            .is_some_and(|projection| !projection.genre_terms().strings.is_empty()),

        _ => return None,
    })
}

/// Fills in what a button that follows an equalizer preset or a workspace compares with.
pub(crate) fn read_saved(shell: &mut buttons::Shell) {
    if rox_services::player::eq_enabled() {
        shell.eq_presets = eq_presets::playing();
    }
    shell.workspace = Some(Settings::load().look.bundle.name.into());
}

// ── Running ──

fn say(line: SharedString, window: &mut Window, cx: &mut App) {
    Toast::new(Tone::Warn, line).show(window, cx);
}

/// For an argument a command can't read, which only a hand-written shortcut has.
fn refuse(id: &str, arg: &str, window: &mut Window, cx: &mut App) {
    let command = keymap::command(id)
        .map(|command| command.label())
        .unwrap_or_default();

    say(
        rox_i18n::t!(
            "commands-refused",
            command = command.to_string(),
            name = arg.to_string()
        ),
        window,
        cx,
    );
}

fn playing_key(state: &AppState, window: &mut Window, cx: &mut App) -> Option<TrackKey> {
    let key = state.player.read(cx).now_playing().map(|now| now.key);
    if key.is_none() {
        say(rox_i18n::t!("commands-nothing-playing"), window, cx);
    }

    key
}

/// The playing track's id in the library, or a message on why it has none.
fn playing_id(state: &AppState, window: &mut Window, cx: &mut App) -> Option<i64> {
    let key = playing_key(state, window, cx)?;
    let library = state.library.read(cx);
    let id = library
        .id_for_key(&key)
        .filter(|id| !library.is_unknown(*id));
    if id.is_none() {
        say(rox_i18n::t!("commands-not-in-library"), window, cx);
    }

    id
}

/// Runs `f` on the front window with the argument an action carries.
fn on_front<A: gpui::Action>(
    cx: &mut App,
    arg: fn(&A) -> &str,
    f: fn(&mut Workspace, &str, &mut Window, &mut Context<Workspace>),
) {
    cx.on_action(move |action: &A, cx| {
        let arg = arg(action).to_string();
        with_front_workspace(cx, move |ws, window, cx| f(ws, &arg, window, cx));
    });
}

fn no_arg<A>(_: &A) -> &str {
    ""
}

pub(crate) fn init(cx: &mut App) {
    on_front::<Nightcore>(cx, no_arg, |ws, _, _, cx| pace(ws, NIGHTCORE, cx));
    on_front::<Daycore>(cx, no_arg, |ws, _, _, cx| pace(ws, DAYCORE, cx));
    on_front::<NormalSpeed>(cx, no_arg, |ws, _, _, cx| {
        ws.state.player.update(cx, |player, cx| {
            player.set_pitch(0.0, cx);
            player.glide_speed(1.0, cx);
        });
    });

    on_front::<PitchUp>(cx, no_arg, |ws, _, _, cx| step_pitch(ws, 1.0, cx));
    on_front::<PitchDown>(cx, no_arg, |ws, _, _, cx| step_pitch(ws, -1.0, cx));
    on_front::<ResetPitch>(cx, no_arg, |ws, _, _, cx| {
        ws.state
            .player
            .update(cx, |player, cx| player.set_pitch(0.0, cx));
    });

    on_front::<SetPitch>(
        cx,
        |set| &set.arg,
        |ws, arg, window, cx| match pitch_arg(arg) {
            Some(semitones) => ws
                .state
                .player
                .update(cx, |player, cx| player.set_pitch(semitones, cx)),
            None => refuse("set_pitch", arg, window, cx),
        },
    );

    on_front::<SetVolume>(
        cx,
        |set| &set.arg,
        |ws, arg, window, cx| match percent_arg(arg) {
            Some(volume) => ws
                .state
                .player
                .update(cx, |player, cx| player.set_volume(volume, cx)),
            None => refuse("set_volume", arg, window, cx),
        },
    );

    on_front::<EqPreset>(
        cx,
        |set| &set.arg,
        |_, name, window, cx| {
            if !eq_presets::apply(name, cx) {
                let line = rox_i18n::t!("commands-gone-preset", name = name.to_string());
                say(line, window, cx);
            }
        },
    );

    on_front::<OutputDevice>(cx, |set| &set.arg, output_device);
    on_front::<PlayPlaylist>(cx, |play| &play.arg, play_playlist);
    on_front::<PlayGenre>(cx, |play| &play.arg, play_genre);

    on_front::<SleepTimer>(
        cx,
        |set| &set.arg,
        |ws, arg, window, cx| match minutes_arg(arg) {
            Some(after) => ws
                .state
                .player
                .update(cx, |player, cx| player.set_sleep(Some(after), cx)),
            None => refuse("sleep_timer", arg, window, cx),
        },
    );

    on_front::<RestartTrack>(cx, no_arg, |ws, _, window, cx| {
        if playing_key(&ws.state, window, cx).is_none() {
            return;
        }
        if !position_bound::allowed(&ws.state, cx) {
            say(position_bound::reason(), window, cx);
            return;
        }

        ws.state.player.read(cx).seek_to(0.0);
    });

    on_front::<ShuffleBy>(cx, |set| &set.arg, shuffle_by);

    on_front::<UndoQueue>(cx, no_arg, |ws, _, window, cx| {
        let undone = ws
            .state
            .player
            .update(cx, |player, cx| player.undo_queue(cx));
        if !undone {
            say(rox_i18n::t!("commands-nothing-to-undo"), window, cx);
        }
    });

    on_front::<EditPlayingTags>(cx, no_arg, |ws, _, window, cx| {
        let Some(id) = playing_id(&ws.state, window, cx) else {
            return;
        };
        let files = ws.state.library.read(cx).local_ids(&[id]);
        if files.is_empty() {
            say(rox_i18n::t!("commands-not-a-file"), window, cx);
            return;
        }

        crate::tags::editor::open(ws.state.clone(), files, cx);
    });

    on_front::<RatePlaying>(
        cx,
        |set| &set.arg,
        |ws, arg, window, cx| {
            let Some(rating) = stars_arg(arg) else {
                refuse("rate_playing", arg, window, cx);
                return;
            };
            let Some(id) = playing_id(&ws.state, window, cx) else {
                return;
            };

            ws.state
                .library
                .update(cx, |library, cx| library.rate(id, rating, cx));
        },
    );

    on_front::<AddPlayingToPlaylist>(cx, |add| &add.arg, add_to_playlist);

    on_front::<CopyPlaying>(cx, no_arg, |ws, _, window, cx| {
        let text = CopyText::playing(&ws.state, cx).map(|text| text.artist_and_title());
        match text.filter(|text| !text.is_empty()) {
            Some(text) => toast::copy(text, window, cx),
            None => say(rox_i18n::t!("commands-nothing-playing"), window, cx),
        }
    });

    on_front::<RevealPlaying>(cx, no_arg, |ws, _, window, cx| {
        let Some(key) = playing_key(&ws.state, window, cx) else {
            return;
        };
        if *key.source != *LOCAL || !key.path.exists() {
            say(rox_i18n::t!("commands-not-a-file"), window, cx);
            return;
        }

        rox_core::desktop::reveal_path(cx, "commands: reveal the playing track", &key.path);
    });

    on_front::<ShowPlayingAlbum>(cx, no_arg, |ws, _, window, cx| {
        let Some(id) = playing_id(&ws.state, window, cx) else {
            return;
        };
        let album = ws.state.library.read(cx).shared_album(&[id]);
        match album {
            Some((artist, title)) => {
                let pin = Pin::Album { artist, title };
                openers::show_page(ws.state.clone(), pin, window, cx);
            }
            None => say(rox_i18n::t!("commands-no-album"), window, cx),
        }
    });

    on_front::<ShowPlayingArtist>(cx, no_arg, |ws, _, window, cx| {
        let Some(id) = playing_id(&ws.state, window, cx) else {
            return;
        };
        let artist = ws.state.library.read(cx).shared_artist(&[id]);
        match artist {
            Some(name) => openers::show_page(ws.state.clone(), Pin::Artist(name), window, cx),
            None => say(rox_i18n::t!("commands-no-artist"), window, cx),
        }
    });

    on_front::<OpenSettingsPage>(
        cx,
        |open| &open.arg,
        |_, arg, window, cx| {
            let page = settings_window::pages().find(|(page, _)| *page == arg);
            let Some((page, key)) = page else {
                refuse("open_settings_page", arg, window, cx);
                return;
            };
            if settings_window::AI_PAGES.contains(&page) && !Settings::load().ai_enabled {
                say(rox_i18n::t!("commands-ai-off"), window, cx);
                return;
            }

            panel_settings::open_app_page(key, window, cx);
        },
    );

    on_front::<OpenWorkspace>(
        cx,
        |open| &open.arg,
        |ws, name, window, cx| {
            if workspaces::resolve(name).is_none() {
                let line = rox_i18n::t!("commands-gone-workspace", name = name.to_string());
                say(line, window, cx);
                return;
            }

            ws.run_workspace(name.to_string(), WorkspaceTarget::Apply, cx);
        },
    );

    on_front::<SetTheme>(
        cx,
        |set| &set.arg,
        |_, arg, window, cx| match theme(arg) {
            Some(theme) => declared::THEME.set(theme, cx),
            None => refuse("set_theme", arg, window, cx),
        },
    );
}

/// A speed that carries the pitch with it, as a tape run fast or slow does.
fn pace(ws: &mut Workspace, speed: f32, cx: &mut Context<Workspace>) {
    ws.state.player.update(cx, |player, cx| {
        player.set_keep_pitch(false, cx);
        player.set_pitch(0.0, cx);
        player.glide_speed(speed, cx);
    });
}

fn step_pitch(ws: &mut Workspace, steps: f64, cx: &mut Context<Workspace>) {
    ws.state
        .player
        .update(cx, |player, cx| player.step_pitch(steps, cx));
}

/// Checks the device is there before moving to it: opening one that's gone falls back to the
/// default without a word.
fn output_device(ws: &mut Workspace, arg: &str, window: &mut Window, cx: &mut Context<Workspace>) {
    let player = ws.state.player.clone();
    if arg == DEFAULT_DEVICE {
        player.update(cx, |player, cx| player.set_output_device(None, cx));
        return;
    }

    let mode = output_mode(player.read(cx).exclusive_output());
    let wanted = arg.to_string();
    cx.spawn_in(window, async move |ws, cx| {
        let devices = cx
            .background_executor()
            .spawn(async move { output::devices(mode) })
            .await;
        let there = devices.iter().any(|device| device.id == wanted);
        took_devices(mode, devices);

        ws.update_in(cx, |_, window, cx| {
            // Exclusive output can have been switched while the list was on its way, and its
            // devices go by other ids.
            if there && output_mode(player.read(cx).exclusive_output()) == mode {
                player.update(cx, |player, cx| player.set_output_device(Some(wanted), cx));
                return;
            }

            let line = rox_i18n::t!("commands-gone-device", name = wanted);
            say(line, window, cx);
        })
        .ok();
    })
    .detach();
}

fn play_playlist(ws: &mut Workspace, arg: &str, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(playlist) = playlist(arg) else {
        say(rox_i18n::t!("commands-gone-playlist"), window, cx);
        return;
    };
    if ws
        .state
        .library
        .read(cx)
        .playlist_ids(playlist.id)
        .is_empty()
    {
        let line = rox_i18n::t!("commands-empty-playlist", name = playlist.label.to_string());
        say(line, window, cx);
        return;
    }

    rox_panels::playlists::play_playlist(&ws.state, playlist.id, cx);
}

fn play_genre(ws: &mut Workspace, name: &str, window: &mut Window, cx: &mut Context<Workspace>) {
    let rows = ws.state.library.read(cx).genre_rows(name);
    if rows.is_empty() {
        let line = rox_i18n::t!("commands-gone-genre", name = name.to_string());
        say(line, window, cx);
        return;
    }

    let ids = panel::genre_ids(&ws.state, &rows, cx);
    crate::listen_play::play_whole(&ws.state, &ids, name, cx);
}

fn shuffle_by(ws: &mut Workspace, arg: &str, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(mode) = shuffle_order(arg) else {
        refuse("shuffle_by", arg, window, cx);
        return;
    };
    // The player would shuffle at random instead.
    if mode == ShuffleMode::Similar && !similar_ready() {
        say(rox_i18n::t!("commands-similar-not-ready"), window, cx);
        return;
    }

    ws.state
        .player
        .update(cx, |player, cx| player.shuffle_in_mode(mode, cx));
}

fn add_to_playlist(
    ws: &mut Workspace,
    arg: &str,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some(playlist) = playlist(arg).filter(|playlist| playlist.takes_tracks) else {
        say(rox_i18n::t!("commands-gone-playlist"), window, cx);
        return;
    };
    let Some(id) = playing_id(&ws.state, window, cx) else {
        return;
    };

    grouping_adds::add_to_playlist(&ws.state, playlist.id, vec![id], cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXED: [Takes; 6] = [
        Takes::Volume,
        Takes::Minutes,
        Takes::Rating,
        Takes::ShuffleOrder,
        Takes::Theme,
        Takes::SettingsPage,
    ];

    #[test]
    fn every_fixed_argument_has_a_name_in_every_language() {
        for locale in rox_i18n::LOCALES {
            rox_i18n::pin_thread_locale(locale.id);

            for takes in FIXED {
                let args = fixed(takes);
                assert!(!args.is_empty(), "{takes:?}");

                for arg in args {
                    let name = named(takes, arg);
                    assert!(!name.starts_with('⟦'), "{takes:?} {arg} in {}", locale.id);
                    assert_ne!(name.as_ref(), arg, "{takes:?} in {}", locale.id);
                }
            }
        }
    }

    #[test]
    fn an_argument_reads_as_what_it_stands_for() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        assert_eq!(named(Takes::Volume, "25").as_ref(), "25%");
        assert_eq!(named(Takes::Pitch, "3").as_ref(), "+3");
        assert_eq!(named(Takes::Pitch, "0").as_ref(), "0");
        assert_eq!(named(Takes::Pitch, "-12").as_ref(), "-12");
        assert_eq!(named(Takes::Minutes, "45").as_ref(), "45 min");
        assert_eq!(named(Takes::Rating, "1").as_ref(), "1 Star");
        assert_eq!(named(Takes::Rating, "4").as_ref(), "4 Stars");
        assert_eq!(named(Takes::Rating, "0").as_ref(), "No Rating");
        assert_eq!(named(Takes::SettingsPage, "audio").as_ref(), "Audio");
        assert_eq!(
            named(Takes::OutputDevice, DEFAULT_DEVICE).as_ref(),
            "System Default"
        );

        assert_eq!(named(Takes::Volume, "loud").as_ref(), "loud");
        assert_eq!(named(Takes::Genre, "Trip-Hop").as_ref(), "Trip-Hop");
    }

    /// The one test that writes the playlists, which every test shares.
    #[test]
    fn a_playlist_goes_by_its_id_and_stays_listed_once_gone() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let listed = |id, label: &str, takes_tracks| Listed {
            id,
            label: label.to_string().into(),
            takes_tracks,
        };
        *lock(&PLAYLISTS) = vec![
            listed(3, "Road Trip", true),
            listed(8, "Added This Week", false),
        ];

        let args = |takes, current| -> Vec<String> {
            options(takes, current)
                .into_iter()
                .map(|(arg, _)| arg)
                .collect()
        };
        assert_eq!(args(Takes::Playlist, Some("3")), ["", "3", "8"]);
        assert_eq!(args(Takes::OwnPlaylist, None), ["", "3"]);
        assert_eq!(args(Takes::Playlist, Some("99")), ["", "99", "3", "8"]);

        assert_eq!(
            keymap::action_label("play_playlist:3").as_ref(),
            "Play Playlist: Road Trip"
        );
        lock(&PLAYLISTS)[0].label = "Coast Road".into();
        assert_eq!(
            keymap::action_label("play_playlist:3").as_ref(),
            "Play Playlist: Coast Road",
            "a rename shows"
        );
        assert_eq!(
            keymap::action_label("play_playlist:99").as_ref(),
            "Play Playlist: Missing playlist"
        );

        assert!(still_there(Takes::Playlist, "8"));
        assert!(!still_there(Takes::OwnPlaylist, "8"));
        assert!(!still_there(Takes::Playlist, "99"));
    }

    #[test]
    fn a_settings_page_is_named_by_its_key() {
        let pages: Vec<&str> = settings_window::pages().map(|(page, _)| page).collect();

        for page in ["appearance", "audio", "keymap", "plugins"] {
            assert!(pages.contains(&page), "{page}");
        }
        for page in settings_window::AI_PAGES {
            assert!(pages.contains(page), "{page}");
        }
    }
}
