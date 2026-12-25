use rox_library::track_row::StoredTrack;
use rox_library::year::Date;
use rox_package::text::single_line;
use rox_playback::IcyTitle;

use super::*;

// ── What a renderer is sent ──
// Exactly what the enable card names (`plugins::grants`). A new line needs a new grant first.

pub(crate) struct Feed {
    pub(super) pool: String,
    pub(super) signals: Option<String>,
    pub(super) playing: bool,
    pub(super) palette: Option<String>,
    pub(super) cover: Option<CoverAsk>,
    pub(super) tempo: Option<Tempo>,
    pub(super) tags: Option<Tags>,
}

/// The radii the window cuts the picture's corners to, in the picture's pixels: top left, top
/// right, bottom right, bottom left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Corners([f32; 4]);

impl Corners {
    pub(crate) fn new(radii: [f32; 4]) -> Corners {
        Corners(radii.map(|radius| (radius * 10.).round() / 10.))
    }

    pub(super) fn line(&self) -> String {
        let radii = self.0.map(|radius| rounded(f64::from(radius), 1));
        format!("{}\n", serde_json::json!({ "corners": radii }))
    }
}

/// The path never leaves rox: the renderer gets pixels.
#[derive(Clone, Default)]
pub(crate) struct CoverAsk {
    pub(super) track: Option<PathBuf>,
    store: Option<Store>,
}

pub(super) type Store = Arc<Mutex<rox_library::rusqlite::Connection>>;

impl CoverAsk {
    pub(crate) fn new(track: Option<PathBuf>, store: Option<Store>) -> CoverAsk {
        CoverAsk { track, store }
    }

    pub(super) fn same(&self, other: &CoverAsk) -> bool {
        self.track == other.track
    }
}

/// The track goes no further than rox: it only makes a new track send the line again.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tempo {
    pub(super) track: Option<TrackKey>,
    pub(super) bpm: Option<f32>,
}

impl Tempo {
    pub(super) fn line(&self) -> String {
        let bpm = self.bpm.map(|bpm| rounded(f64::from(bpm), 2));
        format!("{}\n", serde_json::json!({ "tempo": bpm }))
    }
}

static TEMPO_MEMO: Mutex<Option<(TrackKey, u64, Option<f32>)>> = Mutex::new(None);

/// None between two tracks of one queue, so the last line holds through the gap.
fn playing_key(state: &AppState, cx: &App) -> Option<Option<TrackKey>> {
    let player = state.player.read(cx);
    let now = player.now_playing();
    if now.is_none() && player.is_active() && !player.queue_ended() {
        return None;
    }

    Some(now.map(|now| now.key))
}

pub(crate) fn playing_tempo(state: &AppState, cx: &App) -> Option<Tempo> {
    let Some(track) = playing_key(state, cx)? else {
        return Some(Tempo::default());
    };

    let library = state.library.read(cx);
    let revision = library.revision();
    let mut memo = TEMPO_MEMO.lock().unwrap_or_else(|e| e.into_inner());
    let bpm = match memo.as_ref() {
        Some((held, at, bpm)) if *held == track && *at == revision => *bpm,
        _ => {
            let bpm = library.tempo_for_key(&track);
            *memo = Some((track.clone(), revision, bpm));
            bpm
        }
    };

    Some(Tempo {
        track: Some(track),
        bpm,
    })
}

/// Text from a file's tags or a station's stream, bound for another program's parser.
pub(super) const TAG_BYTES: usize = 256;

/// The track goes no further than rox: it only makes a new track send the line again.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tags {
    pub(super) track: Option<TrackKey>,
    title: String,
    artist: String,
    album: String,
    album_artist: String,
    genre: String,
    date: Option<String>,
    year: u16,
    disc_no: u16,
    track_no: u16,
    duration_ms: u32,
}

impl Tags {
    /// On a stream the live title fills the title and the artist, and the station's name is
    /// the album.
    pub(super) fn of(track: TrackKey, row: Option<&StoredTrack>, live: Option<&IcyTitle>) -> Tags {
        let none = StoredTrack::default();
        let row = row.unwrap_or(&none);
        let text = |text: &str| single_line(text, TAG_BYTES);
        let date = Date {
            year: row.year,
            month: row.month,
            day: row.day,
        };

        let mut tags = Tags {
            track: Some(track),
            title: text(&row.title),
            artist: text(&row.artist),
            album: text(&row.album),
            album_artist: text(&row.album_artist),
            genre: text(&row.genre),
            date: date.iso(),
            year: row.year,
            disc_no: row.disc_no,
            track_no: row.track_no,
            duration_ms: row.duration_ms,
        };

        if let Some(live) = live {
            tags.album = std::mem::take(&mut tags.title);
            tags.title = text(&live.title);
            tags.artist = text(&live.artist);
            tags.duration_ms = 0;
        }
        tags
    }

