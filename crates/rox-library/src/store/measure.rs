use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AlbumToMeasure {
    pub group: Option<u64>,
    pub album_artist: String,
    pub album: String,
    pub paths: Vec<String>,
    pub total: usize,
}

pub fn albums_missing_replaygain(conn: &Connection) -> rusqlite::Result<Vec<AlbumToMeasure>> {
    let mut stmt = conn.prepare(
        "SELECT t.album_artist, t.album, t.path, g.total
         FROM tracks t
         JOIN (SELECT album_artist, album, COUNT(*) AS total FROM tracks
               WHERE source = 'local' GROUP BY album_artist, album) g
           ON g.album_artist = t.album_artist AND g.album = t.album
         WHERE t.source = 'local' AND t.rg_track_gain IS NULL AND t.sub = 0
         ORDER BY t.album_artist, t.album, t.disc_no, t.track_no, t.path",
    )?;
    let mut rows = stmt.query([])?;
    let mut out: Vec<AlbumToMeasure> = Vec::new();
    while let Some(row) = rows.next()? {
        let album_artist: String = row.get(0)?;
        let album: String = row.get(1)?;
        let path: String = row.get(2)?;
        let total = row.get::<_, i64>(3)? as usize;
        let group = crate::hash::album_group(&album_artist, &album);

        let append = group.is_some()
            && out
                .last()
                .is_some_and(|last| last.album_artist == album_artist && last.album == album);
        if append {
            let last = out.last_mut().expect("append implies a last entry");
            last.paths.push(path);
        } else {
            out.push(AlbumToMeasure {
                group,
                album_artist,
                album,
                paths: vec![path],
                total: if group.is_some() { total } else { 1 },
            });
        }
    }
    Ok(out)
}

pub fn set_measured_replaygain(
    conn: &mut Connection,
    measured: &[(&str, crate::replaygain::ReplayGain)],
) -> rusqlite::Result<usize> {
    let tx = super::write_transaction(conn)?;
    let mut written = 0;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE tracks SET
                rg_track_gain = COALESCE(?2, rg_track_gain),
                rg_track_peak = COALESCE(?3, rg_track_peak),
                rg_album_gain = COALESCE(?4, rg_album_gain),
                rg_album_peak = COALESCE(?5, rg_album_peak),
                rg_source = ?6
             WHERE source = 'local' AND path = ?1 AND sub = 0
               AND (rg_source = ?6 OR rg_track_gain IS NULL)",
        )?;
        for (path, gain) in measured {
            written += stmt.execute(rusqlite::params![
                path,
                gain.track_db,
                gain.track_peak,
                gain.album_db,
                gain.album_peak,
                crate::replaygain::Source::Measured.code(),
            ])?;
        }
    }
    tx.commit()?;
    Ok(written)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BpmToMeasure {
    pub id: i64,
    pub path: String,
    pub duration_ms: u32,
    pub sub: u16,
}

pub fn bpm_missing(conn: &Connection, retry_refused: bool) -> rusqlite::Result<Vec<BpmToMeasure>> {
    let mut stmt = conn.prepare(
        "SELECT id, path, duration_ms, sub FROM tracks
         WHERE bpm IS NULL AND source = 'local' AND duration_ms > 0
           AND (?1 OR COALESCE(bpm_source, 0) <> ?2)
         ORDER BY id",
    )?;
    let rows = stmt.query_map(
        rusqlite::params![retry_refused, crate::tempo::Source::Refused.code()],
        |r| {
            Ok(BpmToMeasure {
                id: r.get(0)?,
                path: r.get(1)?,
                duration_ms: r.get::<_, i64>(2)? as u32,
                sub: r.get::<_, i64>(3)? as u16,
            })
        },
    )?;
    rows.collect()
}

pub fn set_refused_bpm(conn: &mut Connection, refused: &[(&str, u16)]) -> rusqlite::Result<usize> {
    let tx = super::write_transaction(conn)?;
    let mut written = 0;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE tracks SET bpm_source = ?3
             WHERE source = 'local' AND path = ?1 AND sub = ?2 AND bpm IS NULL",
        )?;
        for (path, sub) in refused {
            written += stmt.execute(rusqlite::params![
                path,
                sub,
                crate::tempo::Source::Refused.code()
            ])?;
        }
    }
    tx.commit()?;
    Ok(written)
}

