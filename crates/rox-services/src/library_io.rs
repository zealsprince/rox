//! Library database work asked for on the UI thread, run off it.

use std::sync::LazyLock;
use std::sync::mpsc;

use gpui::{App, Context, Entity, Task};
use rox_library::rusqlite::{self, Connection};
use rox_library::store;

use crate::catalog::Library;

/// A read on the background executor. None while the library is still opening, when every open
/// is refused: show the wait and read again on the `LibraryEvent::Updated` its landing brings.
pub fn read<T: Send + 'static>(
    library: &Entity<Library>,
    cx: &App,
    work: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
) -> Option<Task<rusqlite::Result<T>>> {
    let library = library.read(cx);
    if library.opening() {
        return None;
    }

    let db = library.db_path();
    Some(
        cx.background_executor()
            .spawn(async move { work(&store::open(&db)?) }),
    )
}

type Job = Box<dyn FnOnce() + Send>;

static WRITER: LazyLock<mpsc::Sender<Job>> = LazyLock::new(|| {
    let (jobs, queue) = mpsc::channel::<Job>();
    std::thread::Builder::new()
        .name("library-writes".into())
        .spawn(move || {
            for job in queue {
                job();
            }
        })
        .expect("the library writer starts");
    jobs
});

/// A write on one thread shared by every caller, so writes land in the order they were asked for.
/// It runs to the end even if the caller drops the task or goes away, and a write asked while the
/// library opens waits for the open. `work` says whether the projection should reload after it.
pub fn write<T: Send + 'static>(
    library: &Entity<Library>,
    cx: &mut App,
    work: impl FnOnce(&mut Connection) -> rusqlite::Result<(T, bool)> + Send + 'static,
) -> Task<rusqlite::Result<T>> {
    let db = library.read(cx).db_path();
    let (done, result) = async_channel::bounded(1);
    let (reload, reloads) = async_channel::bounded(1);

    let job: Job = Box::new(move || {
        let wrote = if futures::executor::block_on(store::settled(&db)) {
            store::open(&db).and_then(|mut conn| work(&mut conn))
        } else {
            Err(never_opened())
        };

        let _ = reload.try_send(matches!(wrote, Ok((_, true))));
        let _ = done.try_send(wrote.map(|(value, _)| value));
    });
    if WRITER.send(job).is_err() {
        return Task::ready(Err(never_opened()));
    }

    // Held by the app, so the reload follows the write even when the caller has gone.
    let library = library.clone();
    cx.spawn(async move |cx| {
        if reloads.recv().await == Ok(true) {
            library
                .update(cx, |library, cx| library.reload_projection(cx))
                .ok();
        }
    })
    .detach();

    cx.background_executor()
        .spawn(async move { result.recv().await.unwrap_or_else(|_| Err(never_opened())) })
}

/// `write`, with a failure handed to `report` to put in the library's status line.
pub fn write_reported<T: Send + 'static>(
    library: &Entity<Library>,
    cx: &mut App,
    report: impl FnOnce(&mut Library, &rusqlite::Error, &mut Context<Library>) + 'static,
    work: impl FnOnce(&mut Connection) -> rusqlite::Result<(T, bool)> + Send + 'static,
) -> Task<rusqlite::Result<T>> {
    let wrote = write(library, cx, work);
    let library = library.clone();

    cx.spawn(async move |cx| {
        let result = wrote.await;
        if let Err(e) = &result {
            library
                .update(cx, |library, cx| report(library, e, cx))
                .ok();
        }
        result
    })
}

