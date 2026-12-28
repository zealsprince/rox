//! Opens an output on its own thread and keeps the stream there for its whole life.
//!
//! The stream never crosses threads. rox's CoreAudio claim holds raw pointers and isn't `Send`,
//! and `OutputStream` has no `Send` bound, so the thread that opens a stream is the one that
//! drops it. Only the `Send` parts of an open (the rings and what was negotiated) come back.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use rtrb::{Consumer, Producer};

use super::{Negotiated, OpenOutput, Request, open, rest};
use crate::shared::Shared;

/// An open output, minus the stream, which stays with its owner thread.
pub struct Opened {
    pub negotiated: Negotiated,
    pub sample_rate: u32,
    pub ring_frames: usize,
    pub producer: Producer<f32>,
    pub tap: Consumer<f32>,
    pub hold: Hold,
}

/// Keeps a stream open. Dropping it closes the stream on its owner thread without waiting.
pub struct Hold {
    /// The only strong one, so the owner thread hears it go. [`Rest`](super::Rest) has a weak
    /// one to wake the thread with.
    keep: Arc<mpsc::Sender<()>>,
    closed: mpsc::Receiver<()>,
}

impl Hold {
    /// Closes the stream and hands back a way to wait until it's gone.
    pub fn release(self) -> Released {
        let Hold { keep, closed } = self;
        drop(keep);
        Released { closed }
    }
}

/// A stream on its way out. The next open waits on this, since a device still held by the old
/// stream can answer busy.
pub struct Released {
    closed: mpsc::Receiver<()>,
}

impl Released {
    /// True once the stream is closed, false if `limit` ran out first.
    pub fn wait(&self, limit: Option<Duration>) -> bool {
        let Some(limit) = limit else {
            let _ = self.closed.recv();
            return true;
        };

        !matches!(
            self.closed.recv_timeout(limit),
            Err(RecvTimeoutError::Timeout)
        )
    }
}

#[derive(Default)]
struct Slot {
    result: Option<Result<Opened, String>>,
    taken: bool,
    dropped: bool,
}

/// An open in flight. Dropping it before the result is taken closes whatever it opens.
pub struct Opening {
    slot: Arc<(Mutex<Slot>, Condvar)>,
}

impl Opening {
    /// The result, if it arrives within `limit`. A taken result isn't given twice.
    pub fn wait(&self, limit: Duration) -> Option<Result<Opened, String>> {
        let (lock, ready) = &*self.slot;
        let deadline = Instant::now() + limit;
        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());

        while slot.result.is_none() && !slot.taken {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }

            slot = ready
                .wait_timeout(slot, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }

        take(&mut slot)
    }

    /// The result if it has arrived, without waiting.
    pub fn take(&self) -> Option<Result<Opened, String>> {
        let mut slot = self.slot.0.lock().unwrap_or_else(|e| e.into_inner());
        take(&mut slot)
    }

    /// True once the open has finished one way or the other. A result nobody took is dropped
    /// here, which closes its stream.
    pub fn settled(&self) -> bool {
        let mut slot = self.slot.0.lock().unwrap_or_else(|e| e.into_inner());
        if slot.taken {
            return true;
        }

        let done = slot.result.take();
        slot.taken = done.is_some();
        slot.taken
    }
}

fn take(slot: &mut Slot) -> Option<Result<Opened, String>> {
    let out = slot.result.take()?;
    slot.taken = true;
    Some(out)
}

impl Drop for Opening {
    fn drop(&mut self) {
        let late = {
            let mut slot = self.slot.0.lock().unwrap_or_else(|e| e.into_inner());
            slot.dropped = true;
            slot.result.take()
        };

        // Outside the lock: dropping an Opened releases its stream.
        drop(late);
    }
}

/// Opens `request` on a new thread, once the stream behind `after` is closed. `woke` runs on
/// that thread once the result is ready to take.
pub fn open_owned(
    request: Request,
    shared: Arc<Shared>,
    after: Option<Released>,
    woke: impl FnOnce() + Send + 'static,
) -> Opening {
    let resting = shared.clone();
    spawn(after, Some(resting), woke, move || open(&request, &shared))
}

