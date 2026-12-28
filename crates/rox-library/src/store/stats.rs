use super::*;

#[derive(Clone, Copy, Default)]
pub struct Stats {
    pub tracks: u64,
    pub albums: u64,
    pub bytes: u64,
    pub dirs: u64,
}

/// A cue sheet's tracks are rows of one image and each stores the image's size, so only the
/// first of them counts toward the bytes. A plain file is `sub` 0 and never asks.
const STATS_COLUMNS: &str = "COUNT(*),
     COUNT(DISTINCT CASE WHEN album <> '' THEN album_artist || char(31) || album END),
     COALESCE(SUM(CASE
         WHEN sub = 0 THEN size
         WHEN sub = (SELECT MIN(f.sub) FROM tracks f
                     WHERE f.source = tracks.source AND f.path = tracks.path) THEN size
         ELSE 0 END), 0),
     COUNT(DISTINCT CASE WHEN source = 'local'
         THEN rtrim(path, replace(replace(path, '/', ''), '\\', '')) END)";

fn stats_row(r: &rusqlite::Row) -> rusqlite::Result<Stats> {
    Ok(Stats {
        tracks: r.get::<_, i64>(0)? as u64,
        albums: r.get::<_, i64>(1)? as u64,
        bytes: r.get::<_, i64>(2)? as u64,
        dirs: r.get::<_, i64>(3)? as u64,
    })
}

pub fn stats(conn: &Connection) -> rusqlite::Result<Stats> {
    conn.query_row(
        &format!("SELECT {STATS_COLUMNS} FROM tracks WHERE source <> 'unknown'"),
        [],
        stats_row,
    )
}

pub fn stats_under(conn: &Connection, root: &Path) -> rusqlite::Result<Stats> {
    let (lo, hi) = path_range(root);
    conn.query_row(
        &format!(
            "SELECT {STATS_COLUMNS} FROM tracks
             WHERE source = 'local' AND path >= ?1 AND path < ?2"
        ),
        rusqlite::params![lo, hi],
        stats_row,
    )
}

pub fn stats_for_source(conn: &Connection, source: &str) -> rusqlite::Result<Stats> {
    conn.query_row(
        &format!("SELECT {STATS_COLUMNS} FROM tracks WHERE source = ?1"),
        [source],
        stats_row,
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GainCoverage {
    pub tagged: u64,
    pub measured: u64,
    pub missing: u64,
}

impl GainCoverage {
    pub fn total(self) -> u64 {
        self.tagged + self.measured + self.missing
    }

    pub fn covered(self) -> u64 {
        self.tagged + self.measured
    }
}

/// A cue track without gain isn't missing it: the pass only measures whole files.
pub fn replaygain_breakdown(conn: &Connection) -> rusqlite::Result<GainCoverage> {
    conn.query_row(
        "SELECT COUNT(CASE WHEN (rg_track_gain IS NOT NULL OR rg_album_gain IS NOT NULL)
                    AND COALESCE(rg_source, 0) <> 1 THEN 1 END),
                COUNT(CASE WHEN (rg_track_gain IS NOT NULL OR rg_album_gain IS NOT NULL)
                    AND COALESCE(rg_source, 0) = 1 THEN 1 END),
                COUNT(CASE WHEN rg_track_gain IS NULL AND rg_album_gain IS NULL
                    AND sub = 0 THEN 1 END)
         FROM tracks WHERE source = 'local'",
        [],
        |row| {
            Ok(GainCoverage {
                tagged: row.get::<_, i64>(0)? as u64,
                measured: row.get::<_, i64>(1)? as u64,
                missing: row.get::<_, i64>(2)? as u64,
            })
        },
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BpmCoverage {
    pub tagged: u64,
    pub measured: u64,
    pub refused: u64,
    pub missing: u64,
}

impl BpmCoverage {
    pub fn total(self) -> u64 {
        self.tagged + self.measured + self.refused + self.missing
    }

    pub fn covered(self) -> u64 {
        self.tagged + self.measured
    }
}

pub fn bpm_breakdown(conn: &Connection) -> rusqlite::Result<BpmCoverage> {
    conn.query_row(
        "SELECT COUNT(CASE WHEN bpm IS NOT NULL AND COALESCE(bpm_source, 0) <> 1 THEN 1 END),
                COUNT(CASE WHEN bpm IS NOT NULL AND COALESCE(bpm_source, 0) = 1 THEN 1 END),
                COUNT(CASE WHEN bpm IS NULL AND COALESCE(bpm_source, 0) = 2 THEN 1 END),
                COUNT(CASE WHEN bpm IS NULL AND COALESCE(bpm_source, 0) <> 2 THEN 1 END)
         FROM tracks WHERE source = 'local'",
        [],
        |row| {
            Ok(BpmCoverage {
                tagged: row.get::<_, i64>(0)? as u64,
                measured: row.get::<_, i64>(1)? as u64,
                refused: row.get::<_, i64>(2)? as u64,
                missing: row.get::<_, i64>(3)? as u64,
            })
        },
    )
}

pub const WRITABLE_EXTENSIONS: &[&str] = &[
    "ape", "flac", "m4a", "m4b", "mp3", "mp4", "mpc", "opus", "wv",
];

const EXT_EXPR: &str = "CASE WHEN tail = path OR instr(tail, '/') > 0 OR instr(tail, '\\') > 0
                             THEN '' ELSE lower(tail) END";

const EXT_ROWS: &str =
    "SELECT id, path, substr(path, length(rtrim(path, replace(path, '.', ''))) + 1)
                        AS tail FROM tracks WHERE source = 'local'";

pub fn extension_writable(ext: &str) -> bool {
    WRITABLE_EXTENSIONS.contains(&ext)
}

pub fn extension_breakdown(conn: &Connection) -> rusqlite::Result<Vec<(String, u64)>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {EXT_EXPR} AS ext, COUNT(*) FROM ({EXT_ROWS}) GROUP BY ext"
    ))?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as u64))
    })?;
    rows.collect()
}

