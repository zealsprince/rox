# Library

How the library service is built: the SQLite store, the columnar projection it loads
into, the scanner that fills it, and the sequence that keeps store and projection
consistent. This makes the library contract from
[components](../02-architecture/02-components.md#library-service) concrete, within the
calls made in [ADR 5](../02-architecture/decisions/05-adr-library-store.md) (SQLite
source of truth plus an in-memory projection) and
[ADR 6](../02-architecture/decisions/06-adr-search.md) (in-memory substring search).
The shape was measured at 10 million tracks in
[research 02](../0R-research/02-library-scale.md); the numbers cited below are from
that run. Version-sensitive: the store is rusqlite 0.34 with bundled SQLite, tag reads
are lofty 0.24, the parallel scans are rayon, the title finder is memchr's memmem.

## The store

One database at `data_dir/rox/library.db` (so `~/.local/share/rox/library.db` on
Linux), opened in WAL mode with `synchronous = NORMAL`. WAL matters here: it gives
concurrent readers, which the sharded projection load depends on. The catalog is
one table, with the listens (ADR 11), playlists (ADR 16), and genre opinions in the
same database:

```sql
CREATE TABLE IF NOT EXISTS tracks (
    id            INTEGER PRIMARY KEY,
    source        TEXT NOT NULL DEFAULT 'local',
    path          TEXT NOT NULL,
    title         TEXT NOT NULL,
    artist        TEXT NOT NULL,
    album_artist  TEXT NOT NULL DEFAULT '',
    album_artist_settled INTEGER NOT NULL DEFAULT 0,  -- 1 where the folder compilation rule set it
    album         TEXT NOT NULL,
    genre         TEXT NOT NULL,
    year          INTEGER NOT NULL,
    month         INTEGER NOT NULL DEFAULT 0,   -- the date tag past the year, 0 where it stops
    day           INTEGER NOT NULL DEFAULT 0,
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
    rg_track_gain REAL, rg_track_peak REAL,
    rg_album_gain REAL, rg_album_peak REAL,
    rg_source     INTEGER,
    UNIQUE (source, path)
);
```

- `id` is the SQLite rowid and the durable track identity. The projection stores it
  as `db_id`, and playback resolves it back to a path through `paths_for`.
- Identity is source-qualified per the components contract: `(source, path)` is
  unique, `local` is the first source, and a streaming extension adds rows under its
  own source string instead of forcing a migration.
- The write path is `insert_batch`: one transaction per batch of rows, with
  `INSERT ... ON CONFLICT (source, path) DO UPDATE` on every column except the key. A
  rescanned file keeps its `id`, so projection `db_id`s and anything built on them (a
  play queue, a selection) stay valid across a rescan.
- `mtime` (seconds since epoch) and `size` are the scanner's change key, read back in
  one pass by `local_files` before a scan.
- The read path is `scan_range`, which streams the projection columns for one rowid
  range in id order. Everything the projection needs comes through it. Paths don't:
  they stay in SQLite until playback asks for them.
- The four ReplayGain columns are nullable rather than defaulted (ADR 19): 0 dB is a
  real measurement, and a column that couldn't tell it from an untagged file would level
  every untagged track to the reference. `rg_source` says which filled them, the file's
  tags or rox's own measurement pass, and the upsert's `KEEPS_MEASURED_GAIN` condition
  is the precedence rule: tags win wherever a file has them, a measurement is kept
  through a rescan that still finds none.
- `rating` and `added` are the app's own, never read from a tag, so neither owes a
  rescan.

Schema changes go through the migration ladder in `migrate`, an ordered slice of steps
over SQLite's `PRAGMA user_version`, each in its own transaction. Step 1 is the
baseline, the old idempotent init with its column probes, so a pre-ladder file converges
to it and stamps 1; every step after that is a clean forward one. Steps are additive by
policy: an older binary pointed at a newer file runs nothing and works against the
columns it knows.

A step adding something the scanner reads out of tags sets `rescan: true`, or the next
scan skips unchanged files and the column stays empty forever. The store runs its
ladder with a hook that resets every `mtime`, and the runner calls it once per batch,
inside the transaction of the first flagged step, so the reset commits with the step
that owes it even if a later step fails. The thumbnail cache's ladder has no hook, and
`migrate::run` panics on a flagged step there rather than let one go unhonoured.

### Playlist undo

Adding, removing, reordering and renaming in a playlist are undoable. `Library` keeps one
stack for every playlist, in the order the edits were made, so Undo in the Playlists
panel takes back the last playlist edit wherever it landed. A step holds only the rows
an edit touched (`playlist_undo::Change`): whole member rows to put back, member ids to
delete, a playlist and position per member, or a name. Rows come back with their member
ids, so a later step never names an id a re-add renumbered. Applying a step is one
transaction that first checks the rows are the ones it was made against: an edit made
outside the stack (a heart toggle on favourites, a deleted playlist, a server sync)
leaves it stale, and it's refused whole and dropped for the step under it. Deleting a
playlist asks first, isn't undoable, and drops that playlist's steps. A smart playlist's
rules aren't on the stack; its rename is, since the dialog saves through the same rename.
The heart is its own toggle and stays off the stack. The stack is session-only and
holds 200 steps.

### Listens over time

The Stats window's chart counts listens between bar edges it places itself
(`listens::histogram`), one indexed count per bar. Edges sit on the local clock: a day
bar runs from one local midnight to the next, a week bar is seven local days, the Week
range's bars are quarter days from 00:00, and All steps whole days from the day of the
first listen. The edges step the wall clock, so a day bar is 23 or 25 hours long across a
daylight saving change and still starts at midnight. The last bar holds the present and
ends past it. Picking a day bar opens that local day in 24 bars, which add up to it.

## The projection

The read model per ADR 5, columnar rather than a vector of row structs. Every column
is one flat array indexed by row:

```rust
pub struct Projection {
    pub fold: bool,             // whether the symbols interned case-folded
    pub db_id: Vec<i64>,        // SQLite rowid per row
    pub title: Arena,           // contiguous bytes + offset table
    pub title_lower: Arena,     // lowercased copy for case-folded search
    pub artist: Vec<u32>,       // symbol into artists
    pub album_artist: Vec<u32>,
    pub album: Vec<u32>,        // symbol into albums
    pub genre: Vec<u32>,        // symbol into genres
    pub codec: Vec<u32>,
    pub folder: Vec<u32>,       // parent directory, interned like the rest
    comment: Option<Vec<u32>>,  // symbol into comments, None when no row has one
    pub year: Vec<u16>,
    pub month: Vec<u8>,         // display only, the date column
    pub day: Vec<u8>,
    pub disc_no: Vec<u16>,
    pub track_no: Vec<u16>,
    pub duration_ms: Vec<u32>,
    pub bitrate_kbps: Vec<u16>,
    pub sample_rate_hz: Vec<u32>,
    pub bit_depth: Vec<u8>,
    pub added: Vec<i64>,
    pub track_gain: Vec<i16>,   // ReplayGain in centi-dB, i16::MIN for untagged
    pub album_gain: Vec<i16>,
    pub rating: Vec<AtomicU8>,  // written in place, no reload to rate a track
    pub plays: Vec<AtomicU32>,  // the listens table's per-track count, same reason
    pub last_played: Vec<AtomicU32>, // unix seconds of the latest listen, 0 for never
    pub artists: SymTable,      // symbol -> string, plus lowercase copy
    pub album_artists: SymTable,
    pub albums: SymTable,
    pub genres: SymTable,
    pub codecs: SymTable,
    pub folders: SymTable,
    pub comments: SymTable,     // the empty string alone while `comment` is None
    // plus per-table rank arrays and the distinct artist/album lists, all
    // OnceLock: the projection is immutable once loaded, so memoizing is safe.
}
```

- **Arena**: one `String` buffer plus a `Vec<u32>` of offsets, one per row boundary.
  `get(i)` is a slice, never an allocation. Titles are the one field too distinct to
  intern, so they get the arena instead of millions of heap `String`s. The lowercase
  copy is folded per character at build time so search never lowercases at query time.
- **Interning**: artist, album artist, album, genre, codec, and folder all repeat
  heavily, so each interns to a `u32` symbol through a hash map during load. The
  finished `SymTable` is the symbol table plus a lowercase copy of every entry, built in
  parallel. Symbol tables run a
  hundredth the row count or less, which makes search and sort cheap.
- **Comment**: the file's standard comment interns like genre even though it's free
  text. Forty-byte comments as a per-row arena plus its folded copy would come to about
  880 MB at 10M tracks, more than the rest of the projection. A library with no comments
  pays nothing for the column: it's only allocated when at least one row has one. Search
  reaches it through the `comment:` pin alone, and the filter facet splits it on commas
  and semicolons so a "P_dnb, P_chill" comment counts as two items.
- **Composer**: interns, allocates and searches like the comment, through the
  `composer:` pin alone, so a smart playlist's bare words match what they matched before
  the column existed. The scanner joins several composers with "; ", and a composer's
  own name can hold commas, so the filter facet splits it on semicolons alone.
- **ReplayGain**: the two gains are stored in the projection so the library's Gain
  column can draw and sort without a query per row, packed to hundredths of a dB in an
  `i16` since every real gain falls inside the +-40 dB the engine acts on. `i16::MIN` is
  untagged, which also sorts it ahead of every real value. The peaks stay in SQLite:
  they bound playback and nothing browsing reads them. `gain_db(row, album_first)`
  applies the leveling mode's pick and its fallback, the same one the engine levels
  by, so the column and playback never disagree about which figure a track has.
- **Resolve**: the UI renders through `resolve(row) -> RowView`, which borrows title,
  artist, and album straight out of the arena and tables. Resolving a visible window
  is O(visible), microseconds at any library size.
- The whole thing costs about 70 MB of heap per million tracks, so tens of MB at the
  100k scale ADR 5 was sized against.

Views over the projection are `Vec<u32>` of row indices: the canonical browse order,
a search result, a filter result. The projection itself never reorders.

## Search, filter, and sort

Search is the ADR 6 first stage: case-folded substring over title, artist, album, and
genre, entirely in memory.

1. The query is lowercased once.
2. Each symbol table is matched whole, in parallel, producing a hit mask per table.
   That covers artist, album, and genre for every row at symbol-table cost.
3. The row scan then does three mask lookups plus one memmem over the row's
   lowercased title, split across cores in fixed 65,536-row chunks. Chunk order keeps
   results in row order without a sort.

Worst case measured at 10M tracks is 31 ms (a single character matching 9.7M rows);
typical queries are under 20 ms and scale down linearly with library size.

Filters use the same chunked scan with integer predicates: genre resolves the string
to its symbol once and compares `u32`s, year range compares `u16`s. Both are
single-digit milliseconds at 10M.

Sorts never compare strings when a symbol exists: `ranks` precomputes each table's rank
per symbol (sort the symbols once on their sort names, digits read as numbers, and
invert to a rank array), so the canonical artist, album, track-number order sorts ten
million rows on a `(u32, u32, u16)` key, 250 ms at 10M. A symbol with no name has the
highest rank, and the canonical order places it through `Projection::place`: before
every name, or after them all where the library's `nameless_last` setting is on. An
artist's tracks with no album come before or after that artist's albums by the same
setting. An `Order` sorts rows on each of its keys in turn and compares the
canonical key where they tie. Title has no symbols and compares arena strings. A
release date is one integer packed from year, month and day. A value a row doesn't have
sorts last in both directions. All sorts are parallel unstable sorts producing a fresh
index vector.

Units are cut from the canonical order into `order::Index`, which the catalog builds on
first use after the projection or the order changes. A `Cut` names the gathering:
albums, album artists, track artists, whole genre tags, single genres, years or
composers. Each cut is made the first time a panel asks for it and holds each unit's
rows, earliest date, latest arrival, length and album count. A single genre or a
composer can hold a track that another unit holds too, and a unit's figures count every
track under it. A list of units in name order has its nameless one first, or last where
`nameless_last` is on. A sort of units compares one number per unit and key. Plays, the latest listen and
ratings are added up from the projection's atomics at each sort.

`Units::head` gives the first units under an order, each with its name and its value
under the order's keys, and `order::head_rows` does the same for tracks. Both pick the
first few out of the list in one pass and sort only those. On a library of 60,000 tracks
in 2,627 albums, a release build reads the first 13 albums in about 10 microseconds, or
about 90 for an order by plays, last play or rating, and the first 13 tracks in 0.6 to 2
milliseconds.

A list of tracks under headings is built from a cut (`view::Grouping`). The groups run
in their own order, each one whole under its heading, and each group's tracks run in the
tracks' order. A search or a filter narrows the tracks a group shows, and the group
stays where the whole unit sorts. Headings fold while no search is typed. A sort by
likeness to the playing track lists the tracks flat.

Headings by artist come from their own cut, `Cut::ArtistHeading`. It gathers album
artists whose names read the same by their letters and digits alone, case and accents
folded, so "Alpha; Beta", "alpha, beta" and "Alpha/Beta" share one heading. The heading
is named by the first of those in name order, spelled as its tag has it, and every track
keeps its own spelling. A name with no letter or digit, such as "!!!", gets a heading of
its own. `Cut::Artist` keeps every spelling apart, so an artist grid and a filter column
list each one on its own, and a pick there filters by that spelling.

## The scan pipeline

`scanner::scan(conn, root)` is blocking and runs on the background executor. The
pipeline, per ADR 4's single metadata layer:

1. Load the change key map: every local path with its stored `(mtime, size)`.
2. Walk `root` recursively, keeping files whose extension is in `scanner::EXTENSIONS`
   (flac, mp3, wav, ogg, oga, opus, m4a, m4b, aac, aif, aiff, aifc, mka, caf,
   case-insensitive, the one list an external open uses too), and sort the list so scan
   order is deterministic.
3. Per file: stat it, and if `(mtime, size)` matches the stored row, skip it without
   opening the file. That's why a rescan of an unchanged library is cheap.
4. Otherwise read tags through lofty, wrapped in `catch_unwind`: a malformed file
   that errors or panics the parser costs that one file its tags, never the scan.
   Title falls back to the filename stem if the tag is missing or empty; a file whose
   tags won't read at all is still indexed under its filename with empty fields,
   so the library never silently loses a playable file.
5. Upsert in batches of 512 rows, one transaction each.

A root that won't list, or one that lists empty while the library holds tracks under
it, is unreachable (`scanner::root_unreachable`). That's how an unplugged drive or an
unmounted mount point looks, and the scan leaves every row under it alone, cue tracks
included, and counts it in `unreachable`. A cue cleanup only ever touches images under
the root being scanned. The watcher can't delete them either: an unmount reaches inotify
as `IN_UNMOUNT` and `IN_IGNORED`, which notify passes on as no event at all, and a
removal only applies to a path strictly inside a root.

The scan returns a `ScanSummary` (`indexed`, `unchanged`, `untagged`) for the status
line. Tag fields read: title, artist, album artist, album, genre, date (the year, with the
month and day when the tag has them, in any order a tagger writes), disc
and track number, rating (FMPS exact, POPM stars), and the four ReplayGain values, all
from the primary (or first) tag. Multi-value genres join on the `"; "` convention
`rox_library::genre` owns, so a list makes the round trip through one column intact.
Duration, codec, bitrate, sample rate, and bit depth come off the parsed stream
properties rather than any tag, so an untagged file still reports what it is.

## Cold open

Cold open is a projection load with no scan in front of it: open the database, run
`init_schema` (pure `CREATE IF NOT EXISTS`, so first launch and every launch take the
same path), then build the projection on the background executor while the UI stays
live behind a loading status.

The load is sharded, one reader per core (`available_parallelism`):

1. One connection reads `MAX(id)` and the rowid space splits into equal ranges.
2. One thread per shard opens its own connection and streams its range through
   `scan_range` into a shard-local builder with shard-local interners. WAL lets the
   readers run concurrently.
3. Shards merge: each shard's symbol table is re-interned into a global table once
   (a `u32` remap array per shard), symbol columns rewrite through the remap, arenas
   append with offsets rebased, plain columns concatenate.

Measured, this is the difference between 7.1 s serial and 1.9 s sharded to first
paint at 10M tracks, 711 ms against 259 ms at 1M; at 100k both shapes are tens of
milliseconds. The canonical artist, album, track order is built in the same
background task, so the UI receives projection and order together and paints once.

## Rescan and swap

The projection is rebuilt from SQLite and swapped whole on every scan, reload,
removal, and prune. That's the consistency mechanism between store and projection;
the watch patch below is the one path that changes a projection without a rebuild,
and it exists only to reach the same state cheaper.

```
 folder walk + lofty tags           SQLite (WAL)                  projection (RAM)
 ────────────────────────           ────────────                  ────────────────
 scanner ──batched upserts──▶ tracks table ──sharded readers──▶ columnar arrays + symbols
                                     ▲                                 │
 paths_for(db_ids) ◀─────────────────┘                                 ▼
 (play resolution, UI conn)                              order / search / filter views
```

The sequence, driven by the library panel in `crates/rox-panels/src/library.rs`:

1. The panel marks itself busy and spawns one background task.
2. On the background executor: if a scan root was given, open a connection and run
   the scan to completion; then load the projection sharded and build the canonical
   order. Scans and loads always open their own connections; the UI-side connection
   is never lent out.
3. Back on the UI thread, `Arc<Projection>`, the order, and the view swap in one
   update. The previous projection stays alive until the last in-flight render drops
   its `Arc`, then frees.

A scan also swaps in interim projections while it runs (`refresh_during_scan`): once a
second until the first batch of 512 files is committed, then 15 seconds later and every
30 after that, so a first scan fills the panels as it goes. Each batch is one
transaction, so an interim projection holds whole batches, never part of one. Because
upserts keep rowids, identity is preserved across the swap: a queue built against the
old projection still resolves. The view re-derives on every search keystroke. An empty
query shares the canonical order's `Arc`, and a non-empty one allocates a fresh hit
vector.

Until a projection holds tracks, `Library::phase` says why it's empty: `Loading` while a
load or another job runs, `Scanning` with the files read and the total while a scan
runs (the total stays 0 while the walk is still listing), and `Empty` only once the
library is loaded and idle, split by whether any library folder is set. The library
panels pick their spinner or folder prompt from it (see the panels doc).

## Watch patches

A filesystem watch event or a reindex is the one place the projection changes
without a rebuild. The sync collects the ids it touched while the store
connection is open (a rename reads its ids before the move, a prune before the
delete), reads those rows back through the same shard builder a full load uses,
appends them to the live projection, and tombstones the rows they replace; a
removal is a tombstone alone. The canonical order takes the new rows at their
sorted position and drops the dead ones, and the id-to-row map is patched in
place. Search, filter, sort, and every scan inside the projection skip
tombstones, so a view never hands one out. Code that walks a column by index
checks `is_dead` itself. `live_len` is the count a browse sees, while `len` stays
the physical row bound.

Tombstones accumulate until the next full rebuild. The catalog stops patching
and rebuilds instead once dead rows pass a tenth of the projection, or when a
single event touches more than a few thousand rows, since the patch reads its
rows one primary-key lookup at a time. Two things a patch doesn't reproduce
until that rebuild: the display casing of a value that already had a symbol
stays whatever the last build's vote chose, and a symbol whose rows have all
died is still in its table. Measured on the generated 1M-track store, a
single-row upsert or remove costs about a tenth of a millisecond against a
350 ms rebuild (see the benchmarks in
[research 02](../0R-research/02-library-scale.md)).

Playback resolution is the projection-to-store hop: double-clicking a row queues
it and up to 999 rows behind it in view order, mapping view rows to `db_id`s and
`db_id`s to paths through `paths_for` on the library's UI-side connection. Ids that no
longer resolve drop out of the queue. Single clicks publish the selected rows as
`db_id`s to the app-wide selection entity, and panels showing the selection resolve
those ids back through the same hop. Cover cells take it too: the thumbnail cache keys
on the path, so a surface resolves each newly painted row once and keeps the answer in
a memo that lives as long as its view and clears when a new projection lands.

## Linked recordings

Tracks on different releases that are the same recording can be linked, and then share one
rating, one heart, one lyrics sheet and one play count
([ADR 40](../02-architecture/decisions/40-adr-linked-recordings.md)). A link is made three
ways:

| Way | When |
| --- | --- |
| Link matching recordings, on the Library settings page, off by default | When the library loads, scans or re-reads a file, local files that carry the same MusicBrainz recording id or the same ISRC are linked (`links::settle`) |
| Link in the duplicates window | One click on a set whose copies are on different albums, never on its own |
| Link as Same Recording in a track's menu | On two to eight selected tracks |

Unlink Recording in the same menu takes a track out of its group. It's kept apart from then
on, so the next scan doesn't link it back, and linking it by hand puts it in a group again.
A track keeps the rating and the heart it had while linked.

`track_links` holds a row per linked track with its group's number, and 0 for a track the
user unlinked. A group's members come back original first (`links::members`): a track under
its own artist before one under Various Artists, then the earliest year, then the row the
library has held longest. Each kind of shared value uses the group its own way:

| Shared | How |
| --- | --- |
| Rating | Copied to every member's row, and to its file through the rating write queue. A new group takes the first rating set, original first |
| Heart | Copied to every member, so Favourites lists each copy. One heart in a new group hearts them all |
| Play count, last played | Summed, or the latest, as they're read (`fold_counts`, `fold_last_played`). The listens stay on the track that played |
| Lyrics | One sheet, read and saved under the first local member that has a sidecar or a store entry, else the original (`shared_subject`) |

The metadata panel's Linked recordings field lists a track's group and marks the original.

A row also keeps its track's source and path. When a rescan gives a file a new id, the link
moves to it (`links::reattach`).

A file with neither id can be looked up. Recording lookup, in the Tasks window, fingerprints
it and asks AcoustID, one request a file. It asks only about a file that shares its title
and artist with a track on another album, and not again after a miss. The answer goes on
the library row and never in the file. It needs Link matching recordings on and an AcoustID
application key on the Providers page (`rox/src/recordings_job.rs`).

## Lyrics sheets

A track's sheet comes from the first home that has one: the No Lyrics mark, then a
sidecar (`.xlrc`, `.lrc`, `.txt` beside the file, in that order), then rox's store
(`<hash>.lrc` in the lyrics folder), then the file's lyrics tag. `lyrics::load` returns
it with the home it came from, and `lyrics::home` points a save back at that home, so an
edit or an Apply replaces what the panel shows. A track with no sheet saves to the home
picked on the Providers settings page, Store by default.

A sidecar sheet that LRC can't carry, by the same `is_xlrc` test the parser answers, is
written to an `.xlrc` beside the track (`sidecar_path`). The `.lrc` or `.txt` it was found
in is left untouched, so other players keep a file they can read, and since `.xlrc` is
read first the new file is the sheet from then on. A sheet that stays plain LRC saves back
to the file it came from. The store and the tag take XLRC text as they take LRC, under the
same `<hash>.lrc` name and the same tag.

One parser reads LRC, enhanced LRC and [XLRC](https://github.com/Boof2015/xlrc) 0.1-draft
(`parse_sheet`, with the XLRC grammar helpers in `lyrics/xlrc.rs`). It keeps:

| XLRC feature | Read into | Shown |
| --- | --- | --- |
| `[ti]`, `[ar]`, `[al]`, `[length]`, `[by]`, `[xlrc]`, unknown keys | `Meta` | Not shown |
| `[offset:±ms]` | Applied to line and word times | Shifts every stamp |
| `[lang]`, `[langs]` | `Meta`, and the order of `Lyrics::languages` | The Translation menu lists them |
| `[mm:ss.xx]` lines, repeated stamps | `Line`, one per stamp, sorted by time | As before |
| Blank timed lines | An instrumental `Line` with no text | The rest mark |
| `<mm:ss.xx>` word stamps | `Line::words` | Fill or Build read head |
| `[>lang]` translation rows | `Line::translations` | A smaller dim row under the line |
| `kanji[kana]` furigana | `Line::ruby`, byte ranges into the text | Small readings over the base |
| `[v:label]` voices | `Line::voice` | A tint per voice when two or more sing |

Malformed input never stops a parse. Each problem becomes a `Warning` with the reference
parser's code and the row it sits on, and the text around it is kept as words. The
editor saves the text as typed, so a round trip keeps everything the file held,
including headers rox doesn't use.

Where the reference and the spec leave room, rox picks:

- Headers count anywhere in the sheet, since LRC files put `[offset]` and `[ti]` lower
  down.
- `[offset]` takes decimals, and the first valid one wins.
- Repeated line stamps clone the line and shift its word stamps by the same gap.
- Whitespace may sit between leading stamps. A bracket after them that isn't a time or
  a voice stays in the words, so `[Chorus]` shows.
- A reading attaches to the kanji run before it, bounded by the last word stamp, so a
  word stamp splits a compound.
- A translation row carrying `[v:...]` drops the label with a warning, since a
  translation follows its line's voice.
- Translation text is trimmed, and a header or a stray row ends a translation block.
- An untimed sheet stays plain lines: readings and translations need a timed line to
  attach to.

The panel lays a line with readings out as a row of pieces, each a reading over its
base, so the readings ride the wrap with their text (`ruby_runs`,
`rox-panels/src/lyrics.rs`). Plain text between readings breaks per word, or per
character in CJK scripts. GPUI has no ruby layout, and this keeps every base on one
baseline at the cost of kerning across a piece edge. Readings and translations each drop out
where the panel is too short to hold a whole row with them. The one-line face shows the
base text alone.

### The editor

Edit Lyrics (`rox/src/lyrics/edit.rs`) is a text input over the sheet as typed, with
tools that write the XLRC for the user. Each tool builds the new text with a pure helper
in `lyrics/authoring.rs` and hands the input one splice over the span that changed, so
every tool edit lands in the undo history and the view stays where it was.

| Tool | Writes | Then |
| --- | --- | --- |
| Stamp, Shift+Enter | `[mm:ss.xx]` on the cursor's line, replacing a leading stamp | The next lyric line |
| Stamp Word, Alt+Enter | `<mm:ss.xx>` before the line's next unstamped word, and a line stamp if it has none | The next word, or the next line after the last |
| Translation | The `[>lang]` row under the lyric line, added, replaced, or removed when empty. A new language joins an existing `[langs]` | The next lyric line |
| Reading | `kanji[kana]` on the selected kanji, or the run beside the cursor | The next kanji without a reading |
| Voice | `[v:label]` after the stamps of the cursor's line or every selected line, or no voice | The next lyric line |
| Details | `ti`, `ar`, `al`, `length`, `by`, `lang` in place or at the top. `langs` follows the translations, and `xlrc:0.1` joins once the sheet uses XLRC | Stays put |
| Clear | Word stamps alone, or every stamp | Stays put |
| Offset | Every stamp shifted by the step | Stays put |

Stamp and Translation skip translation rows and headers, so tapping down an XLRC sheet
touches lyric lines only. A blank row still takes a stamp, which is how a gap gets its
rest mark. A word is a run between spaces. Japanese with kana also breaks where kanji
follow kana, and a reading rides with its kanji. Chinese without kana breaks per
character.

The stamp buttons sit in the section header beside the offset nudge, and the other tools
open one at a time in a panel over the sheet. Details fills from the track's tags on
request, writes nothing until Apply, and closes once applied. The Translation tool starts
on a language the sheet already carries, or else on rox's own language when the song
isn't sung in it.

Both stamps read the song clock the Lyrics panel follows (`song_clock` over
`NowPlaying::position_secs`), so a stamp lands where the panel will light the line. That
clock counts frames as the output callback takes them, which leaves the decode read-ahead
out of it. It leads what's audible by about one device period plus the hardware's
latency and steps once per callback. Each tap reads it fresh, so the error doesn't build
up over a song. Reaction time and output latency push every stamp late by about the same
amount, which the offset nudge takes off all of them at once.

The sheet's warnings show in plain words. Each warned row is underlined with its message
on hover, and a strip under the sheet names the first warning from the cursor down, with
a step to the next. A sheet with no times hides untimed-line and stray-translation
warnings, since that's every row of a plain sheet. Every warning takes the input's
Warning style, because rox's theme lends the Info style its accent and the two clash. A
plain sheet carrying translations or voices says they show once the lines have times.

The input runs in code-editor mode, because that mode draws diagnostics, and diagnostics
only draw under a highlighter. The vendored gpui-component is built without its language
pack, so every language name resolves to JSON and its highlight query would paint the
digits of each stamp. The editor registers its own language instead: JSON's parser with
an empty query, so the sheet stays uncoloured.

Over the sheet the editor shows the save's home and format: the sidecar's name from
`sidecar_path`, the store, or the lyrics tag. When the save lands in an `.xlrc` beside an
existing `.lrc` or `.txt`, the line says the old file stays.

## Reference

The service is in `crates/rox-library`: `store.rs` (schema, upsert, range reads),
`migrate.rs` (the user_version ladder both databases run), `projection.rs` (arena,
interning, search, sort, sharded load), `scanner.rs` (walk, change key, lofty),
`genre.rs` and `genre_meta.rs` (the multi-value convention, re-exported from the leaf
`rox-genre` crate, and the alias table behind it), `replaygain.rs` (the tag values and
where they came from), `art.rs` (cover art off a track's tags, with a folder image as
the fallback), `playlist_undo.rs` (playlist
undo steps; the stack is `Library::playlist_undo` in `crates/rox-services/src/catalog.rs`).
The app wires it in
`crates/rox-panels/src/library.rs`. The scale harness was `crates/rox-prototype-library`
(git history, commit bd22dc1), which reuses these modules against a generated catalog:
`cargo run -p rox-prototype-library --release -- --tracks 10_000_000` reproduces the
measurements in [research 02](../0R-research/02-library-scale.md).