fn never_opened() -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
        Some("the library never opened".to_string()),
    )
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use gpui::{AppContext as _, Entity, TestAppContext};
    use rox_core::settings::Settings;
    use rox_library::rusqlite::Connection;
    use rox_library::stations::{self, Station};
    use rox_library::store;

    use crate::catalog::{LOCK_RETRY, Library};

    fn station(url: &str) -> Station {
        Station {
            url: url.to_string(),
            name: String::new(),
            genre: String::new(),
        }
    }

    fn lock_out(db: &Path) -> Connection {
        store::init_schema(&store::open(db).unwrap()).unwrap();

        // An exclusive locking mode keeps the lock past the transaction, readers included.
        let holder = Connection::open(db).unwrap();
        holder
            .pragma_update(None, "locking_mode", "EXCLUSIVE")
            .unwrap();
        holder.execute_batch("BEGIN EXCLUSIVE; COMMIT;").unwrap();
        holder
    }

    fn library(db: &Path, cx: &mut TestAppContext) -> Entity<Library> {
        cx.new(|cx| Library::at(db.to_path_buf(), Settings::default(), cx))
    }

    fn urls(db: &Path) -> Vec<String> {
        let conn = store::open(db).unwrap();
        stations::all(&conn)
            .unwrap()
            .into_iter()
            .map(|station| station.url)
            .collect()
    }

    // No write here asks for a reload: a reload reads the accounts from the real data folder.

    /// The writer is a thread of its own, outside the test executor.
    fn until(cx: &mut TestAppContext, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < deadline, "never happened");
            std::thread::sleep(Duration::from_millis(5));
            cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn a_read_while_the_library_opens_is_refused_and_lands_once_it_has(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let holder = lock_out(&db);
        let library = library(&db, cx);

        cx.run_until_parked();
        let refused = cx.update(|cx| super::read(&library, cx, stations::all).is_none());
        assert!(refused, "no read while the library opens");

        drop(holder);
        cx.executor().advance_clock(LOCK_RETRY);
        cx.run_until_parked();

        let read = cx
            .update(|cx| super::read(&library, cx, stations::all))
            .expect("a read once the library is open");
        let landed = Rc::new(RefCell::new(None));
        let slot = landed.clone();
        cx.spawn(async move |_| *slot.borrow_mut() = Some(read.await.map(|rows| rows.len())))
            .detach();
        cx.run_until_parked();
        assert_eq!(*landed.borrow(), Some(Ok(0)));
    }

    #[gpui::test]
    fn writes_land_in_the_order_asked_even_when_nobody_waits_for_them(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let library = library(&db, cx);
        cx.run_until_parked();

        let put = |url: &'static str| {
            move |conn: &mut Connection| stations::put(conn, &[station(url)]).map(|()| ((), false))
        };
        let first = cx.update(|cx| super::write(&library, cx, put("http://a")));
        let second = cx.update(|cx| {
            super::write(&library, cx, |conn| {
                stations::remove(conn, "http://a").map(|()| ((), false))
            })
        });
        drop(cx.update(|cx| super::write(&library, cx, put("http://b"))));

        until(cx, || urls(&db).contains(&"http://b".to_string()));
        assert_eq!(
            urls(&db),
            ["http://b"],
            "the remove ran after the put it follows"
        );
        drop((first, second));
    }

    #[gpui::test]
    fn a_write_asked_while_the_library_opens_waits_for_it(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let holder = lock_out(&db);
        let library = library(&db, cx);
        cx.run_until_parked();

        let wrote = cx.update(|cx| {
            super::write(&library, cx, |conn| {
                stations::put(conn, &[station("http://a")]).map(|()| ((), false))
            })
        });
        let landed = Rc::new(RefCell::new(None));
        let slot = landed.clone();
        cx.spawn(async move |_| *slot.borrow_mut() = Some(wrote.await.is_ok()))
            .detach();

        std::thread::sleep(Duration::from_millis(50));
        cx.run_until_parked();
        assert_eq!(*landed.borrow(), None, "the write waits on the open");

        drop(holder);
        cx.executor().advance_clock(LOCK_RETRY);
        until(cx, || landed.borrow().is_some());
        assert_eq!(*landed.borrow(), Some(true));
        assert_eq!(urls(&db), ["http://a"]);
    }

    #[gpui::test]
    fn a_failed_station_write_leads_the_status_line(cx: &mut TestAppContext) {
        rox_i18n::pin_thread_locale("en-CA");
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let library = library(&db, cx);
        cx.run_until_parked();

        let wrote = cx.update(|cx| {
            super::write_reported(
                &library,
                cx,
                |library, e, cx| library.station_save_failed(2, e, cx),
                |conn| {
                    conn.execute_batch(
                        "CREATE TEMP TRIGGER refuse BEFORE INSERT ON tracks
                         BEGIN SELECT RAISE(ABORT, 'forced'); END;",
                    )?;
                    stations::put(conn, &[station("http://a"), station("http://b")])
                        .map(|()| ((), false))
                },
            )
        });
        let landed = Rc::new(RefCell::new(None));
        let slot = landed.clone();
        cx.spawn(async move |_| *slot.borrow_mut() = Some(wrote.await.is_err()))
            .detach();

        until(cx, || landed.borrow().is_some());
        assert_eq!(*landed.borrow(), Some(true), "the caller still hears of it");
        let status = library.read_with(cx, |library, _| library.status());
        assert_eq!(status, "Couldn't save 2 stations: forced");
        assert!(urls(&db).is_empty());
    }
}
