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