    pub(super) fn line(&self) -> String {
        let mut named = serde_json::Map::new();

        let texts = [
            ("title", &self.title),
            ("artist", &self.artist),
            ("album", &self.album),
            ("album_artist", &self.album_artist),
            ("genre", &self.genre),
        ];
        for (key, text) in texts.into_iter().filter(|(_, text)| !text.is_empty()) {
            named.insert(key.into(), text.as_str().into());
        }

        if let Some(date) = &self.date {
            named.insert("date".into(), date.as_str().into());
        }

        let numbers = [
            ("year", u32::from(self.year)),
            ("disc_no", u32::from(self.disc_no)),
            ("track_no", u32::from(self.track_no)),
            ("duration_ms", self.duration_ms),
        ];
        for (key, number) in numbers.into_iter().filter(|(_, number)| *number != 0) {
            named.insert(key.into(), number.into());
        }

        format!("{}\n", serde_json::json!({ "tags": named }))
    }
}

static TAGS_MEMO: Mutex<Option<(u64, Option<IcyTitle>, Tags)>> = Mutex::new(None);

pub(crate) fn playing_tags(state: &AppState, cx: &App) -> Option<Tags> {
    let Some(track) = playing_key(state, cx)? else {
        return Some(Tags::default());
    };

    let live = state.player.read(cx).live_title();
    let library = state.library.read(cx);
    let revision = library.revision();

    let mut memo = TAGS_MEMO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, heard, tags)) = memo.as_ref()
        && tags.track.as_ref() == Some(&track)
        && *at == revision
        && *heard == live
    {
        return Some(tags.clone());
    }

    let tags = Tags::of(
        track.clone(),
        library.stored_row(&track).as_ref(),
        live.as_ref(),
    );
    *memo = Some((revision, live, tags.clone()));
    Some(tags)
}

pub(crate) fn palette_line(colours: &Palette, art: Option<&Seed>, stage: Option<Rgba>) -> String {
    let hex = |color: gpui::Rgba| serde_json::Value::from(palette::to_hex(color));

    let mut named = serde_json::json!({
        "background": hex(colours.bg_root),
        "surface": hex(colours.bg_panel),
        "text": hex(colours.text),
        "muted": hex(colours.text_muted),
        "accent": hex(colours.accent),
        "highlight": hex(colours.highlight),
        "dark": !palette::reads_light(colours.bg_root),
    });

    if let Some(stage) = stage {
        named["stage"] = hex(stage);
    }
    if let Some(seed) = art {
        if let Some(primary) = seed.primary {
            named["art_primary"] = hex(primary);
        }
        if let Some(secondary) = seed.secondary {
            named["art_secondary"] = hex(secondary);
        }
    }

    format!("{}\n", serde_json::json!({ "palette": named }))
}

pub(crate) fn signal_words(signal: &Signal, among: &[Signal]) -> String {
    let unnamed = Signal {
        name: String::new(),
        ..signal.clone()
    };

    let input = signal
        .aggregate()
        .and_then(|(of, rate)| Some((among.iter().find(|s| s.id == of && of != signal.id)?, rate)));
    let kind = match input {
        Some((input, rate)) => rox_i18n::t!(
            "signal-label-total-of",
            signal = signal_words(input, &[]),
            rate = rox_i18n::format::format_float(f64::from(rate), 2)
        )
        .to_string(),
        None => rox_panel_api::signal_ui::signal_label(&unnamed),
    };

    match signal.given_name() {
        Some(name) => {
            rox_i18n::t!("canvas-target-signal-named", name = name, signal = kind).to_string()
        }
        None => kind,
    }
}

pub(crate) fn words_for(missing: &[Signal], pool: &[Signal]) -> Vec<String> {
    let among: Vec<Signal> = pool.iter().chain(missing).cloned().collect();
    missing
        .iter()
        .map(|signal| signal_words(signal, &among))
        .collect()
}

pub(super) fn cover_line(seq: Option<u64>) -> String {
    format!("{}\n", serde_json::json!({ "cover": seq }))
}

static COVER_MEMO: Mutex<Option<(PathBuf, Square)>> = Mutex::new(None);

type Square = Option<Arc<Vec<u8>>>;

