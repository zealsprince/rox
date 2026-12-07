/// On Linux the promotion is handed to its own thread and this returns at once, so a slow or
/// silent system bus can't hold the audio thread that asked.
#[cfg_attr(target_os = "linux", allow(unused_variables))]
pub fn promote_current(period_frames: u32, rate: u32) {
    #[cfg(target_os = "linux")]
    linux::promote_current();

    #[cfg(target_os = "windows")]
    {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        report(name, windows::promote_current(period_frames, rate));
    }
}

/// For the worker cpal spawns in shared mode and only promotes behind a libdbus-backed feature.
/// Returns at once, so the open that calls this never waits on the system bus.
#[cfg(target_os = "linux")]
pub fn promote_named(name: &str) {
    linux::promote_named(name);
}

fn report(name: &str, result: Result<(), String>) {
    match result {
        Ok(()) => log::info!("audio thread {name:?} runs real-time"),
        Err(e) => log::warn!("audio thread {name:?} stays at normal priority: {e}"),
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::OnceLock;
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::time::Duration;

    use futures_lite::future;
    use zbus::Connection;
    use zbus::proxy::{Builder, CacheProperties};

    const RTKIT: &str = "org.freedesktop.RealtimeKit1";
    const RTKIT_PATH: &str = "/org/freedesktop/RealtimeKit1";

    const PRIORITY: i32 = 10;

    /// A promotion still waiting on the system bus after this is dropped and the thread keeps
    /// normal priority. Nothing waits on it, so it can be generous: at 3 s a reply it takes 12 s.
    const LIMIT: Duration = Duration::from_secs(30);

    /// A thread names itself once it runs, which can be a moment after the stream that spawned it
    /// starts. A first look missed it on one open in ten.
    const FIND_TRIES: u32 = 20;
    const FIND_STEP: Duration = Duration::from_millis(10);

    struct Ask {
        /// None looks the thread up by `name`.
        tid: Option<u64>,
        name: String,
    }

    static ASKS: OnceLock<Option<Sender<Ask>>> = OnceLock::new();

    pub fn promote_current() {
        let name = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();

        // SAFETY: gettid takes no arguments and can't fail.
        let tid = unsafe { libc::syscall(libc::SYS_gettid) };
        match u64::try_from(tid) {
            Ok(tid) => ask(Some(tid), name),
            Err(_) => super::report(&name, Err("gettid failed".into())),
        }
    }

    pub fn promote_named(name: &str) {
        ask(None, name.to_string());
    }

    fn find_waiting(name: &str) -> Result<u64, String> {
        for _ in 1..FIND_TRIES {
            if let Ok(tid) = find(name) {
                return Ok(tid);
            }
            std::thread::sleep(FIND_STEP);
        }

        find(name)
    }

    /// The newest thread by that name. A stream left stuck keeps its own thread of the same name,
    /// and the one just opened started last.
    fn find(name: &str) -> Result<u64, String> {
        let tasks =
            std::fs::read_dir("/proc/self/task").map_err(|e| format!("/proc/self/task: {e}"))?;

        let mut newest: Option<(u64, u64)> = None;
        for task in tasks.flatten() {
            let Ok(tid) = task.file_name().to_string_lossy().parse::<u64>() else {
                continue;
            };
            if !named(tid, name) {
                continue;
            }

            let Some(started) = start_time(tid) else {
                continue;
            };
            if newest.is_none_or(|seen| (started, tid) > seen) {
                newest = Some((started, tid));
            }
        }

        newest
            .map(|(_, tid)| tid)
            .ok_or_else(|| format!("no thread named {name:?}"))
    }

    /// Matched on `comm`, which the kernel cuts to 15 bytes.
    fn named(tid: u64, name: &str) -> bool {
        std::fs::read_to_string(format!("/proc/self/task/{tid}/comm"))
            .is_ok_and(|found| found.trim_end() == comm(name))
    }

    fn comm(name: &str) -> &str {
        let mut end = name.len().min(15);
        while !name.is_char_boundary(end) {
            end -= 1;
        }

        &name[..end]
    }

    /// In clock ticks since boot, so it orders threads where a wrapped tid wouldn't.
    fn start_time(tid: u64) -> Option<u64> {
        let stat = std::fs::read_to_string(format!("/proc/self/task/{tid}/stat")).ok()?;
        stat_start_time(&stat)
    }

    /// Field 22 of a stat line. The name in field 2 can hold spaces and parentheses, so fields
    /// are counted from the last ')', after which the state is field 3.
    fn stat_start_time(stat: &str) -> Option<u64> {
        let rest = &stat[stat.rfind(')')? + 1..];
        rest.split_whitespace().nth(19)?.parse().ok()
    }

    fn ask(tid: Option<u64>, name: String) {
        let Some(asks) = ASKS.get_or_init(start) else {
            super::report(&name, Err("no promotion thread".into()));
            return;
        };

        if let Err(mpsc::SendError(ask)) = asks.send(Ask { tid, name }) {
            super::report(&ask.name, Err("the promotion thread is gone".into()));
        }
    }

    /// One thread for every promotion, so a system bus that never answers holds one thread for
    /// at most `LIMIT` at a time, however many outputs open meanwhile.
    fn start() -> Option<Sender<Ask>> {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("rt-promote".into())
            .spawn(move || serve(rx))
            .inspect_err(|e| log::warn!("audio: no real-time promotion thread: {e}"))
            .ok()?;

        Some(tx)
    }

    fn serve(asks: Receiver<Ask>) {
        while let Ok(first) = asks.recv() {
            let ask = newest(first, &asks);
            let tid = match ask.tid.map_or_else(|| find_waiting(&ask.name), Ok) {
                Ok(tid) => tid,
                Err(e) => {
                    super::report(&ask.name, Err(e));
                    continue;
                }
            };

            let timeout = async {
                async_io::Timer::after(LIMIT).await;
                Err(format!(
                    "no answer from the system bus in {} s",
                    LIMIT.as_secs()
                ))
            };
            match async_io::block_on(future::or(promote(tid, &ask.name), timeout)) {
                Ok(Promoted::Yes) => super::report(&ask.name, Ok(())),

                Ok(Promoted::Gone) => log::debug!(
                    "audio thread {:?}: gone before rtkit answered, not promoted",
                    ask.name
                ),

                Err(e) => super::report(&ask.name, Err(e)),
            }
        }
    }

    enum Promoted {
        Yes,
        /// Thread `tid` exited, or its id went to a thread with another name, while the asks
        /// waited.
        Gone,
    }

    /// Asks that queued behind a slow answer are for streams that have since been replaced, so
    /// only the newest is worth the wait. That holds while one output plays at a time: a second
    /// live output would lose its promotion here.
    fn newest(mut ask: Ask, asks: &Receiver<Ask>) -> Ask {
        while let Ok(newer) = asks.try_recv() {
            log::debug!(
                "audio thread {:?}: promotion skipped for a newer one",
                ask.name
            );
            ask = newer;
        }

        ask
    }

    async fn promote(tid: u64, name: &str) -> Result<Promoted, String> {
        let conn = Connection::system()
            .await
            .map_err(|e| format!("system bus: {e}"))?;

        // A property cache would cost a match rule and a GetAll before the reads below.
        let rtkit: zbus::Proxy<'_> = Builder::new(&conn)
            .destination(RTKIT)
            .and_then(|b| b.path(RTKIT_PATH))
            .and_then(|b| b.interface(RTKIT))
            .map_err(|e| format!("rtkit: {e}"))?
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .map_err(|e| format!("rtkit: {e}"))?;

        // Both asks go out before either answer is awaited, so the two cost one round trip.
        let (max_prio, max_rttime) = future::zip(
            rtkit.get_property::<i32>("MaxRealtimePriority"),
            rtkit.get_property::<i64>("RTTimeUSecMax"),
        )
        .await;
        let max_prio = max_prio.map_err(|e| format!("rtkit limits: {e}"))?;
        let max_rttime = max_rttime.map_err(|e| format!("rtkit limits: {e}"))?;

        // The answers can come up to `LIMIT` after the ask. A thread that exited by then may have
        // left its id to another of ours, which must not be made real-time by mistake.
        if !named(tid, name) {
            return Ok(Promoted::Gone);
        }

        // RTKit refuses a process whose RLIMIT_RTTIME is unlimited. Both bounds at its maximum,
        // as PipeWire sets them.
        let max_rttime =
            libc::rlim_t::try_from(max_rttime).map_err(|_| "rtkit: bad RTTimeUSecMax")?;
        let limit = libc::rlimit {
            rlim_cur: max_rttime,
            rlim_max: max_rttime,
        };
        // SAFETY: a complete rlimit for this process.
        if unsafe { libc::setrlimit(libc::RLIMIT_RTTIME, &limit) } != 0 {
            return Err(format!("setrlimit: {}", std::io::Error::last_os_error()));
        }

        let prio = u32::try_from(PRIORITY.min(max_prio).max(1)).unwrap_or(1);
        rtkit
            .call_method("MakeThreadRealtime", &(tid, prio))
            .await
            .map_err(|e| format!("rtkit: {e}"))?;

        Ok(Promoted::Yes)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn ask_for(tid: u64) -> Ask {
            Ask {
                tid: Some(tid),
                name: format!("t{tid}"),
            }
        }

        #[test]
        fn only_the_newest_queued_ask_is_promoted() {
            let (tx, rx) = mpsc::channel();
            for tid in 2..=4 {
                tx.send(ask_for(tid)).unwrap();
            }

            let picked = newest(ask_for(1), &rx);
            assert_eq!(picked.tid, Some(4));
            assert!(rx.try_recv().is_err(), "the older asks are spent");
        }

        #[test]
        fn a_thread_is_found_by_the_name_it_runs_under() {
            let (tx, rx) = mpsc::channel();
            let (stop, wait) = mpsc::channel::<()>();
            let worker = std::thread::Builder::new()
                .name("rt-find-test".into())
                .spawn(move || {
                    // SAFETY: gettid takes no arguments and can't fail.
                    tx.send(unsafe { libc::syscall(libc::SYS_gettid) }).unwrap();
                    let _ = wait.recv();
                })
                .unwrap();

            let tid = u64::try_from(rx.recv().unwrap()).unwrap();
            assert_eq!(find_waiting("rt-find-test"), Ok(tid));
            assert!(find("no-such-thread").is_err());

            stop.send(()).unwrap();
            worker.join().unwrap();
        }

        fn gettid() -> u64 {
            // SAFETY: gettid takes no arguments and can't fail.
            u64::try_from(unsafe { libc::syscall(libc::SYS_gettid) }).unwrap()
        }

        #[test]
        fn of_two_threads_with_one_name_the_newer_is_picked() {
            let (tx, rx) = mpsc::channel();
            let (stop, wait) = mpsc::channel::<()>();
            let wait = std::sync::Arc::new(std::sync::Mutex::new(wait));

            let mut workers = Vec::new();
            for _ in 0..2 {
                let (tx, wait) = (tx.clone(), wait.clone());
                let worker = std::thread::Builder::new()
                    .name("rt-twin-test".into())
                    .spawn(move || {
                        tx.send(gettid()).unwrap();
                        let _ = wait.lock().unwrap().recv();
                    })
                    .unwrap();
                workers.push(worker);

                // Start times count in clock ticks, 10 ms on most kernels.
                std::thread::sleep(Duration::from_millis(50));
            }

            let (_older, newer) = (rx.recv().unwrap(), rx.recv().unwrap());
            assert_eq!(find("rt-twin-test"), Ok(newer));

            for _ in &workers {
                stop.send(()).unwrap();
            }
            for worker in workers {
                worker.join().unwrap();
            }
        }

        #[test]
        fn the_start_time_is_read_past_a_name_with_parentheses() {
            let stat = "42 (a) (b c) S 1 42 42 0 -1 4194560 0 0 0 0 0 0 0 0 20 0 1 0 777 0 0";
            assert_eq!(stat_start_time(stat), Some(777));
            assert_eq!(stat_start_time("garbage"), None);
        }

        #[test]
        fn a_thread_is_only_named_while_it_holds_that_name() {
            let checked = std::thread::Builder::new()
                .name("rt-named-test-long".into())
                .spawn(|| {
                    let tid = gettid();
                    (named(tid, "rt-named-test-long"), named(tid, "not-this-one"))
                })
                .unwrap()
                .join()
                .unwrap();

            assert_eq!(checked, (true, false));
            assert_eq!(comm("cpal_alsa_out_and_more"), "cpal_alsa_out_a");
        }

        #[test]
        fn a_lone_ask_is_kept() {
            let (_tx, rx) = mpsc::channel();
            assert_eq!(newest(ask_for(7), &rx).tid, Some(7));
        }
    }
}

#[cfg(target_os = "windows")]
mod windows {
    pub fn promote_current(period_frames: u32, rate: u32) -> Result<(), String> {
        audio_thread_priority::promote_current_thread_to_real_time(period_frames, rate)
            .map(|_handle| ())
            .map_err(|e| e.to_string())
    }
}
