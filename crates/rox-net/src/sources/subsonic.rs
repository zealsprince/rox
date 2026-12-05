//! Streaming asks for `format=raw`: a server transcode would put gapless and
//! ReplayGain to work on something other than the user's file.

use std::collections::HashSet;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use super::{SourcePlaylist, SourceStation, SourceTrack, number, text, text_of};
use crate::providers::{agent, net_reason};

const API_VERSION: &str = "1.16.1";

const CLIENT: &str = "rox";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerInfo {
    pub version: String,
    pub server_type: String,
    pub server_version: String,
    pub open_subsonic: bool,
}

/// The password is held in the clear because the token is derived per
/// request. It lives in `accounts.json`, not the shareable settings file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Server {
    pub url: String,
    pub user: String,
    pub password: String,
}

impl Server {
    pub fn new(url: &str, user: &str, password: &str) -> Server {
        Server {
            url: url.trim().trim_end_matches('/').to_string(),
            user: user.trim().to_string(),
            password: password.to_string(),
        }
    }

    fn auth(&self) -> Vec<(String, String)> {
        let salt = salt();
        let token = token(&self.password, &salt);

        vec![
            ("u".to_string(), self.user.clone()),
            ("t".to_string(), token),
            ("s".to_string(), salt),
            ("v".to_string(), API_VERSION.to_string()),
            ("c".to_string(), CLIENT.to_string()),
            ("f".to_string(), "json".to_string()),
        ]
    }

    /// `.view` because the original Subsonic server only serves the suffixed form.
    fn endpoint(&self, method: &str) -> String {
        format!("{}/rest/{method}.view", self.url)
    }

    fn get(&self, method: &str, params: &[(&str, String)]) -> Result<Value, String> {
        let mut request = agent().get(&self.endpoint(method));

        for (key, value) in self.auth() {
            request = request.query(&key, &value);
        }

        for (key, value) in params {
            request = request.query(key, value);
        }

        let text = request
            .call()
            .map_err(|e| net_reason(&e))?
            .into_string()
            .map_err(|e| e.to_string())?;

        parse_response(&text)
    }

    pub fn ping(&self) -> Result<ServerInfo, String> {
        let body = self.get("ping", &[])?;

        Ok(server_info(&body))
    }

    pub fn catalog(&self, progress: impl Fn(usize, usize)) -> Result<Vec<SourceTrack>, String> {
        let artists = artist_ids(&self.get("getArtists", &[])?);

        let mut album_ids = Vec::new();
        for artist in &artists {
            let body = self.get("getArtist", &[("id", artist.clone())])?;
            album_ids.push(album_ids_of(&body));
        }
        let album_ids = unique_albums(album_ids);

        let total = album_ids.len();
        let mut tracks = Vec::new();

        for (done, album) in album_ids.iter().enumerate() {
            let body = self.get("getAlbum", &[("id", album.clone())])?;
            tracks.extend(self.songs_of(&body));
            progress(done + 1, total);
        }

        Ok(tracks)
    }

    pub fn playlists(&self) -> Result<Vec<SourcePlaylist>, String> {
        let body = self.get("getPlaylists", &[])?;

        let mut out = Vec::new();
        for (id, name) in playlist_index(&body) {
            let body = self.get("getPlaylist", &[("id", id.clone())])?;

            out.push(SourcePlaylist {
                id,
                name,
                track_ids: playlist_entries(&body),
            });
        }

        Ok(out)
    }

    pub fn radio_stations(&self) -> Result<Vec<SourceStation>, String> {
        let body = self.get("getInternetRadioStations", &[])?;

        Ok(radio_stations_of(&body))
    }

    /// `played_at` is the start in unix seconds; without it this is a now-playing note.
    pub fn scrobble(&self, song_id: &str, played_at: Option<u64>) -> Result<(), String> {
        self.get("scrobble", &scrobble_params(song_id, played_at))
            .map(|_| ())
    }

    pub fn star(&self, song_id: &str, on: bool) -> Result<(), String> {
        let method = if on { "star" } else { "unstar" };

        self.get(method, &[("id", song_id.to_string())]).map(|_| ())
    }

