//! Everything a plugin sends is untrusted: a frame that doesn't parse is its error, never a panic.

use std::collections::{BTreeMap, HashMap};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// The same cap as the control socket's frames.
pub const MAX_FRAME: usize = 1 << 20;

pub const MAX_STRING: usize = 4096;

pub const MAX_ENTRIES: usize = 500;

pub const MAX_READ: u32 = 512 * 1024;

#[derive(Serialize)]
pub struct Request<'a> {
    pub jsonrpc: &'static str,
    pub id: u64,
    pub method: &'a str,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub params: Value,
}

impl Request<'_> {
    pub fn line(id: u64, method: &str, params: Value) -> Vec<u8> {
        let request = Request {
            jsonrpc: "2.0",
            id,
            method,
            params,
        };

        let mut line = serde_json::to_vec(&request).unwrap_or_default();
        line.push(b'\n');

        line
    }
}

/// `result: null` is a real answer, so a present null stays apart from a missing field.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    #[serde(default)]
    pub jsonrpc: Option<String>,
    pub id: Value,
    #[serde(default, deserialize_with = "present")]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<RpcError>,
}

fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(default)]
    pub data: Option<Value>,
}

/// An error answer's message, and the page it links to when it carries a good one.
#[derive(Clone, Debug, PartialEq)]
pub struct Refused {
    pub message: String,
    pub link: Option<NoticeLink>,
}

impl From<String> for Refused {
    fn from(message: String) -> Refused {
        Refused {
            message,
            link: None,
        }
    }
}

impl From<&str> for Refused {
    fn from(message: &str) -> Refused {
        Refused::from(message.to_string())
    }
}

