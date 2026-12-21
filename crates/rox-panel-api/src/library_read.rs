use gpui::{Context, Entity, Task};
use rox_library::rusqlite::{self, Connection};
use rox_services::catalog::Library;
use rox_services::library_io;

/// A view's reads from the library database, run off the UI thread.
#[derive(Default)]
pub struct LibraryRead {
    landed: bool,
    reading: Option<Task<()>>,
}

impl LibraryRead {
    /// Before the first read lands, show the wait: the empty state would only flash.
    pub fn landed(&self) -> bool {
        self.landed
    }

    /// Whether a read is running now.
    pub fn reading(&self) -> bool {
        self.reading.is_some()
    }

    /// Reads again, unless the library is still opening: call this on `LibraryEvent::Updated`
    /// too, which its landing brings. `find` reaches this inside the view, and `land` takes the
    /// rows. A failed read is logged and lands nothing, so the view keeps what it had.
    pub fn read<V: 'static, T: Send + 'static>(
        &mut self,
        library: &Entity<Library>,
        what: &'static str,
        cx: &mut Context<V>,
        find: fn(&mut V) -> &mut Self,
        work: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
        land: impl FnOnce(&mut V, T, &mut Context<V>) + 'static,
    ) {
        let Some(read) = library_io::read(library, cx, work) else {
            return;
        };

        // A newer read replaces the task, which drops the older one before it lands.
        self.reading = Some(cx.spawn(async move |view, cx| {
            let read = read.await;
            view.update(cx, |view, cx| {
                let this = find(view);
                this.reading = None;
                this.landed = true;

                match read {
                    Ok(rows) => land(view, rows, cx),
                    Err(e) => log::warn!("{what}: reading from the library failed: {e}"),
                }
                cx.notify();
            })
            .ok();
        }));
    }
}

/// One read in flight at a time, for the newest key asked for. Keys asked for while a read runs
/// replace each other, so a fast run of asks costs the running read and one more, never a read
/// per key.
#[derive(Debug)]
pub struct Latest<K> {
    running: Option<K>,
    next: Option<K>,
}

impl<K> Default for Latest<K> {
    fn default() -> Self {
        Latest {
            running: None,
            next: None,
        }
    }
}

impl<K: Clone + PartialEq> Latest<K> {
    /// The key to start a read for now, or None while one runs: `key` then waits as the next.
    pub fn ask(&mut self, key: K) -> Option<K> {
        if self.running.as_ref() == Some(&key) {
            self.next = None;
            return None;
        }

        if self.running.is_some() {
            self.next = Some(key);
            return None;
        }

        self.running = Some(key.clone());
        Some(key)
    }

    /// The running read finished. Whether what it read is still the newest ask, and the key to
    /// read next if it isn't.
    pub fn finish(&mut self) -> (bool, Option<K>) {
        let ran = self.running.take();

        match self.next.take() {
            Some(next) if Some(&next) != ran.as_ref() => {
                self.running = Some(next.clone());
                (false, Some(next))
            }

            _ => (true, None),
        }
    }

    /// Forgets the waiting ask: a read already running still lands through `finish`.
    pub fn drop_next(&mut self) {
        self.next = None;
    }

    pub fn running(&self) -> bool {
        self.running.is_some()
    }
}

#[cfg(test)]
mod latest_tests {
    use super::Latest;

    #[test]
    fn a_fast_run_of_asks_reads_the_first_and_the_last() {
        let mut latest = Latest::default();
        let mut started = Vec::new();

        started.extend(latest.ask(1));
        for key in 2..=9 {
            started.extend(latest.ask(key));
        }
        assert_eq!(started, [1], "nothing else starts while the first reads");

        let (current, next) = latest.finish();
        assert!(!current, "what the first read is stale");
        assert_eq!(next, Some(9), "only the last ask waited");
        started.extend(next);

        assert_eq!(latest.finish(), (true, None));
        assert_eq!(started, [1, 9]);
        assert!(!latest.running());
    }

    #[test]
    fn asking_again_for_the_running_key_waits_for_nothing() {
        let mut latest = Latest::default();
        assert_eq!(latest.ask("a"), Some("a"));
        assert_eq!(latest.ask("b"), None);
        assert_eq!(
            latest.ask("a"),
            None,
            "back to the running key drops the wait"
        );
        assert_eq!(latest.finish(), (true, None));
    }