    /// `stars` is 1 to 5, or 0 to clear the rating.
    pub fn set_rating(&self, song_id: &str, stars: u8) -> Result<(), String> {
        let params = [
            ("id", song_id.to_string()),
            ("rating", stars.min(5).to_string()),
        ];

        self.get("setRating", &params).map(|_| ())
    }

    pub fn extensions(&self) -> Result<Vec<String>, String> {
        let body = self.get("getOpenSubsonicExtensions", &[])?;

        Ok(extension_names(&body))
    }

    /// The text and whether it's timed: synced lines come back as LRC.
    pub fn lyrics(&self, song_id: &str) -> Result<Option<(String, bool)>, String> {
        let body = self.get("getLyricsBySongId", &[("id", song_id.to_string())])?;

        Ok(structured_lyrics(&body))
    }

    /// The classic endpoint goes by name and never carries timing.
    pub fn lyrics_by_name(&self, artist: &str, title: &str) -> Result<Option<String>, String> {
        let params = [("artist", artist.to_string()), ("title", title.to_string())];
        let body = self.get("getLyrics", &params)?;

        let text = body
            .get("lyrics")
            .map(|lyrics| text(lyrics, "value"))
            .unwrap_or_default();

        Ok((!text.is_empty()).then_some(text))
    }

    pub fn cover_id(&self, song_id: &str) -> Result<String, String> {
        let body = self.get("getSong", &[("id", song_id.to_string())])?;

        Ok(song_cover_id(&body))
    }

    pub fn cover(&self, art_id: &str, size: u32) -> Result<Vec<u8>, String> {
        let mut request = agent().get(&self.endpoint("getCoverArt"));

        for (key, value) in self.auth() {
            request = request.query(&key, &value);
        }

        let response = request
            .query("id", art_id)
            .query("size", &size.to_string())
            .call()
            .map_err(|e| net_reason(&e))?;

        if response.content_type().contains("json") {
            let text = response.into_string().map_err(|e| e.to_string())?;
            parse_response(&text)?;

            return Err("server returned no image".to_string());
        }

        let mut bytes = Vec::new();
        response
            .into_reader()
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;

        Ok(bytes)
    }

    pub fn stream_headers(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// Token and salt go on at resolve time: a stored token would be a replayable
    /// credential in SQLite.
    pub fn stream_url(&self, song_id: &str) -> String {
        format!(
            "{}?id={}&format=raw&v={}&c={}&u={}",
            self.endpoint("stream"),
            urlencode(song_id),
            urlencode(API_VERSION),
            urlencode(CLIENT),
            urlencode(&self.user),
        )
    }

    pub fn sign(&self, stream_url: &str) -> String {
        let salt = salt();
        let token = token(&self.password, &salt);

        format!("{stream_url}&t={token}&s={salt}")
    }

    /// Never include the password: changing it would orphan the whole library.
    pub fn source_id(&self) -> String {
        let digest = format!("{:x}", md5::compute(format!("{}\n{}", self.url, self.user)));

        format!("subsonic:{}", &digest[..16])
    }

    fn songs_of(&self, body: &Value) -> Vec<SourceTrack> {
        let Some(album) = body.get("album") else {
            return Vec::new();
        };

        let Some(songs) = album.get("song").and_then(Value::as_array) else {
            return Vec::new();
        };

        songs
            .iter()
            .filter_map(|song| {
                let id = text(song, "id");
                if id.is_empty() {
                    return None;
                }

                let artist = text(song, "artist");
                let album_artist = album_artist_of(album, song).unwrap_or_else(|| artist.clone());

                Some(SourceTrack {
                    stream_url: self.stream_url(&id),
                    title: text(song, "title"),
                    artist,
                    album_artist,
                    album: text(song, "album"),
                    genre: text(song, "genre"),
                    year: number(song, "year") as u16,
                    disc_no: number(song, "discNumber") as u16,
                    track_no: number(song, "track") as u16,
                    duration_ms: (number(song, "duration") as u32).saturating_mul(1000),
                    codec: codec_of(song),
                    bitrate_kbps: number(song, "bitRate") as u16,
                    size: number(song, "size"),
                    cover_id: text(song, "coverArt"),
                    starred: !text(song, "starred").is_empty(),
                    rating: number(song, "userRating").clamp(0, 5) as u8,
                    id,
                })
            })
            .collect()
    }
}

pub fn token(password: &str, salt: &str) -> String {
    format!("{:x}", md5::compute(format!("{password}{salt}").as_bytes()))
}

fn salt() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);

    let digest = format!("{:x}", md5::compute(format!("{nanos}:{seq}").as_bytes()));

    digest[..12].to_string()
}