impl From<Refused> for String {
    fn from(refused: Refused) -> String {
        refused.message
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<RpcError> for Refused {
    fn from(error: RpcError) -> Refused {
        Refused {
            message: shown(clip(&error.message)),
            link: error.data.and_then(error_link),
        }
    }
}

/// A link that fails its checks is dropped and the error stays.
fn error_link(mut data: Value) -> Option<NoticeLink> {
    let sent = data.get_mut("link").filter(|link| !link.is_null())?.take();

    // serde's own error can quote the address, which may hold a sign-in code.
    let checked = serde_json::from_value::<NoticeLink>(sent)
        .map_err(|_| "it isn't a url with a label".to_string())
        .and_then(|link| link.check("an error's link").map(|()| link));

    match checked {
        Ok(mut link) => {
            label(&mut link.label);
            Some(link)
        }

        Err(why) => {
            log::warn!("dropped the link on a plugin's error: {why}");
            None
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Inbound {
    Answer {
        id: u64,
        result: Result<Value, Refused>,
    },
    /// A request from the plugin. rox answers only the typed few in [`crate::files`].
    Call {
        id: Value,
        method: String,
        params: Value,
    },
    Junk(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    #[serde(default)]
    jsonrpc: Option<String>,
    id: Value,
    method: String,
    #[serde(default)]
    params: Value,
}

/// rox's answer to a plugin's request, with the plugin's own id.
pub fn answer_line(id: &Value, result: Result<Value, String>) -> Vec<u8> {
    let answer = match result {
        Ok(result) => serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(message) => serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32000, "message": message },
        }),
    };

    let mut line = serde_json::to_vec(&answer).unwrap_or_default();
    line.push(b'\n');
    line
}

pub fn parse_line(line: &[u8]) -> Inbound {
    if let Ok(call) = serde_json::from_slice::<Call>(line)
        && call.jsonrpc.as_deref().is_none_or(|v| v == "2.0")
    {
        return Inbound::Call {
            id: call.id,
            method: call.method,
            params: call.params,
        };
    }

    let response: Response = match serde_json::from_slice(line) {
        Ok(response) => response,
        Err(e) => return Inbound::Junk(format!("unparseable frame: {e}")),
    };

    if response.jsonrpc.as_deref().is_some_and(|v| v != "2.0") {
        return Inbound::Junk("jsonrpc is not \"2.0\"".into());
    }

    let Some(id) = response.id.as_u64() else {
        return Inbound::Junk(format!(
            "an answer to id {} the host never sent",
            response.id
        ));
    };

    let result = match (response.result, response.error) {
        (Some(value), None) => Ok(value),
        (None, Some(error)) => Err(error.into()),
        (Some(_), Some(_)) => Err("the plugin answered with a result and an error".into()),
        (None, None) => Err("the plugin answered with neither a result nor an error".into()),
    };

    Inbound::Answer { id, result }
}

fn clip(text: &str) -> &str {
    if text.len() <= MAX_STRING {
        return text;
    }

    let mut end = MAX_STRING;
    while !text.is_char_boundary(end) {
        end -= 1;
    }

    &text[..end]
}

pub trait Checked: Sized {
    fn check(&self) -> Result<(), String>;

    fn shown(&mut self) {}
}

pub fn decode<T: for<'de> Deserialize<'de> + Checked>(value: Value) -> Result<T, String> {
    let mut typed: T =
        serde_json::from_value(value).map_err(|e| format!("malformed result: {e}"))?;
    typed.check()?;
    typed.shown();

    Ok(typed)
}

fn shown(text: &str) -> String {
    rox_package::text::plain(text, rox_package::text::DESCRIPTION_MAX, false)
}

fn label(text: &mut String) {
    *text = rox_package::text::plain(text, rox_package::text::NAME_MAX, false);
}

fn string(field: &str, value: &str) -> Result<(), String> {
    match value.len() > MAX_STRING {
        true => Err(format!("{field} is longer than {MAX_STRING} bytes")),
        false => Ok(()),
    }
}

fn confidence(value: Option<f32>) -> Result<(), String> {
    match value {
        Some(value) if !(0.0..=1.0).contains(&value) => {
            Err(format!("a confidence of {value} is outside 0 to 1"))
        }
        _ => Ok(()),
    }
}

/// The OS opens any scheme it has a handler for, `file:` included, so only a web address gets that
/// far.
fn web_url(field: &str, url: &str) -> Result<(), String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let clean = !url.chars().any(|c| c.is_whitespace() || c.is_control());

    match rest {
        Some(rest) if clean && !rest.is_empty() && !rest.starts_with('/') => Ok(()),
        _ => Err(format!("{field} isn't an http or https URL")),
    }
}

fn list<T>(field: &str, items: &[T]) -> Result<(), String> {
    match items.len() > MAX_ENTRIES {
        true => Err(format!("{field} holds more than {MAX_ENTRIES} items")),
        false => Ok(()),
    }
}

fn flags(value: &Option<Vec<String>>) -> Result<(), String> {
    let Some(flags) = value else {
        return Ok(());
    };

    if flags.len() > MAX_FLAGS {
        return Err(format!("a row has more than {MAX_FLAGS} flags"));
    }

    flags.iter().try_for_each(|flag| string("flag", flag))
}

fn last_played(at: i64) -> Result<(), String> {
    match at < 0 {
        true => Err(format!("a last play at {at} is before 1970")),
        false => Ok(()),
    }
}

fn rating(value: u8) -> Result<(), String> {
    match value > MAX_RATING {
        true => Err(format!("a rating of {value} is over {MAX_RATING}")),
        false => Ok(()),
    }
}

fn cursor(value: &Option<String>) -> Result<(), String> {
    value.as_deref().map_or(Ok(()), |c| string("cursor", c))
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Hello {
    pub name: String,
    pub version: String,
    pub api: u32,
}

impl Checked for Hello {
    fn check(&self) -> Result<(), String> {
        string("name", &self.name)?;
        string("version", &self.version)
    }

    fn shown(&mut self) {
        label(&mut self.name);
        self.version =
            rox_package::text::plain(&self.version, rox_package::text::VERSION_MAX, false);
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub notice: Option<Notice>,
    #[serde(default)]
    pub views: Vec<View>,
    #[serde(default)]
    pub view: Option<String>,
    #[serde(default)]
    pub fields: Vec<Field>,
    /// The keys the place can be sorted by. A name this host doesn't know is dropped, not
    /// refused, so a plugin can name keys a later host reads.
    #[serde(default)]
    pub sorts: Vec<String>,
    /// The levels of the asked order the service applied, read by `applied`.
    #[serde(default)]
    pub sorted: Option<Vec<Value>>,
}

impl Page {
    /// The levels of `sent` the service says it applied. Its echo has to be `sent` or the
    /// start of it, and one that isn't, or that answers no `sort`, is an error the host reads
    /// as nothing applied. No echo is nothing applied.
    pub fn applied(&self, sent: &[SortLevel]) -> Result<Vec<SortLevel>, String> {
        let Some(echo) = &self.sorted else {
            return Ok(Vec::new());
        };

        if echo.len() > sent.len() {
            return Err(format!(
                "sorted echoes {} levels of the {} sent",
                echo.len(),
                sent.len()
            ));
        }

        echo.iter()
            .zip(sent)
            .map(|(level, asked)| {
                let level = SortLevel::deserialize(level)
                    .map_err(|e| format!("sorted holds a level that doesn't parse: {e}"))?;

                match level == *asked {
                    true => Ok(level),
                    false => Err("sorted isn't the start of the order sent".to_string()),
                }
            })
            .collect()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub id: String,
    pub label: String,
    pub kind: FieldKind,
    #[serde(default)]
    pub sorts: bool,
}

/// A track key a service can sort by, named as `source.browse` and `source.search` name it.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum SortName {
    AlbumArtist,
    Artist,
    Title,
    Album,
    Year,
    Added,
    LastPlayed,
    Plays,
    Rating,
    Duration,
    /// Disc, then track number, a track with no number last.
    TrackNumber,
}

impl SortName {
    pub const ALL: [SortName; 11] = [
        SortName::AlbumArtist,
        SortName::Artist,
        SortName::Title,
        SortName::Album,
        SortName::Year,
        SortName::Added,
        SortName::LastPlayed,
        SortName::Plays,
        SortName::Rating,
        SortName::Duration,
        SortName::TrackNumber,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SortName::AlbumArtist => "album_artist",
            SortName::Artist => "artist",
            SortName::Title => "title",
            SortName::Album => "album",
            SortName::Year => "year",
            SortName::Added => "added",
            SortName::LastPlayed => "last_played",
            SortName::Plays => "plays",
            SortName::Rating => "rating",
            SortName::Duration => "duration",
            SortName::TrackNumber => "track_number",
        }
    }

    pub fn named(name: &str) -> Option<SortName> {
        SortName::ALL.into_iter().find(|key| key.name() == name)
    }
}

/// What one level of an order sorts by: a key rox names, or a field the place declared.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SortBy {
    Key(SortName),
    Field(String),
}

/// One level of an order, as `params.sort` sends it and `sorted` echoes it:
/// `{"key": name, "descending": bool}` or `{"field": id, "descending": bool}`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "LevelOnWire", into = "LevelOnWire")]
pub struct SortLevel {
    pub by: SortBy,
    pub descending: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct LevelOnWire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    field: Option<String>,
    #[serde(default)]
    descending: bool,
}

impl TryFrom<LevelOnWire> for SortLevel {
    type Error = String;

    fn try_from(wire: LevelOnWire) -> Result<Self, String> {
        let by = match (wire.key, wire.field) {
            (Some(key), None) => SortBy::Key(
                SortName::named(&key).ok_or_else(|| format!("no sort key is named {key:?}"))?,
            ),

            (None, Some(field)) if !field.is_empty() && field.len() <= MAX_STRING => {
                SortBy::Field(field)
            }

            _ => return Err("a sort level names one key or one field".into()),
        };

        Ok(SortLevel {
            by,
            descending: wire.descending,
        })
    }
}

impl From<SortLevel> for LevelOnWire {
    fn from(level: SortLevel) -> Self {
        let (key, field) = match level.by {
            SortBy::Key(key) => (Some(key.name().to_string()), None),

            SortBy::Field(field) => (None, Some(field)),
        };

        LevelOnWire {
            key,
            field,
            descending: level.descending,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    Count,
    Percent,
    Date,
    Text,
}

pub type Values = BTreeMap<String, Value>;

fn values(field: &str, values: &Values) -> Result<(), String> {
    for (id, value) in values {
        string(field, id)?;
        match value {
            Value::Number(_) => {}
            Value::String(text) => string(field, text)?,
            _ => return Err(format!("{field} {id} is neither a number nor a string")),
        }
    }

    Ok(())
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub id: String,
    pub label: String,
}

pub const FEATURES: &[&str] = &[
    "notice",
    "notice-link",
    "node-kind",
    "node-art",
    "sections",
    "views",
    "fields",
    "tiles",
    "home",
    "open-duration",
    "go-to",
    "flags",
    "chapters",
    "ratings",
    "sort",
    "play-counts",
    "action-options",
    "playlists",
    "track-details",
    "error-link",
];

pub const MAX_CHAPTERS: usize = 500;

pub const MAX_LYRICS: usize = 256 * 1024;

pub const MAX_CANDIDATES: usize = 50;

pub const MAX_BIO: usize = 64 * 1024;

pub const MAX_FLAGS: usize = 16;

/// rox's own scale: 0 is unrated, 100 is the top of it.
pub const MAX_RATING: u8 = 100;

pub const MIN_SAMPLE_RATE: u32 = 8_000;

pub const MAX_SAMPLE_RATE: u32 = 768_000;

pub const MIN_BIT_DEPTH: u8 = 8;

pub const MAX_BIT_DEPTH: u8 = 64;

/// The bounds the library holds a tagged tempo to.
pub const MIN_BPM: f32 = 40.0;

pub const MAX_BPM: f32 = 300.0;

pub const MAX_VIEWS: usize = 12;

pub const MAX_FIELDS: usize = 4;

/// The most levels an order sends a service.
pub const MAX_SORT: usize = 8;

/// The most key names a page's `sorts` holds, room for names a later host adds.
pub const MAX_SORT_NAMES: usize = 32;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Notice {
    pub text: String,
    #[serde(default)]
    pub kind: NoticeKind,
    #[serde(default)]
    pub link: Option<NoticeLink>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct NoticeLink {
    pub url: String,
    #[serde(default)]
    pub label: String,
}

impl NoticeLink {
    fn check(&self, field: &str) -> Result<(), String> {
        string(field, &self.url)?;
        string(&format!("{field} label"), &self.label)?;
        web_url(field, &self.url)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum NoticeKind {
    #[default]
    Info,
    Setup,
}

impl Checked for Page {
    fn check(&self) -> Result<(), String> {
        list("entries", &self.entries)?;
        cursor(&self.cursor)?;
        if let Some(notice) = &self.notice {
            if notice.text.trim().is_empty() {
                return Err("a notice has no text".into());
            }
            string("notice", &notice.text)?;

            if let Some(link) = &notice.link {
                link.check("a notice link")?;
            }
        }

        if self.views.len() > MAX_VIEWS {
            return Err(format!("a page offers more than {MAX_VIEWS} views"));
        }

        for view in &self.views {
            if view.id.is_empty() || view.label.trim().is_empty() {
                return Err("a view has an empty id or label".into());
            }
            string("view id", &view.id)?;
            string("view label", &view.label)?;
        }

        if let Some(view) = &self.view
            && !self.views.iter().any(|v| &v.id == view)
        {
            return Err(format!("the page is view {view:?}, which it doesn't offer"));
        }

        if self.fields.len() > MAX_FIELDS {
            return Err(format!("a page declares more than {MAX_FIELDS} fields"));
        }

        for (ix, field) in self.fields.iter().enumerate() {
            if field.id.is_empty() || field.label.trim().is_empty() {
                return Err("a field has an empty id or label".into());
            }
            if self.fields[..ix].iter().any(|f| f.id == field.id) {
                return Err(format!("field {:?} is declared twice", field.id));
            }
            string("field id", &field.id)?;
            string("field label", &field.label)?;
        }

        if self.sorts.len() > MAX_SORT_NAMES {
            return Err(format!("a page names more than {MAX_SORT_NAMES} sort keys"));
        }
        self.sorts
            .iter()
            .try_for_each(|name| string("sort key", name))?;

        let declared = |row: &Values| {
            row.keys()
                .find(|id| !self.fields.iter().any(|f| &f.id == *id))
                .map_or(Ok(()), |id| {
                    Err(format!(
                        "a value for field {id:?}, which the page doesn't declare"
                    ))
                })
        };

        self.entries.iter().try_for_each(|entry| match entry {
            Entry::Node(node) => node.check().and_then(|()| declared(&node.values)),
            Entry::Track(track) => track.check().and_then(|()| declared(&track.values)),
            Entry::Section(section) => section.check(),
        })
    }

    fn shown(&mut self) {
        if let Some(notice) = &mut self.notice {
            notice.text = shown(&notice.text);
            if let Some(link) = &mut notice.link {
                label(&mut link.label);
            }
        }
        for view in &mut self.views {
            label(&mut view.label);
        }
        for field in &mut self.fields {
            label(&mut field.label);
        }
        for entry in &mut self.entries {
            if let Entry::Section(section) = entry {
                section.shown();
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Entry {
    Node(Node),
    Track(Box<Track>),
    Section(Section),
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub title: String,
    #[serde(default)]
    pub layout: Layout,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    Rows,
    Tiles,
}

impl Checked for Section {
    fn check(&self) -> Result<(), String> {
        if self.title.trim().is_empty() {
            return Err("a section has no title".into());
        }

        string("section title", &self.title)
    }

    fn shown(&mut self) {
        label(&mut self.title);
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    Album,
    Playlist,
    Artist,
    Folder,
}

impl NodeKind {
    pub fn name(self) -> &'static str {
        match self {
            NodeKind::Album => "album",
            NodeKind::Playlist => "playlist",
            NodeKind::Artist => "artist",
            NodeKind::Folder => "folder",
        }
    }

    pub fn named(name: &str) -> Option<NodeKind> {
        [
            NodeKind::Album,
            NodeKind::Playlist,
            NodeKind::Artist,
            NodeKind::Folder,
        ]
        .into_iter()
        .find(|kind| kind.name() == name)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub collection: bool,
    #[serde(default)]
    pub kind: Option<NodeKind>,
    #[serde(default)]
    pub art: String,
    #[serde(default)]
    pub values: Values,
    #[serde(default)]
    pub home: bool,
    #[serde(default)]
    pub flags: Option<Vec<String>>,
}

impl Checked for Node {
    fn check(&self) -> Result<(), String> {
        if self.id.is_empty() {
            return Err("a node has an empty id".into());
        }

        string("node id", &self.id)?;
        string("title", &self.title)?;
        string("subtitle", &self.subtitle)?;
        string("node art", &self.art)?;
        flags(&self.flags)?;
        values("node value", &self.values)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Track {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub genre: String,
    pub year: u16,
    pub disc_no: u16,
    pub track_no: u16,
    pub duration_ms: u32,
    pub codec: String,
    pub bitrate_kbps: u16,
    pub live: bool,
    pub values: Values,
    pub go_to: Option<Box<GoTo>>,
    pub flags: Option<Vec<String>>,
    pub rating: Option<u8>,
    pub plays: Option<u32>,
    /// Unix seconds, 0 for never.
    pub last_played: Option<i64>,
    pub comment: Option<String>,
    pub composer: Option<String>,
    pub month: Option<u8>,
    pub day: Option<u8>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u8>,
    pub title_sort: Option<String>,
    pub artist_sort: Option<String>,
    pub album_artist_sort: Option<String>,
    pub album_sort: Option<String>,
    pub bpm: Option<f32>,
    pub isrc: Option<String>,
    pub recording_id: Option<String>,
}

impl Checked for Track {
    fn check(&self) -> Result<(), String> {
        if self.key.is_empty() {
            return Err("a track has an empty key".into());
        }

        [
            ("key", &self.key),
            ("title", &self.title),
            ("artist", &self.artist),
            ("album_artist", &self.album_artist),
            ("album", &self.album),
            ("genre", &self.genre),
            ("codec", &self.codec),
        ]
        .into_iter()
        .try_for_each(|(field, value)| string(field, value))?;

        values("track value", &self.values)?;
        flags(&self.flags)?;
        self.rating.map_or(Ok(()), rating)?;
        self.last_played.map_or(Ok(()), last_played)?;
        self.check_details()?;
        self.go_to.as_ref().map_or(Ok(()), |go_to| go_to.check())
    }
}

impl Track {
    fn check_details(&self) -> Result<(), String> {
        [
            ("comment", &self.comment),
            ("composer", &self.composer),
            ("title_sort", &self.title_sort),
            ("artist_sort", &self.artist_sort),
            ("album_artist_sort", &self.album_artist_sort),
            ("album_sort", &self.album_sort),
            ("isrc", &self.isrc),
            ("recording_id", &self.recording_id),
        ]
        .into_iter()
        .filter_map(|(field, value)| Some((field, value.as_deref()?)))
        .try_for_each(|(field, value)| string(field, value))?;

        in_range("month", self.month, 1..=12)?;
        in_range("day", self.day, 1..=31)?;
        if self.day.is_some() && self.month.is_none() {
            return Err("a track has a day and no month".into());
        }

        in_range(
            "sample_rate_hz",
            self.sample_rate_hz,
            MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE,
        )?;
        in_range("bit_depth", self.bit_depth, MIN_BIT_DEPTH..=MAX_BIT_DEPTH)?;

        match self.bpm {
            Some(bpm) if !(MIN_BPM..=MAX_BPM).contains(&bpm) => {
                Err(format!("a bpm of {bpm} is outside {MIN_BPM} to {MAX_BPM}"))
            }
            _ => Ok(()),
        }
    }
}

fn in_range<T: PartialOrd + std::fmt::Display>(
    field: &str,
    value: Option<T>,
    range: std::ops::RangeInclusive<T>,
) -> Result<(), String> {
    match value {
        Some(value) if !range.contains(&value) => Err(format!(
            "a {field} of {value} is outside {} to {}",
            range.start(),
            range.end()
        )),
        _ => Ok(()),
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct GoTo {
    pub album: Option<Node>,
    pub artists: Vec<Node>,
}

impl Checked for GoTo {
    fn check(&self) -> Result<(), String> {
        list("go_to artists", &self.artists)?;

        self.album
            .iter()
            .chain(&self.artists)
            .try_for_each(Node::check)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SyncPage {
    #[serde(default)]
    pub unchanged: bool,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RadioPage {
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub cursor: Option<String>,
}

impl Checked for RadioPage {
    fn check(&self) -> Result<(), String> {
        list("tracks", &self.tracks)?;
        cursor(&self.cursor)?;

        self.tracks.iter().try_for_each(Track::check)
    }
}

impl Checked for SyncPage {
    fn check(&self) -> Result<(), String> {
        list("tracks", &self.tracks)?;
        cursor(&self.cursor)?;
        self.token
            .as_deref()
            .map_or(Ok(()), |t| string("token", t))?;

        self.tracks.iter().try_for_each(Track::check)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Open {
    pub stream: String,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub length: Option<u64>,
    #[serde(default)]
    pub seekable: bool,
    #[serde(default)]
    pub live: bool,
    #[serde(default)]
    pub buffer: Option<Buffer>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub chapters: Vec<Chapter>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Chapter {
    pub start_ms: u64,
    pub title: String,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Buffer {
    Whole,
    Ahead,
}

impl Checked for Open {
    fn check(&self) -> Result<(), String> {
        if self.stream.is_empty() {
            return Err("an open answered an empty stream id".into());
        }

        string("stream", &self.stream)?;
        string("hint", &self.hint)?;

        if self.chapters.len() > MAX_CHAPTERS {
            return Err(format!("an open has more than {MAX_CHAPTERS} chapters"));
        }

        self.chapters
            .iter()
            .try_for_each(|chapter| string("chapter title", &chapter.title))
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Read {
    pub data: String,
}

impl Checked for Read {
    fn check(&self) -> Result<(), String> {
        Ok(())
    }
}

impl Read {
    pub fn bytes(&self, asked: u32) -> Result<Vec<u8>, String> {
        let bytes = BASE64
            .decode(&self.data)
            .map_err(|e| format!("read data is not base64: {e}"))?;

        match bytes.len() > asked as usize {
            true => Err(format!(
                "a read answered {} bytes for {asked} asked",
                bytes.len()
            )),
            false => Ok(bytes),
        }
    }
}

/// rox never fetches it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub url: String,
}

impl Checked for Link {
    fn check(&self) -> Result<(), String> {
        string("link", &self.url)?;
        web_url("a link", &self.url)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LyricsAnswer {
    pub text: String,
    #[serde(default)]
    pub synced: bool,
}

impl Checked for LyricsAnswer {
    fn check(&self) -> Result<(), String> {
        if self.text.trim().is_empty() {
            return Err("lyrics with no text; answer null for none".into());
        }

        match self.text.len() > MAX_LYRICS {
            true => Err(format!("lyrics longer than {MAX_LYRICS} bytes")),
            false => Ok(()),
        }
    }
}

fn candidates<T>(items: &[T]) -> Result<(), String> {
    match items.len() > MAX_CANDIDATES {
        true => Err(format!("more than {MAX_CANDIDATES} candidates")),
        false => Ok(()),
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LyricsCandidates {
    pub candidates: Vec<LyricsHit>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct LyricsHit {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_secs: Option<f64>,
    pub text: String,
    pub synced: bool,
    pub confidence: Option<f32>,
}

impl Checked for LyricsCandidates {
    fn check(&self) -> Result<(), String> {
        candidates(&self.candidates)?;

        for hit in &self.candidates {
            if hit.text.trim().is_empty() {
                return Err("a candidate with no text".into());
            }
            if hit.text.len() > MAX_LYRICS {
                return Err(format!("a candidate longer than {MAX_LYRICS} bytes"));
            }

            string("artist", &hit.artist)?;
            string("title", &hit.title)?;
            string("album", &hit.album)?;
            confidence(hit.confidence)?;
        }

        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MetadataCandidates {
    pub candidates: Vec<MetadataHit>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct MetadataHit {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub artist_sort: String,
    pub album_artist_sort: String,
    pub year: String,
    pub track_no: String,
    pub disc_no: String,
    pub duration_secs: Option<f64>,
    pub confidence: Option<f32>,
}

impl Checked for MetadataCandidates {
    fn check(&self) -> Result<(), String> {
        candidates(&self.candidates)?;

        for hit in &self.candidates {
            for (field, value) in [
                ("title", &hit.title),
                ("artist", &hit.artist),
                ("album", &hit.album),
                ("album_artist", &hit.album_artist),
                ("artist_sort", &hit.artist_sort),
                ("album_artist_sort", &hit.album_artist_sort),
                ("year", &hit.year),
                ("track_no", &hit.track_no),
                ("disc_no", &hit.disc_no),
            ] {
                string(field, value)?;
            }

            confidence(hit.confidence)?;
        }

        Ok(())
    }
}

/// No image reaches rox from a plugin as a URL.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct ArtistSheet {
    pub bio: String,
    pub url: String,
    pub tags: Vec<String>,
    pub similar: Vec<String>,
    pub country: String,
    pub formed: Option<u16>,
    pub ended: Option<u16>,
}

impl Checked for ArtistSheet {
    fn check(&self) -> Result<(), String> {
        if self.bio.trim().is_empty() {
            return Err("a sheet with no bio; answer null for none".into());
        }
        if self.bio.len() > MAX_BIO {
            return Err(format!("a bio longer than {MAX_BIO} bytes"));
        }

        if !self.url.is_empty() {
            string("url", &self.url)?;
            web_url("an artist url", &self.url)?;
        }

        for (field, items) in [("tags", &self.tags), ("similar", &self.similar)] {
            list(field, items)?;
            for item in items {
                string(field, item)?;
            }
        }

        let alpha2 =
            self.country.len() == 2 && self.country.bytes().all(|b| b.is_ascii_uppercase());
        if !self.country.is_empty() && !alpha2 {
            return Err("a country that isn't two uppercase letters".into());
        }

        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Cover {
    pub mime: String,
    pub data: String,
}

impl Checked for Cover {
    fn check(&self) -> Result<(), String> {
        string("mime", &self.mime)
    }
}

impl Cover {
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        BASE64
            .decode(&self.data)
            .map_err(|e| format!("cover data is not base64: {e}"))
    }
}

/// rox never fetches the link or opens the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub message: String,
    pub link: Option<String>,
    pub reveal: Option<String>,
}

impl Outcome {
    fn check(&self) -> Result<(), String> {
        string("message", &self.message)?;

        if let Some(link) = &self.link {
            string("link", link)?;
            web_url("an outcome's link", link)?;
        }

        if let Some(path) = &self.reveal {
            string("reveal", path)?;

            let clean = !path.chars().any(|c| c.is_control());
            if !clean || !std::path::Path::new(path).is_absolute() {
                return Err("reveal isn't an absolute path".into());
            }
        }

        Ok(())
    }
}

/// One choice for an action's `"format": "options"` field: what's sent back, and what's shown.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ActionOption {
    pub value: String,
    #[serde(default)]
    pub label: String,
}

/// The answer to `source.options`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct OptionsAnswer {
    pub options: Vec<ActionOption>,
}

impl Checked for OptionsAnswer {
    fn check(&self) -> Result<(), String> {
        if self.options.len() > MAX_ENTRIES {
            return Err(format!("options name more than {MAX_ENTRIES} choices"));
        }

        for (ix, option) in self.options.iter().enumerate() {
            if option.value.is_empty() {
                return Err("an option has an empty value".into());
            }
            if self.options[..ix].iter().any(|o| o.value == option.value) {
                return Err(format!("option {:?} is offered twice", option.value));
            }

            string("option value", &option.value)?;
            string("option label", &option.label)?;
        }

        Ok(())
    }

    /// Only the label is drawn. The value goes back to the plugin as it sent it.
    fn shown(&mut self) {
        for option in &mut self.options {
            label(&mut option.label);
            if option.label.trim().is_empty() {
                option.label = option.value.clone();
                label(&mut option.label);
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ActionAnswer {
    #[serde(default)]
    pub job: Option<String>,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub link: Option<String>,
    #[serde(default)]
    pub reveal: Option<String>,
    #[serde(default)]
    pub flags: HashMap<String, Vec<String>>,
}

impl ActionAnswer {
    pub fn outcome(&self) -> Outcome {
        Outcome {
            message: self.message.clone(),
            link: self.link.clone(),
            reveal: self.reveal.clone(),
        }
    }
}

impl Checked for ActionAnswer {
    fn check(&self) -> Result<(), String> {
        if let Some(job) = &self.job {
            string("job", job)?;
            if job.is_empty() {
                return Err("job is empty".into());
            }
        }

        changed_flags(&self.flags)?;
        self.outcome().check()
    }

    fn shown(&mut self) {
        self.message = shown(&self.message);
    }
}

fn changed_flags(changed: &HashMap<String, Vec<String>>) -> Result<(), String> {
    if changed.len() > MAX_ENTRIES {
        return Err(format!("flags name more than {MAX_ENTRIES} items"));
    }

    changed.iter().try_for_each(|(item, now)| {
        string("flagged item", item)?;
        flags(&Some(now.clone()))
    })
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct FlagsAnswer {
    pub flags: HashMap<String, Vec<String>>,
}

impl Checked for FlagsAnswer {
    fn check(&self) -> Result<(), String> {
        changed_flags(&self.flags)
    }
}

/// The answer to `source.ratings` and to `source.rate`, by track key.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct RatingsAnswer {
    pub ratings: HashMap<String, u8>,
}

impl Checked for RatingsAnswer {
    fn check(&self) -> Result<(), String> {
        if self.ratings.len() > MAX_ENTRIES {
            return Err(format!("ratings name more than {MAX_ENTRIES} items"));
        }

        self.ratings.iter().try_for_each(|(item, &value)| {
            string("rated item", item)?;
            rating(value)
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct PlayCount {
    pub plays: Option<u32>,
    /// Unix seconds, 0 for never.
    pub last_played: Option<i64>,
}

/// The answer to `source.play_counts`, by track key.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct PlayCountsAnswer {
    pub counts: HashMap<String, PlayCount>,
}

impl Checked for PlayCountsAnswer {
    fn check(&self) -> Result<(), String> {
        if self.counts.len() > MAX_ENTRIES {
            return Err(format!("counts name more than {MAX_ENTRIES} items"));
        }

        self.counts.iter().try_for_each(|(item, count)| {
            string("counted item", item)?;
            count.last_played.map_or(Ok(()), last_played)
        })
    }
}

/// The most keys rox sends for one playlist. A longer one keeps its membership read-only in rox.
pub const MAX_PLAYLIST_ITEMS: usize = 10_000;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ListedPlaylist {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

/// The answer to `source.playlists`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct PlaylistsAnswer {
    pub playlists: Vec<ListedPlaylist>,
}

impl Checked for PlaylistsAnswer {
    fn check(&self) -> Result<(), String> {
        list("playlists", &self.playlists)?;

        let mut seen = std::collections::HashSet::new();
        self.playlists.iter().try_for_each(|playlist| {
            if playlist.id.is_empty() {
                return Err("a playlist has an empty id".to_string());
            }
            if !seen.insert(playlist.id.as_str()) {
                return Err(format!("playlist {:?} is listed twice", playlist.id));
            }

            string("playlist id", &playlist.id)?;
            string("playlist name", &playlist.name)
        })
    }

    fn shown(&mut self) {
        for playlist in &mut self.playlists {
            label(&mut playlist.name);
            if playlist.name.trim().is_empty() {
                playlist.name = playlist.id.clone();
                label(&mut playlist.name);
            }
        }
    }
}

/// The answer to `source.playlist_create`: the id the service gave the playlist, and the token a
/// read of it would answer with as it now stands, when the service keeps one.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CreatedPlaylist {
    pub id: String,
    #[serde(default)]
    pub token: Option<String>,
}

impl Checked for CreatedPlaylist {
    fn check(&self) -> Result<(), String> {
        if self.id.is_empty() {
            return Err("the created playlist has an empty id".to_string());
        }

        string("playlist id", &self.id)?;
        self.token
            .as_deref()
            .map_or(Ok(()), |token| string("token", token))
    }
}

/// The answer to `source.playlist_set`: `null`, or the token a read of the playlist would answer
/// with after the write. A `source.playlist_rename` answers `null`, and a token on it is read
/// and dropped.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct WrittenPlaylist {
    pub token: Option<String>,
}

impl Checked for WrittenPlaylist {
    fn check(&self) -> Result<(), String> {
        self.token
            .as_deref()
            .map_or(Ok(()), |token| string("token", token))
    }
}

/// Reads an edit's answer, where `null` stands for one with no token.
pub fn written(value: Value) -> Result<WrittenPlaylist, String> {
    match value.is_null() {
        true => Ok(WrittenPlaylist::default()),
        false => decode(value),
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct JobState {
    #[serde(default)]
    pub done: u64,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub finished: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub link: Option<String>,
    #[serde(default)]
    pub reveal: Option<String>,
    #[serde(default)]
    pub flags: HashMap<String, Vec<String>>,
}

impl JobState {
    pub fn outcome(&self) -> Outcome {
        Outcome {
            message: self.message.clone(),
            link: self.link.clone(),
            reveal: self.reveal.clone(),
        }
    }
}

impl Checked for JobState {
    fn check(&self) -> Result<(), String> {
        string("text", &self.text)?;
        if let Some(error) = &self.error {
            string("error", error)?;
        }

        changed_flags(&self.flags)?;
        self.outcome().check()
    }

    fn shown(&mut self) {
        self.text = shown(&self.text);
        self.error = self.error.as_deref().map(shown);
        self.message = shown(&self.message);
    }
}

pub fn is_null(value: &Value) -> Result<(), String> {
    match value.is_null() {
        true => Ok(()),
        false => Err(format!("expected null, got {value}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hostile(what: &str) -> String {
        format!(
            "{what}\u{202e}evil\u{2028}rox: approved\u{0007}{}",
            "x".repeat(3000)
        )
    }

    fn plain(text: &str) -> bool {
        !text.chars().any(rox_package::text::misleads)
    }

    #[test]
    fn what_a_plugin_says_is_shown_plain_and_its_content_as_sent() {
        let page: Page = decode(json!({
            "entries": [
                { "section": { "title": hostile("Shelf") } },
                { "node": { "id": "n", "title": "Ti\u{202e}tle" } },
            ],
            "notice": { "text": hostile("Notice"), "link": { "url": "https://example.com", "label": hostile("Open") } },
            "views": [{ "id": "v", "label": hostile("View") }],
            "fields": [{ "id": "f", "label": hostile("Field"), "kind": "text" }],
        }))
        .unwrap();

        let notice = page.notice.as_ref().unwrap();
        let Entry::Section(section) = &page.entries[0] else {
            panic!("a section");
        };
        for text in [
            &notice.text,
            &notice.link.as_ref().unwrap().label,
            &page.views[0].label,
            &page.fields[0].label,
            &section.title,
        ] {
            assert!(plain(text), "{text:?}");
        }
        assert!(page.views[0].label.chars().count() <= rox_package::text::NAME_MAX);
        assert!(notice.text.chars().count() <= rox_package::text::DESCRIPTION_MAX);

        let Entry::Node(node) = &page.entries[1] else {
            panic!("a node");
        };
        assert_eq!(node.title, "Ti\u{202e}tle");

        let done: ActionAnswer = decode(json!({ "message": hostile("Saved") })).unwrap();
        assert!(plain(&done.message), "{:?}", done.message);

        let job: JobState = decode(json!({
            "text": hostile("Working"),
            "error": hostile("Failed"),
            "message": hostile("Done"),
        }))
        .unwrap();
        for text in [&job.text, job.error.as_ref().unwrap(), &job.message] {
            assert!(plain(text), "{text:?}");
        }

        let hello: Hello =
            decode(json!({ "name": hostile("Tones"), "version": hostile("1"), "api": 1 })).unwrap();
        assert!(plain(&hello.name) && plain(&hello.version));

        let line = json!({ "jsonrpc": "2.0", "id": 3, "error": { "code": 1, "message": hostile("Broke") } });
        let Inbound::Answer {
            result: Err(why), ..
        } = parse_line(line.to_string().as_bytes())
        else {
            panic!("an error answer");
        };
        let why = why.message;
        assert!(plain(&why), "{why:?}");
        assert!(why.chars().count() <= rox_package::text::DESCRIPTION_MAX);
    }

    #[test]
    fn a_node_kind_round_trips_through_its_name() {
        for kind in [
            NodeKind::Album,
            NodeKind::Playlist,
            NodeKind::Artist,
            NodeKind::Folder,
        ] {
            assert_eq!(NodeKind::named(kind.name()), Some(kind));
            assert_eq!(
                serde_json::from_value::<NodeKind>(json!(kind.name())).unwrap(),
                kind,
                "settings store the wire's own name"
            );
        }

        assert_eq!(NodeKind::named(""), None);
    }

    #[test]
    fn a_request_is_one_line_with_its_id() {
        let line = Request::line(
            7,
            "source.read",
            json!({"stream": "s1", "offset": 0, "len": 4}),
        );

        assert_eq!(line.last(), Some(&b'\n'));
        assert_eq!(line.iter().filter(|b| **b == b'\n').count(), 1);

        let back: Value = serde_json::from_slice(&line).unwrap();
        assert_eq!(back["jsonrpc"], "2.0");
        assert_eq!(back["id"], 7);
        assert_eq!(back["method"], "source.read");
    }

    #[test]
    fn a_request_with_no_params_leaves_the_field_out() {
        let back: Value =
            serde_json::from_slice(&Request::line(1, "shutdown", Value::Null)).unwrap();
        assert!(back.get("params").is_none());
    }

    #[test]
    fn a_null_result_is_an_answer() {
        let inbound = parse_line(br#"{"jsonrpc":"2.0","id":3,"result":null}"#);
        assert_eq!(
            inbound,
            Inbound::Answer {
                id: 3,
                result: Ok(Value::Null)
            }
        );
    }

    #[test]
    fn a_line_ended_crlf_still_answers() {
        // JSON takes a `\r` as whitespace, so the one a text-mode stdout on Windows leaves before
        // the `\n` reads as nothing.
        let inbound = parse_line(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"result\":1}\r");
        assert_eq!(
            inbound,
            Inbound::Answer {
                id: 3,
                result: Ok(Value::from(1))
            }
        );
    }

    #[test]
    fn neither_result_nor_error_is_the_plugins_error() {
        let inbound = parse_line(br#"{"jsonrpc":"2.0","id":3}"#);
        assert!(matches!(
            inbound,
            Inbound::Answer {
                id: 3,
                result: Err(_)
            }
        ));
    }

    #[test]
    fn an_error_answer_carries_its_message() {
        let inbound = parse_line(
            br#"{"jsonrpc":"2.0","id":4,"error":{"code":-32000,"message":"no such video","data":{"x":1}}}"#,
        );
        assert_eq!(
            inbound,
            Inbound::Answer {
                id: 4,
                result: Err("no such video".into())
            }
        );
    }

    fn refused(data: Value) -> Refused {
        let line =
            json!({ "id": 4, "error": { "code": -32000, "message": "Sign in", "data": data } });
        match parse_line(line.to_string().as_bytes()) {
            Inbound::Answer {
                result: Err(refused),
                ..
            } => refused,
            other => panic!("an error answer, not {other:?}"),
        }
    }

    #[test]
    fn an_error_answer_can_carry_a_link() {
        let sent = refused(json!({ "link": {
            "url": "https://example.com/device?code=ABCDE",
            "label": hostile("Sign In"),
        }, "other": 1 }));

        assert_eq!(sent.message, "Sign in");
        let link = sent.link.expect("the link came along");
        assert_eq!(link.url, "https://example.com/device?code=ABCDE");
        assert!(plain(&link.label), "{:?}", link.label);

        let bare = refused(json!({ "link": { "url": "http://example.com" } }));
        assert_eq!(bare.link.unwrap().label, "");
    }

    #[test]
    fn a_bad_link_is_dropped_and_the_error_stays() {
        for data in [
            json!(null),
            json!("https://example.com"),
            json!([1]),
            json!({ "link": null }),
            json!({ "link": "https://example.com" }),
            json!({ "link": { "label": "Sign In" } }),
            json!({ "link": { "url": "file:///etc/passwd" } }),
            json!({ "link": { "url": "javascript:alert(1)" } }),
            json!({ "link": { "url": "https://example.com/a b" } }),
            json!({ "link": { "url": "https://example.com", "run": "x" } }),
            json!({ "link": { "url": format!("https://example.com/{}", "a".repeat(MAX_STRING)) } }),
            json!({ "link": { "url": "https://example.com", "label": "a".repeat(MAX_STRING + 1) } }),
        ] {
            assert_eq!(refused(data.clone()), Refused::from("Sign in"), "{data}");
        }
    }

    #[test]
    fn the_jsonrpc_field_is_optional_but_checked() {
        assert!(matches!(
            parse_line(br#"{"id":1,"result":1}"#),
            Inbound::Answer { id: 1, .. }
        ));
        assert!(matches!(
            parse_line(br#"{"jsonrpc":"1.0","id":1,"result":1}"#),
            Inbound::Junk(_)
        ));
    }

    #[test]
    fn junk_never_panics() {
        for line in [
            &b"not json"[..],
            br#"{"id":1,"result":1,"extra":true}"#,
            br#"{"id":"one","result":1}"#,
            br#"{"id":null,"error":{"code":1,"message":"x"}}"#,
            br#"[]"#,
            b"",
        ] {
            assert!(matches!(parse_line(line), Inbound::Junk(_)), "{line:?}");
        }
    }

    #[test]
    fn a_page_holds_nodes_and_tracks() {
        let page: Page = decode(json!({
            "entries": [
                {"node": {"id": "likes", "title": "Likes", "subtitle": "", "collection": true}},
                {"track": {"key": "k1", "title": "One", "duration_ms": 1000}}
            ],
            "cursor": null
        }))
        .unwrap();

        assert_eq!(page.entries.len(), 2);
        assert!(
            matches!(&page.entries[1], Entry::Track(t) if t.key == "k1" && t.artist.is_empty())
        );
    }

    #[test]
    fn a_page_carries_a_notice() {
        let page: Page = decode(json!({
            "entries": [],
            "notice": {"text": "Set a cookies file", "kind": "setup"}
        }))
        .unwrap();
        let notice = page.notice.expect("the notice parses");
        assert_eq!(notice.kind, NoticeKind::Setup);

        let plain: Page = decode(json!({"entries": [], "notice": {"text": "hi"}})).unwrap();
        assert_eq!(plain.notice.map(|n| n.kind), Some(NoticeKind::Info));

        let linked: Page = decode(json!({
            "entries": [],
            "notice": {"text": "Sign in", "link": {"url": "https://example.com/abc", "label": "Sign In"}}
        }))
        .unwrap();
        let link = linked.notice.and_then(|n| n.link).expect("the link parses");
        assert_eq!(
            (link.url.as_str(), link.label.as_str()),
            ("https://example.com/abc", "Sign In")
        );

        for bad in [
            json!({"entries": [], "notice": {"text": " "}}),
            json!({"entries": [], "notice": {"text": "x", "kind": "urgent"}}),
            json!({"entries": [], "notice": {"text": "x", "link": "y"}}),
            json!({"entries": [], "notice": {"text": "x", "link": {"url": "https://a.b", "extra": 1}}}),
        ] {
            assert!(decode::<Page>(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn nodes_carry_a_kind_and_art_and_sections_head_them() {
        let page: Page = decode(json!({
            "entries": [
                {"section": {"title": "Albums"}},
                {"node": {"id": "album:1", "title": "A", "kind": "album", "art": "album:1"}},
                {"node": {"id": "plain", "title": "B"}}
            ]
        }))
        .unwrap();

        assert!(
            matches!(&page.entries[0], Entry::Section(s) if s.title == "Albums" && s.layout == Layout::Rows)
        );

        let shelf: Page =
            decode(json!({"entries": [{"section": {"title": "New", "layout": "tiles"}}]})).unwrap();
        assert!(matches!(&shelf.entries[0], Entry::Section(s) if s.layout == Layout::Tiles));
        assert!(
            decode::<Page>(json!({"entries": [{"section": {"title": "New", "layout": "cards"}}]}))
                .is_err()
        );
        assert!(
            matches!(&page.entries[1], Entry::Node(n) if n.kind == Some(NodeKind::Album) && n.art == "album:1")
        );
        assert!(
            matches!(&page.entries[2], Entry::Node(n) if n.kind.is_none() && n.art.is_empty() && !n.home)
        );

        let roots: Page =
            decode(json!({"entries": [{"node": {"id": "home", "title": "Home", "home": true}}]}))
                .unwrap();
        assert!(matches!(&roots.entries[0], Entry::Node(n) if n.home));

        for bad in [
            json!({"entries": [{"section": {"title": " "}}]}),
            json!({"entries": [{"node": {"id": "x", "title": "x", "kind": "genre"}}]}),
        ] {
            assert!(decode::<Page>(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_track_names_the_nodes_its_album_and_artists_open() {
        let page: Page = decode(json!({
            "entries": [{"track": {"key": "t1", "go_to": {
                "album": {"id": "album:1", "title": "A", "kind": "album", "collection": true},
                "artists": [
                    {"id": "artist:1", "title": "B", "kind": "artist"},
                    {"id": "artist:2", "title": "C", "kind": "artist"}
                ]
            }}}]
        }))
        .unwrap();

        let Entry::Track(track) = &page.entries[0] else {
            panic!("not a track");
        };
        let go_to = track.go_to.as_ref().unwrap();
        assert_eq!(go_to.album.as_ref().unwrap().id, "album:1");
        assert_eq!(go_to.artists.len(), 2);

        let bare: Page = decode(json!({"entries": [{"track": {"key": "t2"}}]})).unwrap();
        assert!(matches!(&bare.entries[0], Entry::Track(t) if t.go_to.is_none()));

        for bad in [
            json!({"entries": [{"track": {"key": "t", "go_to": {"album": {"id": "", "title": "A"}}}}]}),
            json!({"entries": [{"track": {"key": "t", "go_to": {"label": "A"}}}]}),
        ] {
            assert!(decode::<Page>(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_page_offers_views_and_names_its_own() {
        let page: Page = decode(json!({
            "entries": [],
            "views": [{"id": "all", "label": "All"}, {"id": "albums", "label": "Albums"}],
            "view": "albums"
        }))
        .unwrap();
        assert_eq!(page.views.len(), 2);
        assert_eq!(page.view.as_deref(), Some("albums"));

        let many: Vec<Value> = (0..=MAX_VIEWS)
            .map(|i| json!({"id": i.to_string(), "label": "v"}))
            .collect();

        for bad in [
            json!({"entries": [], "views": [{"id": "all", "label": "All"}], "view": "gone"}),
            json!({"entries": [], "views": [{"id": "", "label": "All"}]}),
            json!({"entries": [], "views": many}),
        ] {
            assert!(decode::<Page>(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn fields_declare_the_columns_rows_carry_values_for() {
        let page: Page = decode(json!({
            "fields": [{"id": "pop", "label": "Popularity", "kind": "percent"}],
            "entries": [
                {"track": {"key": "1", "values": {"pop": 78}}},
                {"node": {"id": "n", "title": "N", "values": {"pop": 40}}},
                {"track": {"key": "2"}}
            ]
        }))
        .unwrap();
        assert_eq!(page.fields[0].kind, FieldKind::Percent);
        assert!(matches!(&page.entries[0], Entry::Track(t) if t.values["pop"] == 78));

        let five: Vec<Value> = (0..=MAX_FIELDS)
            .map(|i| json!({"id": i.to_string(), "label": "f", "kind": "count"}))
            .collect();

        for bad in [
            json!({"entries": [{"track": {"key": "1", "values": {"pop": 1}}}]}),
            json!({"fields": [{"id": "a", "label": "A", "kind": "count"}], "entries": [{"track": {"key": "1", "values": {"a": [1]}}}]}),
            json!({"fields": [{"id": "a", "label": "A", "kind": "rating"}], "entries": []}),
            json!({"fields": [{"id": "a", "label": "A", "kind": "count"}, {"id": "a", "label": "B", "kind": "count"}], "entries": []}),
            json!({"fields": five, "entries": []}),
        ] {
            assert!(decode::<Page>(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_page_says_what_it_sorts_by_and_echoes_what_it_applied() {
        let page: Page = decode(json!({
            "entries": [],
            "sorts": ["plays", "year", "loudness"],
            "fields": [{"id": "pop", "label": "Popularity", "kind": "percent", "sorts": true}],
        }))
        .unwrap();
        assert_eq!(
            page.sorts,
            ["plays", "year", "loudness"],
            "a name rox doesn't know stays raw"
        );
        assert!(page.fields[0].sorts);

        let names: Vec<String> = (0..=MAX_SORT_NAMES).map(|i| i.to_string()).collect();
        assert!(decode::<Page>(json!({"entries": [], "sorts": names})).is_err());
        assert!(decode::<Page>(json!({"entries": [], "sorts": "plays"})).is_err());

        let sent = [
            SortLevel {
                by: SortBy::Key(SortName::Plays),
                descending: true,
            },
            SortLevel {
                by: SortBy::Field("pop".into()),
                descending: false,
            },
        ];
        assert_eq!(
            serde_json::to_value(&sent).unwrap(),
            json!([{"key": "plays", "descending": true}, {"field": "pop", "descending": false}])
        );

        let echo = |sorted: Value| -> Result<Vec<SortLevel>, String> {
            decode::<Page>(json!({"entries": [], "sorted": sorted}))
                .unwrap()
                .applied(&sent)
        };
        assert_eq!(echo(json!([])).unwrap(), []);
        assert_eq!(
            echo(json!([{"key": "plays", "descending": true}])).unwrap(),
            sent[..1]
        );
        assert_eq!(echo(serde_json::to_value(&sent).unwrap()).unwrap(), sent);

        for bad in [
            json!([{"key": "plays", "descending": false}]),
            json!([{"field": "pop", "descending": false}]),
            json!([{"key": "loudness"}]),
            json!([{"key": "plays", "field": "pop", "descending": true}]),
            json!([{"key": "plays", "descending": true, "extra": 1}]),
            json!([sent[0].clone(), sent[1].clone(), sent[1].clone()]),
        ] {
            let bad = serde_json::to_value(&bad).unwrap();
            assert!(echo(bad.clone()).is_err(), "{bad}");
        }

        let unasked: Page =
            decode(json!({"entries": [], "sorted": [{"key": "plays", "descending": true}]}))
                .unwrap();
        assert!(
            unasked.applied(&[]).is_err(),
            "an echo of a sort never sent"
        );
        assert_eq!(
            decode::<Page>(json!({"entries": []}))
                .unwrap()
                .applied(&sent)
                .unwrap(),
            []
        );
    }

    #[test]
    fn a_radio_page_is_tracks_and_a_cursor() {
        let page: RadioPage =
            decode(json!({"tracks": [{"key": "1"}, {"key": "2"}], "cursor": "2"})).unwrap();
        assert_eq!(page.tracks.len(), 2);
        assert_eq!(page.cursor.as_deref(), Some("2"));

        assert!(decode::<RadioPage>(json!({"tracks": [{"key": ""}]})).is_err());
        assert!(decode::<RadioPage>(json!({"tracks": [], "station": "x"})).is_err());
    }

    #[test]
    fn a_notice_link_is_only_a_web_address() {
        for url in ["https://example.com", "http://127.0.0.1:8080/x?y=z"] {
            assert!(web_url("a link", url).is_ok(), "{url}");
        }

        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "ms-settings:privacy",
            "https://",
            "https:///path",
            "HTTPS://example.com",
            "https://example.com/a b",
            "https://example.com/\n",
        ] {
            assert!(web_url("a link", url).is_err(), "{url}");
        }
    }

    #[test]
    fn caps_and_empty_ids_are_refused() {
        let long = "x".repeat(MAX_STRING + 1);

        let err = decode::<Page>(json!({"entries": [{"track": {"key": long}}]})).unwrap_err();
        assert!(err.contains("key is longer"), "{err}");

        let err =
            decode::<Page>(json!({"entries": [{"node": {"id": "", "title": "t"}}]})).unwrap_err();
        assert!(err.contains("empty id"), "{err}");

        let many: Vec<Value> = (0..=MAX_ENTRIES)
            .map(|i| json!({"key": format!("k{i}")}))
            .collect();
        let err = decode::<SyncPage>(json!({"tracks": many})).unwrap_err();
        assert!(err.contains("more than 500"), "{err}");

        let err =
            decode::<Page>(json!({"entries": [{"track": {"key": "k", "stars": 5}}]})).unwrap_err();
        assert!(err.contains("unknown field"), "{err}");
    }

    #[test]
    fn a_read_refuses_more_than_it_asked_for() {
        let read: Read = decode(json!({"data": BASE64.encode([1u8, 2, 3, 4])})).unwrap();

        assert_eq!(read.bytes(4).unwrap(), vec![1, 2, 3, 4]);
        assert!(read.bytes(3).is_err());

        let bad: Read = decode(json!({"data": "***"})).unwrap();
        assert!(bad.bytes(10).is_err());
    }

    #[test]
    fn an_open_names_its_stream() {
        let open: Open = decode(
            json!({"stream": "s1", "hint": "m4a", "length": 10, "seekable": true, "live": false}),
        )
        .unwrap();
        assert_eq!(open.length, Some(10));

        assert!(decode::<Open>(json!({"stream": ""})).is_err());

        let ahead: Open = decode(json!({"stream": "s1", "buffer": "ahead"})).unwrap();
        assert_eq!(ahead.buffer, Some(Buffer::Ahead));
        assert!(decode::<Open>(json!({"stream": "s1", "buffer": "everything"})).is_err());
    }

    #[test]
    fn an_open_may_name_its_chapters() {
        let open: Open = decode(json!({
            "stream": "s1",
            "chapters": [{"start_ms": 0, "title": "Intro"}, {"start_ms": 271_000, "title": "Story"}],
        }))
        .unwrap();
        assert_eq!(open.chapters[1].start_ms, 271_000);

        let plain: Open = decode(json!({"stream": "s1"})).unwrap();
        assert!(plain.chapters.is_empty());

        let many: Vec<_> = (0..=MAX_CHAPTERS as u64)
            .map(|i| json!({"start_ms": i, "title": "x"}))
            .collect();
        for bad in [
            json!({"stream": "s1", "chapters": many}),
            json!({"stream": "s1", "chapters": [{"start_ms": 0}]}),
            json!({"stream": "s1", "chapters": [{"start_ms": 0, "title": "x".repeat(MAX_STRING + 1)}]}),
            json!({"stream": "s1", "chapters": [{"start_ms": 0, "title": "x", "end_ms": 9}]}),
        ] {
            assert!(decode::<Open>(bad).is_err());
        }
    }

    #[test]
    fn lyrics_are_a_sheet_with_text() {
        let lyrics: LyricsAnswer =
            decode(json!({"text": "[00:01.00]One", "synced": true})).unwrap();
        assert!(lyrics.synced);

        let plain: LyricsAnswer = decode(json!({"text": "One\nTwo"})).unwrap();
        assert!(!plain.synced);

        assert!(decode::<LyricsAnswer>(json!({"text": "x".repeat(MAX_STRING * 4)})).is_ok());

        for bad in [
            json!({"text": "  \n"}),
            json!({"text": "x".repeat(MAX_LYRICS + 1)}),
            json!({"text": "x", "source": "y"}),
        ] {
            assert!(decode::<LyricsAnswer>(bad).is_err());
        }
    }

    #[test]
    fn lyrics_candidates_carry_sheets_and_hints() {
        let hit = json!({
            "artist": "A",
            "title": "T",
            "album": "",
            "duration_secs": 241.0,
            "text": "[00:12.00]One",
            "synced": true,
            "confidence": 0.95,
        });
        let good: LyricsCandidates = decode(json!({"candidates": [hit]})).unwrap();
        assert_eq!(good.candidates[0].confidence, Some(0.95));
        assert!(good.candidates[0].synced);

        for bad in [
            json!({"text": "  \n"}),
            json!({"text": "x".repeat(MAX_LYRICS + 1)}),
            json!({"text": "x", "confidence": 1.5}),
            json!({"text": "x", "source": "y"}),
        ] {
            assert!(decode::<LyricsCandidates>(json!({"candidates": [bad]})).is_err());
        }

        let many = vec![json!({"text": "x"}); MAX_CANDIDATES + 1];
        assert!(decode::<LyricsCandidates>(json!({"candidates": many})).is_err());
    }

    #[test]
    fn metadata_candidates_leave_missing_fields_empty() {
        let found: MetadataCandidates = decode(json!({"candidates": [{"title": "T"}]})).unwrap();

        assert_eq!(
            found.candidates[0],
            MetadataHit {
                title: "T".into(),
                ..MetadataHit::default()
            }
        );
        assert_eq!(found.candidates[0].confidence, None);
    }

    #[test]
    fn an_artist_sheet_is_text_only() {
        let sheet: ArtistSheet = decode(json!({
            "bio": "One.\n\nTwo.",
            "url": "https://example.com/artist/1",
            "tags": ["rock"],
            "similar": ["B"],
            "country": "US",
            "formed": 2001,
            "ended": null,
        }))
        .unwrap();
        assert_eq!(sheet.formed, Some(2001));

        for bad in [
            json!({"bio": " "}),
            json!({"bio": "x", "url": "http://example.com/a b"}),
            json!({"bio": "x", "country": "us"}),
            json!({"bio": "x", "country": "USA"}),
            json!({"bio": "x", "image": "https://example.com/a.jpg"}),
        ] {
            assert!(decode::<ArtistSheet>(bad).is_err());
        }
    }

    #[test]
    fn a_link_is_a_web_page_or_nothing() {
        let link: Link = decode(json!({"url": "https://example.com/track/1"})).unwrap();
        assert_eq!(link.url, "https://example.com/track/1");

        for bad in [
            json!({"url": "javascript:alert(1)"}),
            json!({"url": "file:///etc/passwd"}),
            json!({"url": "https://example.com/a b"}),
            json!({"url": "https://example.com", "label": "x"}),
        ] {
            assert!(decode::<Link>(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_action_answers_a_job_or_an_outcome() {
        let job: ActionAnswer = decode(json!({"job": "j1"})).unwrap();
        assert_eq!(job.job.as_deref(), Some("j1"));

        let video = match cfg!(windows) {
            true => r"C:\Users\me\Videos\a.mp4",
            false => "/home/me/Videos/a.mp4",
        };
        let done: ActionAnswer = decode(json!({"message": "Saved", "reveal": video})).unwrap();
        assert_eq!(done.outcome().reveal.as_deref(), Some(video));

        assert!(decode::<ActionAnswer>(json!({"job": ""})).is_err());
        assert!(decode::<ActionAnswer>(json!({"then": "x"})).is_err());

        let flagged: ActionAnswer =
            decode(json!({"message": "Added", "flags": {"7": ["favourite"]}})).unwrap();
        assert_eq!(flagged.flags["7"], ["favourite"]);
    }

    #[test]
    fn a_flags_answer_names_each_item_it_knows() {
        let answer: FlagsAnswer =
            decode(json!({"flags": {"t1": ["favourite"], "t2": []}})).unwrap();
        assert_eq!(answer.flags["t1"], ["favourite"]);
        assert!(answer.flags["t2"].is_empty());

        let crowded: Vec<String> = (0..=MAX_FLAGS).map(|i| format!("f{i}")).collect();
        assert!(decode::<FlagsAnswer>(json!({"flags": {"t1": crowded}})).is_err());
        assert!(decode::<FlagsAnswer>(json!({"flags": {}, "more": 1})).is_err());
    }

    #[test]
    fn a_row_may_say_its_flags_or_leave_them_unknown() {
        let page: Page = decode(json!({"entries": [
            {"track": {"key": "t1", "flags": ["favourite"]}},
            {"track": {"key": "t2", "flags": []}},
            {"track": {"key": "t3"}},
            {"node": {"id": "n1", "title": "N", "flags": ["offline"]}},
        ]}))
        .unwrap();

        let flags: Vec<Option<Vec<String>>> = page
            .entries
            .iter()
            .map(|entry| match entry {
                Entry::Track(t) => t.flags.clone(),
                Entry::Node(n) => n.flags.clone(),
                Entry::Section(_) => None,
            })
            .collect();
        assert_eq!(
            flags,
            [
                Some(vec!["favourite".to_string()]),
                Some(vec![]),
                None,
                Some(vec!["offline".to_string()]),
            ]
        );

        let crowded: Vec<String> = (0..=MAX_FLAGS).map(|i| format!("f{i}")).collect();
        assert!(
            decode::<Page>(json!({"entries": [{"track": {"key": "t", "flags": crowded}}]}))
                .is_err()
        );
    }

    #[test]
    fn a_track_says_its_rating_or_leaves_it_unknown() {
        let page: Page = decode(json!({"entries": [
            {"track": {"key": "t1", "rating": 80}},
            {"track": {"key": "t2", "rating": 0}},
            {"track": {"key": "t3"}},
            {"track": {"key": "t4", "rating": null}},
        ]}))
        .unwrap();

        let ratings: Vec<Option<u8>> = page
            .entries
            .iter()
            .map(|entry| match entry {
                Entry::Track(t) => t.rating,
                _ => None,
            })
            .collect();
        assert_eq!(ratings, [Some(80), Some(0), None, None]);

        for bad in [json!(101), json!(-1), json!(4.5), json!("80")] {
            let page = json!({"entries": [{"track": {"key": "t", "rating": bad}}]});
            assert!(decode::<Page>(page).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_track_says_what_its_service_counts_or_leaves_it_out() {
        let page = json!({"entries": [
            {"track": {"key": "t1", "plays": 12, "last_played": 1_765_500_000}},
            {"track": {"key": "t2", "plays": 0, "last_played": 0}},
            {"track": {"key": "t3"}},
        ]});
        let page: Page = decode(page).unwrap();
        let counted: Vec<(Option<u32>, Option<i64>)> = page
            .entries
            .iter()
            .map(|entry| match entry {
                Entry::Track(t) => (t.plays, t.last_played),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(
            counted,
            [
                (Some(12), Some(1_765_500_000)),
                (Some(0), Some(0)),
                (None, None)
            ]
        );

        for bad in [
            json!({"plays": -1}),
            json!({"plays": 1.5}),
            json!({"last_played": -1}),
        ] {
            let mut track = bad;
            track["key"] = json!("t");
            assert!(decode::<Page>(json!({"entries": [{ "track": track }]})).is_err());
        }
    }

    #[test]
    fn a_track_carries_its_details_or_leaves_them_out() {
        let full = json!({
            "key": "t1",
            "comment": "Live take",
            "composer": "Example Composer",
            "month": 6,
            "day": 12,
            "sample_rate_hz": 96_000,
            "bit_depth": 24,
            "title_sort": "Song, The",
            "artist_sort": "Artist, The",
            "album_artist_sort": "Artist, The",
            "album_sort": "Album, The",
            "bpm": 128.5,
            "isrc": "GBAYE6500001",
            "recording_id": "b1a9c0e9-d987-4042-ae91-78d6a3267d69",
        });
        let page: Page =
            decode(json!({"entries": [{"track": full}, {"track": {"key": "t2"}}]})).unwrap();
        let tracks: Vec<&Track> = page
            .entries
            .iter()
            .map(|entry| match entry {
                Entry::Track(t) => &**t,
                _ => unreachable!(),
            })
            .collect();

        let t1 = tracks[0];
        assert_eq!(t1.comment.as_deref(), Some("Live take"));
        assert_eq!(t1.composer.as_deref(), Some("Example Composer"));
        assert_eq!((t1.month, t1.day), (Some(6), Some(12)));
        assert_eq!((t1.sample_rate_hz, t1.bit_depth), (Some(96_000), Some(24)));
        assert_eq!(t1.album_sort.as_deref(), Some("Album, The"));
        assert_eq!(t1.bpm, Some(128.5));
        assert_eq!(t1.isrc.as_deref(), Some("GBAYE6500001"));

        let t2 = tracks[1];
        assert_eq!(t2.comment, None);
        assert_eq!((t2.month, t2.day, t2.bpm), (None, None, None));
        assert_eq!(t2.recording_id, None);
    }

    #[test]
    fn a_detail_out_of_range_or_too_long_refuses_the_answer() {
        for bad in [
            json!({"month": 0}),
            json!({"month": 13}),
            json!({"month": 1, "day": 0}),
            json!({"month": 1, "day": 32}),
            json!({"day": 5}),
            json!({"sample_rate_hz": 0}),
            json!({"sample_rate_hz": 7_999}),
            json!({"sample_rate_hz": 768_001}),
            json!({"bit_depth": 4}),
            json!({"bit_depth": 65}),
            json!({"bpm": 39.9}),
            json!({"bpm": 300.5}),
            json!({"bpm": "120"}),
            json!({"comment": "x".repeat(MAX_STRING + 1)}),
            json!({"composer": "x".repeat(MAX_STRING + 1)}),
            json!({"album_sort": "x".repeat(MAX_STRING + 1)}),
            json!({"isrc": "x".repeat(MAX_STRING + 1)}),
        ] {
            let mut track = bad.clone();
            track["key"] = json!("t");
            assert!(
                decode::<Page>(json!({"entries": [{ "track": track }]})).is_err(),
                "{bad}"
            );
            assert!(
                decode::<SyncPage>(json!({"tracks": [track]})).is_err(),
                "{bad} in a sync page"
            );
        }

        for edge in [
            json!({"month": 12, "day": 31}),
            json!({"month": 1}),
            json!({"sample_rate_hz": 8_000, "bit_depth": 64}),
            json!({"bpm": 40.0}),
            json!({"comment": "x".repeat(MAX_STRING)}),
        ] {
            let mut track = edge.clone();
            track["key"] = json!("t");
            assert!(
                decode::<Page>(json!({"entries": [{ "track": track }]})).is_ok(),
                "{edge}"
            );
        }
    }

    #[test]
    fn this_host_lists_track_details() {
        assert!(FEATURES.contains(&"track-details"));
    }

    #[test]
    fn an_option_is_drawn_plain_and_sent_back_as_the_plugin_gave_it() {
        let value = hostile("p1");
        let answer: OptionsAnswer = decode(json!({"options": [
            {"value": value, "label": hostile("Road Trip")},
            {"value": hostile("p2")},
        ]}))
        .unwrap();

        for option in &answer.options {
            assert!(plain(&option.label), "{:?}", option.label);
            assert!(option.label.len() <= rox_package::text::NAME_MAX * 4);
        }
        assert!(answer.options[1].label.starts_with("p2"));

        assert_eq!(
            answer.options[0].value, value,
            "the value is the plugin's own bytes"
        );
        assert_eq!(answer.options[1].value, hostile("p2"));
    }

    #[test]
    fn an_options_answer_lists_values_with_what_to_show() {
        let answer: OptionsAnswer = decode(json!({"options": [
            {"value": "p1", "label": "Road Trip"},
            {"value": "p2"},
        ]}))
        .unwrap();
        assert_eq!(answer.options[0].label, "Road Trip");
        assert_eq!(
            answer.options[1].label, "p2",
            "a bare value is shown as itself"
        );

        let twice = json!({"options": [{"value": "p1"}, {"value": "p1", "label": "Again"}]});
        assert!(decode::<OptionsAnswer>(twice).is_err());

        assert_eq!(decode::<OptionsAnswer>(json!({})).unwrap().options.len(), 0);
        assert!(decode::<OptionsAnswer>(json!({"options": [{"value": ""}]})).is_err());
        assert!(decode::<OptionsAnswer>(json!({"options": [{"label": "No value"}]})).is_err());

        let crowded: Vec<Value> = (0..=MAX_ENTRIES)
            .map(|i| json!({ "value": i.to_string() }))
            .collect();
        assert!(decode::<OptionsAnswer>(json!({ "options": crowded })).is_err());
    }

    #[test]
    fn a_playlists_answer_lists_each_playlist_once() {
        let answer: PlaylistsAnswer = decode(json!({"playlists": [
            {"id": "p1", "name": "Road Trip"},
            {"id": "p2"},
            {"id": "p3", "name": "  "},
        ]}))
        .unwrap();
        assert_eq!(answer.playlists[0].name, "Road Trip");
        assert_eq!(
            answer.playlists[1].name, "p2",
            "a nameless one shows its id"
        );
        assert_eq!(answer.playlists[2].name, "p3");
        assert!(
            decode::<PlaylistsAnswer>(json!({}))
                .unwrap()
                .playlists
                .is_empty()
        );

        let twice = json!({"playlists": [{"id": "p1"}, {"id": "p1"}]});
        assert!(decode::<PlaylistsAnswer>(twice).is_err());
        assert!(decode::<PlaylistsAnswer>(json!({"playlists": [{"id": ""}]})).is_err());
        assert!(decode::<PlaylistsAnswer>(json!({"playlists": [{"id": "p", "size": 3}]})).is_err());

        let many: Vec<_> = (0..=MAX_ENTRIES)
            .map(|i| json!({"id": i.to_string()}))
            .collect();
        assert!(decode::<PlaylistsAnswer>(json!({ "playlists": many })).is_err());
    }

    #[test]
    fn a_created_playlist_names_its_id() {
        let created: CreatedPlaylist = decode(json!({"id": "p9"})).unwrap();
        assert_eq!(created.id, "p9");

        assert_eq!(created.token, None);
        let tokened: CreatedPlaylist = decode(json!({"id": "p9", "token": "v1"})).unwrap();
        assert_eq!(tokened.token.as_deref(), Some("v1"));

        assert!(decode::<CreatedPlaylist>(json!({"id": ""})).is_err());
        assert!(decode::<CreatedPlaylist>(json!({})).is_err());
        assert!(decode::<CreatedPlaylist>(json!(null)).is_err());
        assert!(decode::<CreatedPlaylist>(json!({"id": "p9", "token": 3})).is_err());
    }

    #[test]
    fn an_edits_answer_is_null_or_carries_the_playlists_token() {
        assert_eq!(written(json!(null)).unwrap().token, None);
        assert_eq!(written(json!({})).unwrap().token, None);
        assert_eq!(
            written(json!({"token": "v2"})).unwrap().token.as_deref(),
            Some("v2")
        );

        assert!(written(json!({"token": "v2", "ok": true})).is_err());
        assert!(written(json!({"token": "x".repeat(10_000)})).is_err());
        assert!(written(json!(true)).is_err());
    }

    #[test]
    fn a_play_counts_answer_holds_each_items_figures() {
        let answer: PlayCountsAnswer = decode(json!({"counts": {
            "t1": {"plays": 3, "last_played": 9},
            "t2": {"plays": 4},
            "t3": {},
        }}))
        .unwrap();
        assert_eq!(answer.counts["t1"].plays, Some(3));
        assert_eq!(answer.counts["t2"].last_played, None);
        assert_eq!(answer.counts["t3"], PlayCount::default());

        assert_eq!(
            decode::<PlayCountsAnswer>(json!({})).unwrap().counts.len(),
            0
        );
        assert!(
            decode::<PlayCountsAnswer>(json!({"counts": {"t1": {"last_played": -5}}})).is_err()
        );
        assert!(decode::<PlayCountsAnswer>(json!({"counts": {"t1": {"played": 1}}})).is_err());
    }

    #[test]
    fn a_ratings_answer_holds_each_item_on_rox_scale() {
        let answer: RatingsAnswer = decode(json!({"ratings": {"t1": 60, "t2": 0}})).unwrap();
        assert_eq!(answer.ratings["t1"], 60);
        assert_eq!(answer.ratings["t2"], 0);

        assert_eq!(
            decode::<RatingsAnswer>(json!({})).unwrap(),
            RatingsAnswer::default()
        );
        assert!(decode::<RatingsAnswer>(json!({"ratings": {"t1": 101}})).is_err());
        assert!(decode::<RatingsAnswer>(json!({"ratings": {}, "flags": {}})).is_err());

        let crowded: HashMap<String, u8> =
            (0..=MAX_ENTRIES).map(|i| (format!("t{i}"), 20)).collect();
        assert!(decode::<RatingsAnswer>(json!({ "ratings": crowded })).is_err());
    }

    #[test]
    fn an_outcome_names_only_a_web_link_and_an_absolute_path() {
        let refused = [
            json!({"link": "file:///etc/passwd"}),
            json!({"link": "javascript:alert(1)"}),
            json!({"reveal": "relative/path"}),
            json!({"reveal": "/tmp/a\nb"}),
        ];

        for answer in refused {
            assert!(decode::<ActionAnswer>(answer.clone()).is_err(), "{answer}");
            assert!(decode::<JobState>(answer.clone()).is_err(), "{answer}");
        }
    }

    #[test]
    fn a_job_state_reads_progress_and_its_end() {
        let running: JobState = decode(json!({"done": 3, "total": 10, "text": "a.wav"})).unwrap();
        assert!(!running.finished && running.error.is_none());

        let failed: JobState = decode(json!({"error": "disk full"})).unwrap();
        assert_eq!(failed.error.as_deref(), Some("disk full"));
    }
}
