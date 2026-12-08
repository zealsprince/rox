-- The schema rox 1.36.4 leaves a library at, step 31, as SQLite stores it. Never edit it:
-- a change to the schema is a new step after it.
CREATE TABLE listens (
            id        INTEGER PRIMARY KEY,
            track_id  INTEGER NOT NULL,
            played_at INTEGER NOT NULL,
            title     TEXT NOT NULL,
            artist    TEXT NOT NULL,
            album     TEXT NOT NULL,
            genre     TEXT NOT NULL
        , path TEXT NOT NULL DEFAULT '', origin TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT 'local');
CREATE INDEX listens_track ON listens (track_id);
CREATE INDEX listens_played ON listens (played_at);
CREATE TABLE playlists (
            id        INTEGER PRIMARY KEY,
            name      TEXT NOT NULL,
            created   INTEGER NOT NULL,
            updated   INTEGER NOT NULL,
            favourite INTEGER NOT NULL DEFAULT 0
        , kind INTEGER NOT NULL DEFAULT 0, definition TEXT);
CREATE TABLE playlist_tracks (
            id          INTEGER PRIMARY KEY,
            playlist_id INTEGER NOT NULL,
            track_id    INTEGER NOT NULL,
            position    INTEGER NOT NULL,
            title       TEXT NOT NULL,
            artist      TEXT NOT NULL,
            album       TEXT NOT NULL
        , path TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT 'local');
CREATE INDEX playlist_tracks_list
            ON playlist_tracks (playlist_id, position);
CREATE TABLE genre_meta (
            name      TEXT PRIMARY KEY,
            fold_into TEXT NOT NULL DEFAULT '',
            display   TEXT NOT NULL DEFAULT '',
            art       TEXT NOT NULL DEFAULT ''
        );
CREATE TABLE embeddings (
            track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
            model    TEXT NOT NULL,
            dim      INTEGER NOT NULL,
            vec      BLOB NOT NULL,
            PRIMARY KEY (track_id, model)
        );
CREATE INDEX embeddings_model ON embeddings (model);
CREATE TABLE "tracks" (
                    id            INTEGER PRIMARY KEY,
                    source        TEXT NOT NULL DEFAULT 'local',
                    path          TEXT NOT NULL,
                    sub           INTEGER NOT NULL DEFAULT 0,
                    title         TEXT NOT NULL,
                    artist        TEXT NOT NULL,
                    album_artist  TEXT NOT NULL DEFAULT '',
                    album         TEXT NOT NULL,
                    genre         TEXT NOT NULL,
                    year          INTEGER NOT NULL,
                    disc_no       INTEGER NOT NULL DEFAULT 0,
                    track_no      INTEGER NOT NULL,
                    duration_ms   INTEGER NOT NULL,
                    codec         TEXT NOT NULL DEFAULT '',
                    bitrate       INTEGER NOT NULL DEFAULT 0,
                    sample_rate   INTEGER NOT NULL DEFAULT 0,
                    bit_depth     INTEGER NOT NULL DEFAULT 0,
                    rating        INTEGER NOT NULL DEFAULT 0,
                    added         INTEGER NOT NULL DEFAULT 0,
                    size          INTEGER NOT NULL,
                    mtime         INTEGER NOT NULL,
                    rg_track_gain REAL,
                    rg_track_peak REAL,
                    rg_album_gain REAL,
                    rg_album_peak REAL,
                    rg_source     INTEGER, bpm REAL, bpm_source INTEGER, title_sort TEXT NOT NULL DEFAULT '', artist_sort TEXT NOT NULL DEFAULT '', album_artist_sort TEXT NOT NULL DEFAULT '', album_sort TEXT NOT NULL DEFAULT '', remote_url TEXT NOT NULL DEFAULT '', remote_live INTEGER NOT NULL DEFAULT 0, comment TEXT NOT NULL DEFAULT '', month INTEGER NOT NULL DEFAULT 0, day INTEGER NOT NULL DEFAULT 0, album_artist_settled INTEGER NOT NULL DEFAULT 0, recording_id TEXT NOT NULL DEFAULT '', isrc TEXT NOT NULL DEFAULT '', recording_source INTEGER NOT NULL DEFAULT 0,
                    UNIQUE (source, path, sub)
                );
CREATE TABLE cue_tracks (
                    track_id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
                    cue_path TEXT NOT NULL,
                    start_ms INTEGER NOT NULL,
                    end_ms   INTEGER
                );
CREATE INDEX idx_tracks_tags ON tracks (title, artist, album);
CREATE INDEX idx_tracks_rg_source ON tracks (rg_source);
CREATE TABLE artist_meta (
            name      TEXT PRIMARY KEY,
            sort_name TEXT NOT NULL,
            source    TEXT NOT NULL,
            fetched   INTEGER NOT NULL
        );
CREATE TABLE album_meta (
            name      TEXT PRIMARY KEY,
            sort_name TEXT NOT NULL,
            source    TEXT NOT NULL,
            fetched   INTEGER NOT NULL
        );
CREATE TABLE track_meta (
            track_id   INTEGER PRIMARY KEY,
            title_sort TEXT NOT NULL,
            source     TEXT NOT NULL,
            fetched    INTEGER NOT NULL
        );
CREATE TABLE bookmarks (
            id          INTEGER PRIMARY KEY,
            track_id    INTEGER NOT NULL,
            position_ms INTEGER NOT NULL,
            name        TEXT NOT NULL DEFAULT '',
            color       TEXT NOT NULL DEFAULT '',
            created     INTEGER NOT NULL,
            path        TEXT NOT NULL DEFAULT ''
        );
CREATE INDEX bookmarks_track ON bookmarks (track_id, position_ms);
CREATE INDEX listens_track_played ON listens (track_id, played_at);
CREATE TABLE source_members (
            source     TEXT NOT NULL,
            collection TEXT NOT NULL,
            path       TEXT NOT NULL,
            position   INTEGER NOT NULL,
            PRIMARY KEY (source, collection, path)
        );
CREATE INDEX source_members_path ON source_members (source, path);
CREATE TABLE source_saved (
            source   TEXT NOT NULL,
            path     TEXT NOT NULL,
            saved_at INTEGER NOT NULL,
            PRIMARY KEY (source, path)
        );
CREATE TABLE source_go_to (
            source TEXT NOT NULL,
            path   TEXT NOT NULL,
            go_to  TEXT NOT NULL,
            PRIMARY KEY (source, path)
        );
CREATE TABLE source_resync (
            source     TEXT NOT NULL,
            collection TEXT NOT NULL,
            PRIMARY KEY (source, collection)
        );
CREATE INDEX idx_tracks_recording_id
             ON tracks (recording_id) WHERE recording_id <> '';
CREATE INDEX idx_tracks_isrc ON tracks (isrc) WHERE isrc <> '';
CREATE INDEX idx_tracks_twin
             ON tracks (title COLLATE NOCASE, artist COLLATE NOCASE);
CREATE TABLE track_links (
             track_id INTEGER PRIMARY KEY,
             group_id INTEGER NOT NULL,
             source   TEXT NOT NULL DEFAULT '',
             path     TEXT NOT NULL DEFAULT ''
         );
CREATE INDEX idx_track_links_group ON track_links (group_id);