pub fn set_measured_bpm(
    conn: &mut Connection,
    measured: &[(&str, u16, f32)],
) -> rusqlite::Result<usize> {
    let tx = super::write_transaction(conn)?;
    let mut written = 0;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE tracks SET bpm = ?3, bpm_source = ?4
             WHERE source = 'local' AND path = ?1 AND sub = ?2
               AND (bpm_source = ?4 OR bpm IS NULL)",
        )?;
        for (path, sub, bpm) in measured {
            let took = stmt.execute(rusqlite::params![
                path,
                sub,
                bpm,
                crate::tempo::Source::Measured.code(),
            ])?;
            if took > 0 {
                crate::embeddings::note_write(&tx);
                written += took;
            }
        }
    }
    tx.commit()?;
    Ok(written)
}

pub fn clear_measured_bpm(conn: &Connection) -> rusqlite::Result<usize> {
    let cleared = conn.execute(
        "UPDATE tracks SET bpm = NULL, bpm_source = NULL
         WHERE source = 'local' AND bpm_source IN (?1, ?2)",
        [
            crate::tempo::Source::Measured.code(),
            crate::tempo::Source::Refused.code(),
        ],
    )?;

    if cleared > 0 {
        crate::embeddings::note_write(conn);
    }
    Ok(cleared)
}

pub fn local_paths(conn: &Connection) -> rusqlite::Result<Vec<(String, u16)>> {
    let mut stmt = conn.prepare(
        "SELECT path, MIN(sub) FROM tracks WHERE source = 'local' GROUP BY path ORDER BY path",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u16)))?;
    rows.collect()
}

pub fn measured_replaygain(
    conn: &Connection,
) -> rusqlite::Result<Vec<(String, u16, crate::replaygain::ReplayGain)>> {
    let mut stmt = conn.prepare(
        "SELECT path, sub, rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak
         FROM tracks
         WHERE source = 'local' AND rg_source = ?1
           AND (rg_track_gain IS NOT NULL OR rg_album_gain IS NOT NULL)
         ORDER BY path",
    )?;
    let rows = stmt.query_map([crate::replaygain::Source::Measured.code()], |r| {
        Ok((
            r.get(0)?,
            r.get::<_, i64>(1)? as u16,
            crate::replaygain::ReplayGain {
                track_db: r.get(2)?,
                track_peak: r.get(3)?,
                album_db: r.get(4)?,
                album_peak: r.get(5)?,
            },
        ))
    })?;
    rows.collect()
}

pub fn measured_bpm(conn: &Connection) -> rusqlite::Result<Vec<(String, u16, f32)>> {
    let mut stmt = conn.prepare(
        "SELECT path, sub, bpm
         FROM tracks
         WHERE source = 'local' AND bpm_source = ?1 AND bpm IS NOT NULL
         ORDER BY path",
    )?;
    let rows = stmt.query_map([crate::tempo::Source::Measured.code()], |r| {
        Ok((
            r.get(0)?,
            r.get::<_, i64>(1)? as u16,
            r.get::<_, f64>(2)? as f32,
        ))
    })?;
    rows.collect()
}

/// Not a measured tempo for a subsong past its image's start: `tempo::estimate` reads the image's top.
pub fn tempo_for_key(
    conn: &Connection,
    source: &str,
    path: &str,
    sub: u16,
) -> rusqlite::Result<Option<f32>> {
    use rusqlite::OptionalExtension as _;

    let found = conn
        .prepare_cached(
            "SELECT t.bpm, t.bpm_source, c.start_ms
             FROM tracks t LEFT JOIN cue_tracks c ON c.track_id = t.id
             WHERE t.source = ?1 AND t.path = ?2 AND t.sub = ?3",
        )?
        .query_row(rusqlite::params![source, path, sub], |r| {
            Ok((
                r.get::<_, Option<f64>>(0)?,
                crate::tempo::Source::from_code(r.get(1)?),
                r.get::<_, Option<i64>>(2)?,
            ))
        })
        .optional()?;
    let Some((Some(bpm), from, start_ms)) = found else {
        return Ok(None);
    };

    let inside_an_image = start_ms.is_some_and(|start| start > 0);
    let trusted = match from {
        crate::tempo::Source::Tags => true,
        crate::tempo::Source::Measured => !inside_an_image,
        crate::tempo::Source::Refused => false,
    };
    let bpm = bpm as f32;

    Ok((trusted
        && bpm.is_finite()
        && (crate::tempo::SLOWEST..=crate::tempo::FASTEST).contains(&bpm))
    .then_some(bpm))
}