/// Blocking, so never on the UI thread, and never the network: a remote row reads the store.
pub(super) fn cover_pixels(ask: &CoverAsk) -> Square {
    let track = ask.track.as_ref()?;
    let mut memo = COVER_MEMO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((held, pixels)) = memo.as_ref()
        && held == track
    {
        return pixels.clone();
    }

    let pixels = ask
        .store
        .as_ref()
        .and_then(|store| rox_library::thumbs::thumbnail(store, track))
        .and_then(|bytes| cover_square(&bytes))
        .map(Arc::new);
    *memo = Some((track.clone(), pixels.clone()));

    pixels
}

pub(super) fn cover_square(bytes: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory(bytes).ok()?.into_rgba8();
    let [_, _, width, height] = cover::fit(image.width(), image.height())?;

    let image = match (image.width(), image.height()) == (width, height) {
        true => image,
        false => {
            image::imageops::resize(&image, width, height, image::imageops::FilterType::Triangle)
        }
    };

    cover::letterbox(image.as_raw(), width, height)
}

pub(super) fn pool_line(pool: &[Signal]) -> String {
    let named: Vec<serde_json::Value> = pool.iter().map(wire_signal).collect();
    format!("{}\n", serde_json::json!({ "pool": named }))
}

/// A signal's gate and smoothing are rox's and never go on the wire.
fn wire_signal(signal: &Signal) -> serde_json::Value {
    let mut entry = serde_json::json!({
        "id": signal.id,
        "name": wire_name(signal),
        "kind": wire_kind(&signal.source),
    });

    if let Some((low, high)) = signal.source.band() {
        entry["low"] = hz(low).into();
        entry["high"] = hz(high).into();
    }
    entry
}

fn wire_kind(source: &SignalSource) -> &'static str {
    match source {
        SignalSource::Band { .. } => "band",
        SignalSource::Level => "level",
        SignalSource::Onset { .. } => "onset",
        SignalSource::Beat { .. } => "beat",
        SignalSource::Trigger { .. } => "trigger",
        SignalSource::Aggregate { .. } => "aggregate",
        SignalSource::Track => "track",
    }
}

fn hz(value: f32) -> u32 {
    value.round() as u32
}

fn wire_name(signal: &Signal) -> String {
    if let Some(name) = signal.given_name() {
        return name.chars().take(NAME_MAX).collect();
    }

    let kind = wire_kind(&signal.source);
    match (signal.source, signal.source.band()) {
        (SignalSource::Aggregate { of, .. }, _) => format!("total of {of}"),
        (_, Some((lo, hi))) => format!("{kind} {}-{} Hz", hz(lo), hz(hi)),
        (_, None) => kind.to_string(),
    }
}

pub(super) fn signals_line(pool: &[Signal], hub: &SignalHub, time: f64, playing: bool) -> String {
    let values: Vec<f64> = pool
        .iter()
        .map(|signal| rounded(f64::from(hub.value(signal.id).unwrap_or(0.)), 4))
        .collect();
    let line = serde_json::json!({
        "signals": values,
        "time": rounded(time, 3),
        "playing": playing,
    });
    format!("{line}\n")
}

pub(super) fn rounded(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    if value.is_finite() {
        (value * scale).round() / scale
    } else {
        0.
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pointer {
    Move([f32; 2]),
    Down([f32; 2], &'static str),
    Up([f32; 2], &'static str),
    Scroll([f32; 2], [f32; 2]),
    Leave,
}

impl Pointer {
    pub(super) fn line(&self) -> String {
        let at = |[x, y]: [f32; 2]| (rounded(f64::from(x), 4), rounded(f64::from(y), 4));

        let pointer = match *self {
            Pointer::Move(p) => {
                let (x, y) = at(p);
                serde_json::json!({ "kind": "move", "x": x, "y": y })
            }
            Pointer::Down(p, button) => {
                let (x, y) = at(p);
                serde_json::json!({ "kind": "down", "x": x, "y": y, "button": button })
            }
            Pointer::Up(p, button) => {
                let (x, y) = at(p);
                serde_json::json!({ "kind": "up", "x": x, "y": y, "button": button })
            }
            Pointer::Scroll(p, delta) => {
                let (x, y) = at(p);
                let (dx, dy) = at(delta);
                serde_json::json!({ "kind": "scroll", "x": x, "y": y, "dx": dx, "dy": dy })
            }
            Pointer::Leave => serde_json::json!({ "kind": "leave" }),
        };
        format!("{}\n", serde_json::json!({ "pointer": pointer }))
    }

    pub(super) fn keep(&self) -> u8 {
        match self {
            Pointer::Move(_) => 0,
            Pointer::Scroll(..) => 1,
            Pointer::Leave => 2,
            Pointer::Down(..) | Pointer::Up(..) => 3,
        }
    }
}