fn urlencode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());

    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }

            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }

    out
}

fn parse_response(text: &str) -> Result<Value, String> {
    let root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;

    let Some(body) = root.get("subsonic-response") else {
        return Err("unrecognized response".to_string());
    };

    if text_of(body.get("status")) != "failed" {
        return Ok(body.clone());
    }

    let error = body.get("error");
    let code = error.and_then(|e| e.get("code")).and_then(Value::as_i64);
    let message = text_of(error.and_then(|e| e.get("message")));

    Err(error_reason(code.unwrap_or(0), &message))
}

fn error_reason(code: i64, message: &str) -> String {
    match code {
        40 | 41 | 44 | 50 => "check the username and password".to_string(),

        10 => "the server rejected the request as incomplete".to_string(),

        20 => "the server wants a newer client".to_string(),

        30 => "the server is too old for this client".to_string(),

        42 | 43 => "the server refused this way of signing in".to_string(),

        60 => "the server's trial has expired".to_string(),

        70 => "not found on the server".to_string(),

        _ if !message.is_empty() => message.to_string(),

        _ => "the server returned an error".to_string(),
    }
}

/// The protocol wants the play's start in milliseconds.
fn scrobble_params(song_id: &str, played_at: Option<u64>) -> Vec<(&'static str, String)> {
    let mut params = vec![("id", song_id.to_string())];

    match played_at {
        Some(at) => {
            params.push(("submission", "true".to_string()));
            params.push(("time", at.saturating_mul(1000).to_string()));
        }

        None => params.push(("submission", "false".to_string())),
    }

    params
}

fn extension_names(body: &Value) -> Vec<String> {
    let Some(list) = body.get("openSubsonicExtensions").and_then(Value::as_array) else {
        return Vec::new();
    };

    list.iter()
        .map(|extension| text(extension, "name"))
        .filter(|name| !name.is_empty())
        .collect()
}

/// A timed sheet is preferred when the server holds several.
fn structured_lyrics(body: &Value) -> Option<(String, bool)> {
    let sheets = body
        .pointer("/lyricsList/structuredLyrics")
        .and_then(Value::as_array)?;

    let sheet = sheets
        .iter()
        .find(|sheet| sheet.get("synced").and_then(Value::as_bool) == Some(true))
        .or(sheets.first())?;

    let synced = sheet.get("synced").and_then(Value::as_bool) == Some(true);
    let lines = sheet.get("line").and_then(Value::as_array)?;

    let text: Vec<String> = lines
        .iter()
        .map(|line| {
            let value = text_of(line.get("value"));

            if synced {
                format!("{}{value}", lrc_stamp(number(line, "start")))
            } else {
                value
            }
        })
        .collect();

    let text = text.join("\n");
    if text.trim().is_empty() {
        return None;
    }

    Some((text, synced))
}

fn lrc_stamp(ms: i64) -> String {
    let ms = ms.max(0);

    format!(
        "[{:02}:{:02}.{:02}]",
        ms / 60_000,
        ms % 60_000 / 1000,
        ms % 1000 / 10
    )
}

