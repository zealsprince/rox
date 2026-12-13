use std::collections::HashSet;
use std::sync::Arc;

use gpui::{Context, Entity};
use rox_library::listens::{self, Cursor, TrackPlays};
use rox_library::order::Order;
use rox_library::playlists;
use rox_library::projection::{
    FilterSet, Projection, Term, TrackFields, parse_query, track_matches,
};
use rox_library::rusqlite::{self, Connection};
use rox_panel_api::library_read::LibraryRead;
use rox_panel_api::order::Among;
use rox_services::catalog::Library;

use super::HistoryView;

/// What one read asks for, taken from the panel so the query runs off the UI thread.
#[derive(Clone)]
pub(super) struct Ask {
    pub view: HistoryView,
    pub query: String,
    pub filter: FilterSet,
    pub fold: bool,
    pub depth: usize,
    /// The order of the never-played list, and the projection it is read from with the
    /// number the library has it under.
    pub order: Order,
    pub projection: Option<Arc<Projection>>,
    pub generation: u64,
}

pub(super) struct Listing {
    pub tracks: Vec<TrackPlays>,
    pub cursor: Option<Cursor>,
    /// Every never-played track's row, from a read of that list.
    pub unheard: Option<Among>,
    /// None when a favourites read asked after this listing has already landed.
    pub favourites: Option<HashSet<i64>>,
}

pub(super) struct Page {
    pub tracks: Vec<TrackPlays>,
    pub cursor: Option<Cursor>,
}

pub(super) fn fits(terms: &[Term], filter: &FilterSet, fold: bool, t: &TrackPlays) -> bool {
    let fields = TrackFields {
        db_id: Some(t.track_id),
        title: &t.title,
        artist: &t.artist,
        album_artist: &t.album_artist,
        album: &t.album,
        genre: &t.genre,
        year: t.year,
        codec: &t.codec,
        path: &t.path,
        source: &t.source,
    };
    track_matches(terms, &fields) && filter.matches(&fields, fold)
}

impl Ask {
    /// Most played groups every listen, and a filtered Recent walks back through all of them
    /// to fill its depth: about 200 ms each on 100,000 listens.
    pub fn read(&self, conn: &Connection) -> rusqlite::Result<Listing> {
        let mut unheard = None;
        let (tracks, cursor) = match self.view {
            HistoryView::Recent => self.recent(conn, Cursor::START, self.depth)?,
            HistoryView::Most => (listens::most_played(conn, self.depth)?, None),
            HistoryView::Never => {
                let projection = self.projection.as_deref();
                let read = listens::never_played(conn, projection, &self.order, self.depth)?;
                unheard = Some(Among {
                    rows: Arc::new(read.rows),
                    generation: self.generation,
                    shown: None,
                });

                (read.tracks, None)
            }
        };

        Ok(Listing {
            tracks,
            cursor,
            unheard,
            favourites: Some(favourites(conn)?),
        })
    }

    pub fn page(&self, conn: &Connection, after: Cursor) -> rusqlite::Result<Page> {
        let (tracks, cursor) = self.recent(conn, after, self.depth)?;
        Ok(Page { tracks, cursor })
    }

    fn recent(
        &self,
        conn: &Connection,
        after: Cursor,
        limit: usize,
    ) -> rusqlite::Result<(Vec<TrackPlays>, Option<Cursor>)> {
        let terms = parse_query(&self.query);
        listens::recent_page(conn, after, limit, |t| {
            fits(&terms, &self.filter, self.fold, t)
        })
    }
}

fn favourites(conn: &Connection) -> rusqlite::Result<HashSet<i64>> {
    Ok(playlists::favourite_track_ids(conn)?.into_iter().collect())
}

/// A view that shows a history listing and lands the reads below.
pub(super) trait Listed: Sized + 'static {
    fn reads(&mut self) -> &mut Reads;
    fn land(&mut self, listing: Listing, cx: &mut Context<Self>);
    fn land_page(&mut self, page: Page, cx: &mut Context<Self>);
    fn land_favourites(&mut self, favourites: HashSet<i64>, cx: &mut Context<Self>);
}