/// [`open_owned`] with any opener. Its stream never rests.
pub fn owned<F, W>(after: Option<Released>, woke: W, opener: F) -> Opening
where
    F: FnOnce() -> Result<OpenOutput, String> + Send + 'static,
    W: FnOnce() + Send + 'static,
{
    spawn(after, None, woke, opener)
}

fn spawn<F, W>(after: Option<Released>, shared: Option<Arc<Shared>>, woke: W, opener: F) -> Opening
where
    F: FnOnce() -> Result<OpenOutput, String> + Send + 'static,
    W: FnOnce() + Send + 'static,
{
    let slot = Arc::new((Mutex::new(Slot::default()), Condvar::new()));
    let theirs = slot.clone();

    let spawned = std::thread::Builder::new()
        .name("output-open".into())
        .spawn(move || run(after, shared, opener, woke, theirs));

    if let Err(e) = spawned {
        let mut held = slot.0.lock().unwrap_or_else(|e| e.into_inner());
        held.result = Some(Err(format!("spawn the output thread: {e}")));
    }

    Opening { slot }
}

fn run<F, W>(
    after: Option<Released>,
    shared: Option<Arc<Shared>>,
    opener: F,
    woke: W,
    slot: Arc<(Mutex<Slot>, Condvar)>,
) where
    F: FnOnce() -> Result<OpenOutput, String>,
    W: FnOnce(),
{
    if let Some(after) = after {
        after.wait(None);
    }

    let (stream, result, keep_rx, closed_tx) = match opener() {
        Ok(out) => {
            let OpenOutput {
                stream,
                negotiated,
                sample_rate,
                ring_frames,
                producer,
                tap,
            } = out;
            let (keep, keep_rx) = mpsc::channel();
            let keep = Arc::new(keep);
            if let Some(shared) = &shared {
                shared.rest.wake_through(&keep);
            }
            let (closed_tx, closed) = mpsc::channel();
            let opened = Opened {
                negotiated,
                sample_rate,
                ring_frames,
                producer,
                tap,
                hold: Hold { keep, closed },
            };
            (Some(stream), Ok(opened), Some(keep_rx), Some(closed_tx))
        }

        Err(e) => (None, Err(e), None, None),
    };

    // Nobody wants a result that lands after its Opening went away. Dropping it drops the Hold,
    // so the wait below returns at once and the stream closes.
    let unwanted = {
        let (lock, ready) = &*slot;
        let mut held = lock.lock().unwrap_or_else(|e| e.into_inner());
        let unwanted = if held.dropped {
            Some(result)
        } else {
            held.result = Some(result);
            None
        };
        ready.notify_all();
        unwanted
    };
    drop(unwanted);
    drop(slot);
    woke();

    // The owner's whole job from here: hold the stream until its Hold goes, resting it while
    // there's nothing to play, then close it.
    if let (Some(keep_rx), Some(stream)) = (keep_rx, &stream) {
        match shared {
            Some(shared) => rest::hold(&**stream, &shared, &keep_rx, rest::AFTER, rest::LOOK),
            None => while keep_rx.recv().is_ok() {},
        }
    }
    drop(stream);
    drop(closed_tx);
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::ThreadId;

    use rtrb::RingBuffer;

    use super::super::{Mode, OutputStream};
    use super::*;

    type Seen = Arc<Mutex<Option<ThreadId>>>;

    struct Fake {
        closed: Seen,
    }

    impl OutputStream for Fake {}

    impl Drop for Fake {
        fn drop(&mut self) {
            *self.closed.lock().unwrap() = Some(std::thread::current().id());
        }
    }

    fn fake(
        closed: &Seen,
        opened_on: &Seen,
    ) -> impl FnOnce() -> Result<OpenOutput, String> + Send + 'static {
        let closed = closed.clone();
        let opened_on = opened_on.clone();
        move || {
            *opened_on.lock().unwrap() = Some(std::thread::current().id());
            let (producer, _) = RingBuffer::<f32>::new(4);
            let (_, tap) = RingBuffer::<f32>::new(4);
            Ok(OpenOutput {
                stream: Box::new(Fake { closed }),
                negotiated: Negotiated {
                    mode: Mode::Shared,
                    device: "fake".into(),
                    sample_rate: 48000,
                    channels: 2,
                    format: "f32".into(),
                    fallback: None,
                },
                sample_rate: 48000,
                ring_frames: 2,
                producer,
                tap,
            })
        }
    }

    fn cells() -> (Seen, Seen) {
        (Arc::new(Mutex::new(None)), Arc::new(Mutex::new(None)))
    }

    const LONG: Duration = Duration::from_secs(5);

    #[test]
    fn the_stream_closes_on_the_thread_that_opened_it() {
        let (closed, opened_on) = cells();
        let opening = owned(None, || {}, fake(&closed, &opened_on));
        let opened = opening.wait(LONG).expect("in time").expect("opened");

        assert_eq!(opened.sample_rate, 48000);
        assert!(
            closed.lock().unwrap().is_none(),
            "held while the Hold lives"
        );

        assert!(opened.hold.release().wait(Some(LONG)));
        let opener = opened_on.lock().unwrap().expect("opened");
        assert_eq!(closed.lock().unwrap().expect("closed"), opener);
        assert_ne!(opener, std::thread::current().id());
    }

    #[test]
    fn a_result_nobody_takes_is_closed() {
        let (closed, opened_on) = cells();
        let (go, gate) = mpsc::channel::<()>();
        let open = fake(&closed, &opened_on);
        let opening = owned(
            None,
            || {},
            move || {
                let _ = gate.recv();
                open()
            },
        );

        drop(opening);
        go.send(()).unwrap();

        let deadline = Instant::now() + LONG;
        while closed.lock().unwrap().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(closed.lock().unwrap().is_some());
    }

    #[test]
    fn a_settled_check_closes_an_untaken_result() {
        let (closed, opened_on) = cells();
        let opening = owned(None, || {}, fake(&closed, &opened_on));

        let deadline = Instant::now() + LONG;
        while !opening.settled() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }

        assert!(
            opening.take().is_none(),
            "the settled check already took it"
        );
        let deadline = Instant::now() + LONG;
        while closed.lock().unwrap().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(closed.lock().unwrap().is_some());
    }

    #[test]
    fn a_stuck_open_times_out_and_wakes_when_it_lands() {
        let (closed, opened_on) = cells();
        let (go, gate) = mpsc::channel::<()>();
        let (woke_tx, woke) = mpsc::channel::<()>();
        let open = fake(&closed, &opened_on);
        let opening = owned(
            None,
            move || {
                let _ = woke_tx.send(());
            },
            move || {
                let _ = gate.recv();
                open()
            },
        );

        assert!(opening.wait(Duration::from_millis(30)).is_none());
        assert!(!opening.settled());

        go.send(()).unwrap();
        woke.recv_timeout(LONG).expect("woken");
        assert!(opening.take().expect("landed").is_ok());
    }

    #[test]
    fn the_next_open_waits_for_the_last_stream_to_close() {
        let (first_closed, first_on) = cells();
        let first = owned(None, || {}, fake(&first_closed, &first_on))
            .wait(LONG)
            .expect("in time")
            .expect("opened");

        let (closed, opened_on) = cells();
        let started = Arc::new(AtomicBool::new(false));
        let saw = started.clone();
        let open = fake(&closed, &opened_on);
        let watched = first_closed.clone();
        let second = owned(
            Some(first.hold.release()),
            || {},
            move || {
                saw.store(watched.lock().unwrap().is_some(), Ordering::SeqCst);
                open()
            },
        );

        assert!(second.wait(LONG).expect("in time").is_ok());
        assert!(
            started.load(Ordering::SeqCst),
            "opened only after the first closed"
        );
    }

    #[test]
    fn a_failed_open_comes_back_as_its_error() {
        let opening = owned(None, || {}, || Err("no device".to_string()));
        let Some(Err(e)) = opening.wait(LONG) else {
            panic!("expected the error");
        };
        assert_eq!(e, "no device");
    }
}