fn server_info(body: &Value) -> ServerInfo {
    ServerInfo {
        version: text(body, "version"),
        server_type: text(body, "type"),
        server_version: text(body, "serverVersion"),
        open_subsonic: body
            .get("openSubsonic")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

fn artist_ids(body: &Value) -> Vec<String> {
    let Some(indexes) = body.pointer("/artists/index").and_then(Value::as_array) else {
        return Vec::new();
    };

    indexes
        .iter()
        .filter_map(|index| index.get("artist").and_then(Value::as_array))
        .flatten()
        .map(|artist| text(artist, "id"))
        .filter(|id| !id.is_empty())
        .collect()
}

fn album_ids_of(body: &Value) -> Vec<String> {
    let Some(albums) = body.pointer("/artist/album").and_then(Value::as_array) else {
        return Vec::new();
    };

    albums
        .iter()
        .map(|album| text(album, "id"))
        .filter(|id| !id.is_empty())
        .collect()
}

/// An album with several album artists is listed under each of them.
fn unique_albums(per_artist: Vec<Vec<String>>) -> Vec<String> {
    let mut seen = HashSet::new();

    per_artist
        .into_iter()
        .flatten()
        .filter(|id| seen.insert(id.clone()))
        .collect()
}

fn playlist_index(body: &Value) -> Vec<(String, String)> {
    let Some(lists) = body
        .pointer("/playlists/playlist")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };

    lists
        .iter()
        .map(|list| (text(list, "id"), text(list, "name")))
        .filter(|(id, _)| !id.is_empty())
        .collect()
}

fn radio_stations_of(body: &Value) -> Vec<SourceStation> {
    let Some(stations) = body
        .pointer("/internetRadioStations/internetRadioStation")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };

    stations
        .iter()
        .map(|station| SourceStation {
            id: text(station, "id"),
            name: text(station, "name"),
            stream_url: text(station, "streamUrl"),
            home_page: text(station, "homePageUrl"),
        })
        .filter(|station| !station.stream_url.is_empty())
        .collect()
}

fn playlist_entries(body: &Value) -> Vec<String> {
    let Some(entries) = body.pointer("/playlist/entry").and_then(Value::as_array) else {
        return Vec::new();
    };

    entries
        .iter()
        .map(|entry| text(entry, "id"))
        .filter(|id| !id.is_empty())
        .collect()
}

fn song_cover_id(body: &Value) -> String {
    body.get("song")
        .map(|song| text(song, "coverArt"))
        .unwrap_or_default()
}

/// The song's own credit first, then the album's. Classic Subsonic has no album
/// artist on a song at all, so many servers only say it at album level.
fn album_artist_of(album: &Value, song: &Value) -> Option<String> {
    let candidates = [
        text(song, "displayAlbumArtist"),
        names(song, "albumArtists"),
        text(song, "albumArtist"),
        text(album, "displayArtist"),
        names(album, "artists"),
        text(album, "artist"),
    ];

    candidates.into_iter().find(|name| !name.is_empty())
}