/// The listing's reads. Each refresh starts a new listing: a read or a page asked for under an
/// older one lands nothing, so rows never go back in time and a page never extends rows it
/// wasn't read after.
///
/// Listings and favourites reads both bring the favourites set, numbered from one counter, and
/// a set read before the one on show is dropped.
#[derive(Default)]
pub(super) struct Reads {
    rows: LibraryRead,
    page: LibraryRead,
    favourites: LibraryRead,
    listing: u64,
    asked: u64,
    hearts: u64,
}

fn rows_of<V: Listed>(view: &mut V) -> &mut LibraryRead {
    &mut view.reads().rows
}

fn page_of<V: Listed>(view: &mut V) -> &mut LibraryRead {
    &mut view.reads().page
}

fn favourites_of<V: Listed>(view: &mut V) -> &mut LibraryRead {
    &mut view.reads().favourites
}

impl Reads {
    pub fn landed(&self) -> bool {
        self.rows.landed()
    }

    /// The rows on show stay until the new ones land.
    pub fn refresh<V: Listed>(&mut self, library: &Entity<Library>, ask: Ask, cx: &mut Context<V>) {
        self.listing += 1;
        let listing = self.listing;
        self.asked += 1;
        let asked = self.asked;

        self.rows.read(
            library,
            "history",
            cx,
            rows_of::<V>,
            move |conn| ask.read(conn),
            move |view, mut rows, cx| {
                // A newer read the library refused while opening leaves this one running.
                if view.reads().listing != listing {
                    return;
                }

                let reads = view.reads();
                if reads.hearts > asked {
                    rows.favourites = None;
                } else {
                    reads.hearts = asked;
                }
                view.land(rows, cx);
            },
        );
    }

    /// For a playlist change. Every change that also moves the rows brings Updated or
    /// PlaysReloaded beside it, so the rows themselves stay.
    pub fn hearts<V: Listed>(&mut self, library: &Entity<Library>, cx: &mut Context<V>) {
        self.asked += 1;
        let asked = self.asked;

        self.favourites.read(
            library,
            "history favourites",
            cx,
            favourites_of::<V>,
            favourites,
            move |view, set, cx| {
                let reads = view.reads();
                if reads.hearts < asked {
                    reads.hearts = asked;
                    view.land_favourites(set, cx);
                }
            },
        );
    }