    #[test]
    fn a_dropped_wait_lets_the_running_read_land() {
        let mut latest = Latest::default();
        latest.ask(1);
        latest.ask(2);
        latest.drop_next();
        assert_eq!(latest.finish(), (true, None));
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::{AppContext as _, Entity, TestAppContext};
    use rox_core::settings::Settings;
    use rox_library::rusqlite::Connection;
    use rox_library::stations::{self, Station};
    use rox_library::store;
    use rox_services::catalog::{Library, LibraryEvent};

    use super::LibraryRead;

    struct View {
        library: Entity<Library>,
        read: LibraryRead,
        stations: Vec<Station>,
        landings: usize,
        _updated: gpui::Subscription,
    }

    impl View {
        fn new(library: Entity<Library>, cx: &mut gpui::Context<Self>) -> Self {
            let _updated = cx.subscribe(&library, |this: &mut Self, _, event, cx| {
                if matches!(event, LibraryEvent::Updated) {
                    this.refresh(cx);
                }
            });
            let mut view = View {
                library,
                read: LibraryRead::default(),
                stations: Vec::new(),
                landings: 0,
                _updated,
            };
            view.refresh(cx);
            view
        }

        fn refresh(&mut self, cx: &mut gpui::Context<Self>) {
            let library = self.library.clone();
            self.read.read(
                &library,
                "test",
                cx,
                |view| &mut view.read,
                stations::all,
                |view, rows, _| {
                    view.stations = rows;
                    view.landings += 1;
                },
            );
        }
    }

    fn seeded(db: &Path) {
        let mut conn = store::open(db).unwrap();
        store::init_schema(&conn).unwrap();
        let station = Station {
            url: "http://a".into(),
            name: "A".into(),
            genre: String::new(),
        };
        stations::put(&mut conn, &[station]).unwrap();
    }

    fn view(db: &Path, cx: &mut TestAppContext) -> Entity<View> {
        let library = cx.new(|cx| Library::at(db.to_path_buf(), Settings::default(), cx));
        cx.new(|cx| View::new(library, cx))
    }

    fn state(view: &Entity<View>, cx: &mut TestAppContext) -> (bool, usize, usize) {
        view.read_with(cx, |view, _| {
            (view.read.landed(), view.stations.len(), view.landings)
        })
    }

    #[gpui::test]
    fn rows_land_off_the_ui_thread_after_construction(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        seeded(&db);

        let view = view(&db, cx);
        assert_eq!(
            state(&view, cx),
            (false, 0, 0),
            "nothing lands inside the constructor"
        );

        cx.run_until_parked();
        let (landed, rows, _) = state(&view, cx);
        assert!(landed);
        assert_eq!(rows, 1);
    }

    #[gpui::test]
    fn a_view_made_while_the_library_opens_waits_then_fills_in(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        seeded(&db);

        // An exclusive locking mode keeps the lock past the transaction, readers included.
        let holder = Connection::open(&db).unwrap();
        holder
            .pragma_update(None, "locking_mode", "EXCLUSIVE")
            .unwrap();
        holder.execute_batch("BEGIN EXCLUSIVE; COMMIT;").unwrap();

        let view = view(&db, cx);
        cx.run_until_parked();
        assert_eq!(
            state(&view, cx),
            (false, 0, 0),
            "still the wait, never an empty list"
        );

        drop(holder);
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(2));
        cx.run_until_parked();
        let (landed, rows, landings) = state(&view, cx);
        assert!(landed);
        assert_eq!(rows, 1);
        assert!(landings >= 1);
    }

    #[gpui::test]
    fn a_failed_read_keeps_the_rows_it_had(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        seeded(&db);

        let view = view(&db, cx);
        cx.run_until_parked();

        view.update(cx, |view, cx| {
            let library = view.library.clone();
            view.read.read(
                &library,
                "test",
                cx,
                |view| &mut view.read,
                |_| Err::<Vec<Station>, _>(rox_library::rusqlite::Error::InvalidQuery),
                |view, rows, _| view.stations = rows,
            );
        });
        cx.run_until_parked();
        assert_eq!(state(&view, cx).1, 1);
    }
}