fn names(value: &Value, key: &str) -> String {
    let Some(list) = value.get(key).and_then(Value::as_array) else {
        return String::new();
    };

    list.iter()
        .map(|entry| text(entry, "name"))
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

fn codec_of(song: &Value) -> String {
    let suffix = text(song, "suffix");
    if !suffix.is_empty() {
        return suffix.to_lowercase();
    }

    text(song, "contentType")
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> Server {
        Server::new("https://music.example.com/", "andrew", "sesame")
    }

    #[test]
    fn token_matches_the_documented_example() {
        assert_eq!(
            token("sesame", "c19b2d"),
            "26719a1196d2a940705a59634eb18eab"
        );
        assert_eq!(token("sesame", "c19b2d").len(), 32);
    }

    #[test]
    fn a_salt_is_long_enough_and_never_repeats() {
        let first = salt();
        let second = salt();

        assert!(first.len() >= 6);
        assert_ne!(first, second);
    }

    #[test]
    fn source_id_is_stable_and_splits_on_the_account() {
        let one = Server::new("https://music.example.com", "andrew", "sesame");
        let same = Server::new("https://music.example.com/", "andrew", "different");
        let other_user = Server::new("https://music.example.com", "guest", "sesame");
        let other_host = Server::new("https://other.example.com", "andrew", "sesame");

        assert_eq!(one.source_id(), same.source_id());

        assert_ne!(one.source_id(), other_user.source_id());
        assert_ne!(one.source_id(), other_host.source_id());

        assert!(one.source_id().starts_with("subsonic:"));
    }

    #[test]
    fn ping_reads_what_the_server_says_about_itself() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1",
               "type":"navidrome","serverVersion":"0.53.3","openSubsonic":true}}"#,
        )
        .expect("ok reply");

        let info = server_info(&body);

        assert_eq!(info.version, "1.16.1");
        assert_eq!(info.server_type, "navidrome");
        assert_eq!(info.server_version, "0.53.3");
        assert!(info.open_subsonic);
    }

    #[test]
    fn a_plain_subsonic_ping_reports_no_extensions() {
        let body =
            parse_response(r#"{"subsonic-response":{"status":"ok","version":"1.16.1"}}"#).unwrap();

        let info = server_info(&body);

        assert_eq!(info.server_type, "");
        assert!(!info.open_subsonic);
    }

    #[test]
    fn artists_flatten_out_of_their_index_letters() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","artists":{"index":[
               {"name":"A","artist":[{"id":"ar-1","name":"Aphex Twin","albumCount":9},
                                     {"id":"ar-2","name":"Autechre","albumCount":13}]},
               {"name":"B","artist":[{"id":"ar-3","name":"Boards of Canada","albumCount":4}]}]}}}"#,
        )
        .unwrap();

        assert_eq!(artist_ids(&body), vec!["ar-1", "ar-2", "ar-3"]);
    }

    #[test]
    fn an_empty_library_yields_no_artists() {
        let body =
            parse_response(r#"{"subsonic-response":{"status":"ok","version":"1.16.1"}}"#).unwrap();

        assert!(artist_ids(&body).is_empty());
        assert!(album_ids_of(&body).is_empty());
    }

    #[test]
    fn albums_come_off_an_artist_reply() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","artist":{
               "id":"ar-1","name":"Aphex Twin","album":[
               {"id":"al-1","name":"Selected Ambient Works 85-92","songCount":13},
               {"id":"al-2","name":"Drukqs","songCount":30}]}}}"#,
        )
        .unwrap();

        assert_eq!(album_ids_of(&body), vec!["al-1", "al-2"]);
    }

    #[test]
    fn an_album_shared_by_two_album_artists_is_walked_once() {
        let first = vec!["quiet-room".to_string(), "two-hands".to_string()];
        let second = vec!["two-hands".to_string(), "sequel-ost".to_string()];

        assert_eq!(
            unique_albums(vec![first, second]),
            vec!["quiet-room", "two-hands", "sequel-ost"]
        );
    }

    #[test]
    fn songs_map_out_of_an_album_reply() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","album":{
               "id":"al-1","name":"Drukqs","song":[
               {"id":"sg-1","title":"Jynweythek","album":"Drukqs","artist":"Aphex Twin",
                "albumArtist":"Aphex Twin","track":1,"discNumber":1,"year":2001,
                "genre":"Electronic","coverArt":"al-1","size":7261184,"contentType":"audio/flac",
                "suffix":"flac","duration":109,"bitRate":533}]}}}"#,
        )
        .unwrap();

        let songs = server().songs_of(&body);

        assert_eq!(songs.len(), 1);
        let song = &songs[0];

        assert_eq!(song.id, "sg-1");
        assert_eq!(song.title, "Jynweythek");
        assert_eq!(song.album_artist, "Aphex Twin");
        assert_eq!(song.genre, "Electronic");
        assert_eq!(song.year, 2001);
        assert_eq!(song.disc_no, 1);
        assert_eq!(song.track_no, 1);
        assert_eq!(song.duration_ms, 109_000);
        assert_eq!(song.codec, "flac");
        assert_eq!(song.bitrate_kbps, 533);
        assert_eq!(song.size, 7_261_184);
        assert_eq!(song.cover_id, "al-1");
        assert!(song.stream_url.contains("/rest/stream.view?id=sg-1"));
        assert!(song.stream_url.contains("format=raw"));

        assert!(!song.stream_url.contains("&t="));
        assert!(!song.stream_url.contains("&s="));
    }

    #[test]
    fn a_sparse_song_still_maps() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","album":{"song":[
               {"id":"sg-9","title":"Untitled","album":"Bootleg","artist":"Unknown",
                "size":1024,"contentType":"audio/mpeg","duration":0}]}}}"#,
        )
        .unwrap();

        let songs = server().songs_of(&body);
        let song = &songs[0];

        assert_eq!(song.year, 0);
        assert_eq!(song.disc_no, 0);
        assert_eq!(song.track_no, 0);
        assert_eq!(song.genre, "");
        assert_eq!(song.duration_ms, 0);
        assert_eq!(song.cover_id, "");

        assert_eq!(song.album_artist, "Unknown");
        assert_eq!(song.codec, "mpeg");
    }

    #[test]
    fn a_compilation_keeps_one_album_artist_across_its_track_artists() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","type":"navidrome",
               "serverVersion":"0.65.0 (v0.65.0)","openSubsonic":true,"album":{
               "id":"0Is53pUSXFXXUh43hIsNAl","name":"Vocal Best","artist":"Various Artists",
               "artistId":"63sqASlAfjbGMuLP4JhnZU","isCompilation":true,
               "artists":[{"id":"63sqASlAfjbGMuLP4JhnZU","name":"Various Artists"}],
               "displayArtist":"Various Artists","song":[
               {"id":"6XN643E9Veol57rNIorJWP","title":"Voice","album":"Vocal Best",
                "artist":"Cloud","track":1,"duration":45,
                "artists":[{"id":"70NxqqBG1MbqWwDvDmUGU7","name":"Cloud"}],
                "displayArtist":"Cloud",
                "albumArtists":[{"id":"63sqASlAfjbGMuLP4JhnZU","name":"Various Artists"}],
                "displayAlbumArtist":"Various Artists"},
               {"id":"2yv4XgCkzMSmoCbD3dW1Br","title":"Shuffle","album":"Vocal Best",
                "artist":"Masami Okui","track":2,"duration":45,
                "artists":[{"id":"0of0FIBH30L1v4HJ9DbjoZ","name":"Masami Okui"}],
                "displayArtist":"Masami Okui",
                "albumArtists":[{"id":"63sqASlAfjbGMuLP4JhnZU","name":"Various Artists"}],
                "displayAlbumArtist":"Various Artists"}]}}}"#,
        )
        .unwrap();

        let songs = server().songs_of(&body);

        assert_eq!(songs[0].artist, "Cloud");
        assert_eq!(songs[1].artist, "Masami Okui");

        assert!(
            songs
                .iter()
                .all(|song| song.album_artist == "Various Artists")
        );
    }

    #[test]
    fn a_star_and_a_rating_come_off_the_song() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","album":{
               "id":"0Is53pUSXFXXUh43hIsNAl","name":"Vocal Best","userRating":0,"song":[
               {"id":"6XN643E9Veol57rNIorJWP","title":"Voice","artist":"Cloud",
                "playCount":1,"starred":"2026-12-05T15:14:16.587685339-06:00"},
               {"id":"6JubGFPcy43EoEoXG7zjAl","title":"Shuffle","artist":"Masami Okui",
                "userRating":4},
               {"id":"5VVYQW0HStqpWzLsy30N4Q","title":"Paradise","artist":"Cave"}]}}}"#,
        )
        .unwrap();

        let songs = server().songs_of(&body);
        let marks: Vec<(bool, u8)> = songs.iter().map(|s| (s.starred, s.rating)).collect();

        assert_eq!(marks, vec![(true, 0), (false, 4), (false, 0)]);
    }

    #[test]
    fn the_album_level_artist_covers_songs_that_name_none() {
        let classic = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","album":{
               "id":"2TJfU98wdOVtj84vzsSRpJ","name":"Before the Sequel OST",
               "artist":"Hiro Tanaka","song":[
               {"id":"sg-2","title":"Ice Cap","artist":"Falk Konen","track":2}]}}}"#,
        )
        .unwrap();

        let structured = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","album":{
               "name":"Split","artists":[{"id":"a","name":"Rin"},{"id":"b","name":"Kou"}],
               "song":[{"id":"sg-3","title":"Ending","artist":"Rin feat. Kou"}]}}}"#,
        )
        .unwrap();

        assert_eq!(server().songs_of(&classic)[0].album_artist, "Hiro Tanaka");
        assert_eq!(server().songs_of(&structured)[0].album_artist, "Rin, Kou");
    }

    #[test]
    fn a_songs_own_album_credit_wins_over_the_albums() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","album":{
               "name":"Split","artist":"Album Level","song":[
               {"id":"sg-1","artist":"Track","albumArtist":"Classic Song Field"},
               {"id":"sg-2","artist":"Track","albumArtists":[{"name":"Listed"}],
                "albumArtist":"Classic Song Field"}]}}}"#,
        )
        .unwrap();

        let songs = server().songs_of(&body);

        assert_eq!(songs[0].album_artist, "Classic Song Field");
        assert_eq!(songs[1].album_artist, "Listed");
    }

    #[test]
    fn a_song_reply_names_its_cover() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","song":{
               "id":"sg-1","title":"Jynweythek","coverArt":"mf-sg-1_65f1a0c2"}}}"#,
        )
        .unwrap();

        assert_eq!(song_cover_id(&body), "mf-sg-1_65f1a0c2");

        let bare = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","song":{"id":"sg-9"}}}"#,
        )
        .unwrap();
        let empty =
            parse_response(r#"{"subsonic-response":{"status":"ok","version":"1.16.1"}}"#).unwrap();

        assert_eq!(song_cover_id(&bare), "");
        assert_eq!(song_cover_id(&empty), "");
    }

    #[test]
    fn a_song_with_no_id_is_dropped() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","album":{"song":[
               {"title":"Nameless"},{"id":"sg-2","title":"Real"}]}}}"#,
        )
        .unwrap();

        let songs = server().songs_of(&body);

        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].id, "sg-2");
    }

    #[test]
    fn playlists_parse_index_then_entries() {
        let index = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playlists":{"playlist":[
               {"id":"pl-1","name":"Late","songCount":2}]}}}"#,
        )
        .unwrap();

        assert_eq!(
            playlist_index(&index),
            vec![("pl-1".to_string(), "Late".to_string())]
        );

        let entries = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playlist":{
               "id":"pl-1","name":"Late","entry":[{"id":"sg-1"},{"id":"sg-4"}]}}}"#,
        )
        .unwrap();

        assert_eq!(playlist_entries(&entries), vec!["sg-1", "sg-4"]);
    }

    #[test]
    fn the_credential_codes_all_say_the_same_thing() {
        for code in [40, 41, 44, 50] {
            let reply = format!(
                r#"{{"subsonic-response":{{"status":"failed","version":"1.16.1",
                   "error":{{"code":{code},"message":"Wrong username or password."}}}}}}"#
            );

            let err = parse_response(&reply).expect_err("failed reply");

            assert_eq!(err, "check the username and password", "code {code}");
        }
    }

    #[test]
    fn other_codes_keep_their_own_reason() {
        let trial = parse_response(
            r#"{"subsonic-response":{"status":"failed","version":"1.16.1",
               "error":{"code":60,"message":"Trial period is over."}}}"#,
        )
        .expect_err("failed reply");

        assert_eq!(trial, "the server's trial has expired");

        let missing = parse_response(
            r#"{"subsonic-response":{"status":"failed","version":"1.16.1",
               "error":{"code":70,"message":"Song not found."}}}"#,
        )
        .expect_err("failed reply");

        assert_eq!(missing, "not found on the server");
    }

    #[test]
    fn an_unknown_code_falls_back_to_the_servers_message() {
        let err = parse_response(
            r#"{"subsonic-response":{"status":"failed","version":"1.16.1",
               "error":{"code":0,"message":"Something broke."}}}"#,
        )
        .expect_err("failed reply");

        assert_eq!(err, "Something broke.");
    }

    #[test]
    fn a_body_that_isnt_a_subsonic_response_is_an_error() {
        assert!(parse_response(r#"{"hello":"world"}"#).is_err());
        assert!(parse_response("<html>nope</html>").is_err());
    }

    #[test]
    fn signing_appends_a_fresh_token_and_salt() {
        let server = server();
        let url = server.stream_url("sg-1");

        let signed = server.sign(&url);

        assert!(signed.starts_with(&url));
        assert!(signed.contains("&t="));
        assert!(signed.contains("&s="));

        assert!(!signed.contains("p="));
        assert!(!signed.contains("sesame"));

        assert_ne!(signed, server.sign(&url));
    }

    #[test]
    fn a_stream_url_escapes_what_would_break_the_query() {
        let server = Server::new("https://music.example.com", "andrew lake", "sesame");

        let url = server.stream_url("sg 1/2");

        assert!(url.contains("id=sg%201%2F2"));
        assert!(url.contains("u=andrew%20lake"));
    }

    #[test]
    fn a_play_is_a_submission_stamped_in_milliseconds() {
        let now_playing = scrobble_params("sg-1", None);
        let played = scrobble_params("sg-1", Some(1_700_000_000));

        assert_eq!(
            now_playing,
            vec![("id", "sg-1".into()), ("submission", "false".into())]
        );
        assert_eq!(
            played,
            vec![
                ("id", "sg-1".into()),
                ("submission", "true".into()),
                ("time", "1700000000000".into()),
            ]
        );
    }

    #[test]
    fn the_extension_list_names_lyrics_support() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","type":"navidrome",
               "serverVersion":"0.65.0 (v0.65.0)","openSubsonic":true,
               "openSubsonicExtensions":[{"name":"transcodeOffset","versions":[1]},
               {"name":"songLyrics","versions":[1,2]},{"name":"playbackReport","versions":[1]}]}}"#,
        )
        .unwrap();

        let names = extension_names(&body);

        assert!(names.iter().any(|name| name == "songLyrics"));
        assert_eq!(names.len(), 3);
    }

    #[test]
    fn timed_lyrics_come_back_as_lrc() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","lyricsList":{
               "structuredLyrics":[{"displayArtist":"Aoi","displayTitle":"Timed Words",
               "lang":"xxx","line":[{"start":1000,"value":"First timed line"},
               {"start":5500,"value":"Second timed line"},{"start":70000,"value":"Later"}],
               "synced":true}]}}}"#,
        )
        .unwrap();

        let (text, synced) = structured_lyrics(&body).unwrap();

        assert!(synced);
        assert_eq!(
            text,
            "[00:01.00]First timed line\n[00:05.50]Second timed line\n[01:10.00]Later"
        );
    }

    #[test]
    fn plain_lyrics_stay_plain_and_none_is_nothing() {
        let plain = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","lyricsList":{
               "structuredLyrics":[{"displayArtist":"Aoi","displayTitle":"Plain Words",
               "lang":"xxx","line":[{"value":"First plain line"},{"value":"Second plain line"}],
               "synced":false}]}}}"#,
        )
        .unwrap();
        let none = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","lyricsList":{}}}"#,
        )
        .unwrap();

        assert_eq!(
            structured_lyrics(&plain),
            Some(("First plain line\nSecond plain line".to_string(), false))
        );
        assert_eq!(structured_lyrics(&none), None);
    }

    #[test]
    fn stream_headers_are_empty_because_the_url_carries_the_auth() {
        assert!(server().stream_headers().is_empty());
    }

    #[test]
    fn radio_stations_read_off_the_documented_reply() {
        let body = parse_response(
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1",
                "internetRadioStations":{"internetRadioStation":[
                    {"id":"1","name":"HBR1.com - Dream Factory",
                     "streamUrl":"http://ubuntu.hbr1.com:19800/ambient.aac",
                     "homePageUrl":"http://www.hbr1.com/"},
                    {"id":"2","name":"Silent","streamUrl":""}
                ]}}}"#,
        )
        .unwrap();

        let stations = radio_stations_of(&body);

        assert_eq!(stations.len(), 1);
        assert_eq!(stations[0].id, "1");
        assert_eq!(stations[0].name, "HBR1.com - Dream Factory");
        assert_eq!(
            stations[0].stream_url,
            "http://ubuntu.hbr1.com:19800/ambient.aac"
        );
        assert_eq!(stations[0].home_page, "http://www.hbr1.com/");
    }
}
