//! Where a long track was left, so the next play of it can start there.

use rusqlite::{Connection, OptionalExtension, params};

/// No foreign key, like bookmarks. The length is kept because SQLite can hand a deleted track's
/// id to a new one, and a point is only good for the track it was taken on.
pub(crate) const SCHEMA: &str = "CREATE TABLE resume_points (
            track_id    INTEGER PRIMARY KEY,
            position_ms INTEGER NOT NULL,
            duration_ms INTEGER NOT NULL,
            updated     INTEGER NOT NULL
        );";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub position_ms: u32,
    pub duration_ms: u32,
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn set(conn: &Connection, track_id: i64, point: Point) -> rusqlite::Result<()> {
    conn.prepare_cached(
        "INSERT INTO resume_points (track_id, position_ms, duration_ms, updated)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (track_id) DO UPDATE SET
            position_ms = excluded.position_ms,
            duration_ms = excluded.duration_ms,
            updated = excluded.updated",
    )?
    .execute(params![
        track_id,
        point.position_ms as i64,
        point.duration_ms as i64,
        now_secs()
    ])?;
    Ok(())
}

pub fn get(conn: &Connection, track_id: i64) -> rusqlite::Result<Option<Point>> {
    conn.prepare_cached("SELECT position_ms, duration_ms FROM resume_points WHERE track_id = ?1")?
        .query_row([track_id], |row| {
            Ok(Point {
                position_ms: row.get::<_, i64>(0)?.max(0) as u32,
                duration_ms: row.get::<_, i64>(1)?.max(0) as u32,
            })
        })
        .optional()
}

pub fn clear(conn: &Connection, track_id: i64) -> rusqlite::Result<()> {
    conn.prepare_cached("DELETE FROM resume_points WHERE track_id = ?1")?
        .execute([track_id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::store::init_schema(&conn).unwrap();
        conn
    }

    #[test]
    fn a_point_reads_back_and_a_later_one_replaces_it() {
        let conn = library();
        assert_eq!(get(&conn, 7).unwrap(), None);

        let first = Point {
            position_ms: 3_600_000,
            duration_ms: 7_200_000,
        };
        set(&conn, 7, first).unwrap();
        assert_eq!(get(&conn, 7).unwrap(), Some(first));

        let later = Point {
            position_ms: 5_400_000,
            ..first
        };
        set(&conn, 7, later).unwrap();
        assert_eq!(get(&conn, 7).unwrap(), Some(later));
        assert_eq!(get(&conn, 8).unwrap(), None, "one track's point is its own");
    }

    #[test]
    fn a_cleared_point_is_gone_and_clearing_nothing_is_fine() {
        let conn = library();
        let point = Point {
            position_ms: 60_000,
            duration_ms: 3_600_000,
        };
        set(&conn, 7, point).unwrap();

        clear(&conn, 7).unwrap();
        assert_eq!(get(&conn, 7).unwrap(), None);

        clear(&conn, 7).unwrap();
    }
}