    pub fn more<V: Listed>(
        &mut self,
        library: &Entity<Library>,
        ask: Ask,
        after: Cursor,
        cx: &mut Context<V>,
    ) {
        let listing = self.listing;

        self.page.read(
            library,
            "history page",
            cx,
            page_of::<V>,
            move |conn| ask.page(conn, after),
            move |view, page, cx| {
                if view.reads().listing == listing {
                    view.land_page(page, cx);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::{AppContext as _, TestAppContext};
    use rox_core::settings::Settings;
    use rox_library::listens::Listen;
    use rox_library::store;

    use super::*;

    struct View {
        library: Entity<Library>,
        reads: Reads,
        tracks: Vec<TrackPlays>,
        cursor: Option<Cursor>,
        landings: usize,
        favourites: HashSet<i64>,
    }

    impl Listed for View {
        fn reads(&mut self) -> &mut Reads {
            &mut self.reads
        }

        fn land(&mut self, listing: Listing, _: &mut Context<Self>) {
            self.tracks = listing.tracks;
            self.cursor = listing.cursor;
            if let Some(favourites) = listing.favourites {
                self.favourites = favourites;
            }
            self.landings += 1;
        }

        fn land_favourites(&mut self, favourites: HashSet<i64>, _: &mut Context<Self>) {
            self.favourites = favourites;
        }

        fn land_page(&mut self, page: Page, _: &mut Context<Self>) {
            self.tracks.extend(page.tracks);
            self.cursor = page.cursor;
        }
    }

    impl View {
        fn refresh(&mut self, ask: Ask, cx: &mut Context<Self>) {
            let library = self.library.clone();
            self.reads.refresh(&library, ask, cx);
        }

        fn hearts(&mut self, cx: &mut Context<Self>) {
            let library = self.library.clone();
            self.reads.hearts(&library, cx);
        }

        fn more(&mut self, ask: Ask, cx: &mut Context<Self>) {
            let library = self.library.clone();
            let after = self.cursor.unwrap();
            self.reads.more(&library, ask, after, cx);
        }
    }

    fn ask(view: HistoryView, depth: usize) -> Ask {
        Ask {
            view,
            query: String::new(),
            filter: FilterSet::default(),
            fold: true,
            depth,
            order: Order::default(),
            projection: None,
            generation: 0,
        }
    }

    /// "alpha" played three times, "bravo" twice, then one listen each for charlie, delta and
    /// echo, newest last. Only "never" is left unplayed.
    fn seeded(db: &Path) {
        let conn = store::open(db).unwrap();
        let mut ids = Vec::new();
        for name in ["alpha", "bravo", "charlie", "delta", "echo", "never"] {
            conn.execute(
                "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                                     disc_no, track_no, duration_ms, codec, bitrate,
                                     sample_rate, bit_depth, size, mtime)
                 VALUES (?1, ?2, 'X', '', 'Y', '', 1965, 0, 1, 125000, 'flac', 900, 44100, 16,
                         1, 1)",
                [format!("/m/{name}.flac"), name.to_string()],
            )
            .unwrap();
            ids.push(conn.last_insert_rowid());
        }
        let plays = [0, 0, 0, 1, 1, 2, 3, 4];
        for (at, &i) in plays.iter().enumerate() {
            let listen = Listen {
                track_id: ids[i],
                played_at: 1_000 + at as i64,
                title: String::new(),
                artist: String::new(),
                album: String::new(),
                genre: String::new(),
                path: String::new(),
            };
            listens::append(&conn, &listen).unwrap();
        }
    }

    /// The library opens on an empty schema and the rows go in after: a library that opens
    /// with tracks writes settings files into the data home.
    fn view(db: &Path, cx: &mut TestAppContext) -> Entity<View> {
        store::init_schema(&store::open(db).unwrap()).unwrap();
        let library = cx.new(|cx| Library::at(db.to_path_buf(), Settings::default(), cx));
        cx.run_until_parked();
        cx.new(|_| View {
            library,
            reads: Reads::default(),
            tracks: Vec::new(),
            cursor: None,
            landings: 0,
            favourites: HashSet::new(),
        })
    }

    fn titles(view: &Entity<View>, cx: &mut TestAppContext) -> Vec<String> {
        view.read_with(cx, |view, _| {
            view.tracks.iter().map(|t| t.title.clone()).collect()
        })
    }

    #[gpui::test]
    fn rows_stay_on_show_until_the_new_read_lands(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let view = view(&db, cx);
        seeded(&db);

        view.update(cx, |view, cx| {
            view.refresh(ask(HistoryView::Recent, 500), cx)
        });
        cx.run_until_parked();
        assert_eq!(
            titles(&view, cx),
            [
                "echo", "delta", "charlie", "bravo", "bravo", "alpha", "alpha", "alpha"
            ]
        );

        view.update(cx, |view, cx| view.refresh(ask(HistoryView::Most, 500), cx));
        assert_eq!(
            titles(&view, cx).len(),
            8,
            "the old rows, never an empty list"
        );

        cx.run_until_parked();
        assert_eq!(&titles(&view, cx)[..2], ["alpha", "bravo"]);
    }

    #[gpui::test]
    fn only_the_newest_of_two_reads_lands(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let view = view(&db, cx);
        seeded(&db);

        // A switch to Most and straight back: Recent's rows land, Most's never do.
        view.update(cx, |view, cx| {
            view.refresh(ask(HistoryView::Most, 500), cx);
            view.refresh(ask(HistoryView::Recent, 500), cx);
        });
        cx.run_until_parked();

        assert_eq!(titles(&view, cx)[0], "echo");
        assert_eq!(view.read_with(cx, |view, _| view.landings), 1);
    }

    #[gpui::test]
    fn the_never_view_lands_its_own_rows(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let view = view(&db, cx);
        seeded(&db);

        view.update(cx, |view, cx| {
            view.refresh(ask(HistoryView::Never, 500), cx)
        });
        cx.run_until_parked();
        assert_eq!(titles(&view, cx), ["never"]);
    }

    #[gpui::test]
    fn a_page_continues_from_the_cursor_without_a_gap_or_a_repeat(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let view = view(&db, cx);
        seeded(&db);

        view.update(cx, |view, cx| view.refresh(ask(HistoryView::Recent, 3), cx));
        cx.run_until_parked();
        assert_eq!(titles(&view, cx), ["echo", "delta", "charlie"]);

        view.update(cx, |view, cx| view.more(ask(HistoryView::Recent, 3), cx));
        cx.run_until_parked();
        assert_eq!(
            titles(&view, cx),
            ["echo", "delta", "charlie", "bravo", "bravo", "alpha"]
        );
    }

    #[gpui::test]
    fn a_page_asked_before_a_refresh_lands_nothing(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let view = view(&db, cx);
        seeded(&db);

        view.update(cx, |view, cx| view.refresh(ask(HistoryView::Recent, 3), cx));
        cx.run_until_parked();

        view.update(cx, |view, cx| {
            view.more(ask(HistoryView::Recent, 3), cx);
            view.refresh(ask(HistoryView::Recent, 3), cx);
        });
        cx.run_until_parked();
        assert_eq!(titles(&view, cx), ["echo", "delta", "charlie"]);
    }

    #[gpui::test]
    fn a_filtered_recent_read_keeps_only_matches_and_fills_its_depth(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let view = view(&db, cx);
        seeded(&db);

        let mut alpha = ask(HistoryView::Recent, 2);
        alpha.query = "alpha".into();
        view.update(cx, |view, cx| view.refresh(alpha, cx));
        cx.run_until_parked();
        assert_eq!(titles(&view, cx), ["alpha", "alpha"]);
    }

    fn heart(db: &Path, title: &str) -> i64 {
        let mut conn = store::open(db).unwrap();
        let id: i64 = conn
            .query_row("SELECT id FROM tracks WHERE title = ?1", [title], |r| {
                r.get(0)
            })
            .unwrap();
        playlists::set_favourites(&mut conn, &[id], true, 1).unwrap();
        id
    }

    #[gpui::test]
    fn a_heart_lands_the_favourites_and_leaves_the_rows(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let view = view(&db, cx);
        seeded(&db);

        view.update(cx, |view, cx| view.refresh(ask(HistoryView::Most, 500), cx));
        cx.run_until_parked();
        let bravo = heart(&db, "bravo");

        view.update(cx, |view, cx| view.hearts(cx));
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert_eq!(view.landings, 1, "no new listing");
            assert_eq!(view.favourites, HashSet::from([bravo]));
        });
    }

    #[gpui::test]
    fn a_listing_and_a_heart_read_together_leave_the_newest_set(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let view = view(&db, cx);
        seeded(&db);
        let alpha = heart(&db, "alpha");

        view.update(cx, |view, cx| {
            view.refresh(ask(HistoryView::Recent, 500), cx);
            view.hearts(cx);
        });
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert_eq!(view.landings, 1);
            assert_eq!(view.favourites, HashSet::from([alpha]));
            assert_eq!(
                view.reads.hearts, view.reads.asked,
                "the heart read's set is on show"
            );
        });
    }
}