pub fn unwritable_ids(conn: &Connection, limit: usize) -> rusqlite::Result<Vec<i64>> {
    let list = WRITABLE_EXTENSIONS
        .iter()
        .map(|ext| format!("'{ext}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut stmt = conn.prepare(&format!(
        "SELECT id FROM ({EXT_ROWS}) WHERE {EXT_EXPR} NOT IN ({list}) LIMIT ?1"
    ))?;
    let rows = stmt.query_map([limit as i64], |row| row.get::<_, i64>(0))?;
    rows.collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Storage {
    pub catalog: u64,
    pub acoustic: u64,
    pub playlists: u64,
    pub history: u64,
    pub genres: u64,
    pub other: u64,
    pub free: u64,
}

impl Storage {
    pub fn used(self) -> u64 {
        self.catalog + self.acoustic + self.playlists + self.history + self.genres + self.other
    }

    pub fn total(self) -> u64 {
        self.used() + self.free
    }
}

pub fn storage_breakdown(conn: &Connection) -> rusqlite::Result<Storage> {
    let mut out = Storage::default();
    let mut stmt = conn.prepare(
        "SELECT COALESCE(m.tbl_name, s.name), SUM(s.pgsize)
         FROM dbstat('main', 1) s
         LEFT JOIN sqlite_master m ON m.type = 'index' AND m.name = s.name
         GROUP BY 1",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(0)?;
        let bytes = row.get::<_, i64>(1)?.max(0) as u64;
        let bucket = match name.as_str() {
            "tracks" | "cue_tracks" | "custom_tags" => &mut out.catalog,
            "embeddings" => &mut out.acoustic,
            "playlists" | "playlist_tracks" | "playlist_folders" | "playlist_places" => {
                &mut out.playlists
            }
            "listens" => &mut out.history,
            "genre_meta" => &mut out.genres,
            _ => &mut out.other,
        };
        *bucket += bytes;
    }
    let page: i64 = conn.pragma_query_value(None, "page_size", |r| r.get(0))?;
    let free: i64 = conn.pragma_query_value(None, "freelist_count", |r| r.get(0))?;
    out.free = (page.max(0) * free.max(0)) as u64;
    Ok(out)
}
