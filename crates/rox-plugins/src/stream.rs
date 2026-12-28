//! The host never sends overlapping ranges on one stream.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::json;

use crate::host::{Conn, Host, Pending};
use crate::wire::{self, MAX_READ, Refused};

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub chunk: u32,
    pub depth: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            chunk: 256 * 1024,
            depth: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub memory: u64,
    pub waited: u64,
    pub cold: u64,
}

pub struct Stream {
    host: Host,
    conn: Arc<Conn>,
    id: String,
    pub hint: String,
    pub length: Option<u64>,
    pub seekable: bool,
    pub live: bool,
    pub buffer_whole: bool,
    pub duration_ms: Option<u64>,
    pub chapters: Vec<wire::Chapter>,
    options: Options,
    ahead: Mutex<Ahead>,
    memory: AtomicU64,
    waited: AtomicU64,
    cold: AtomicU64,
}

#[derive(Default)]
struct Ahead {
    ready: VecDeque<Chunk>,
    flight: VecDeque<Flight>,
    end: Option<u64>,
}

struct Chunk {
    at: u64,
    bytes: Vec<u8>,
}

impl Chunk {
    fn end(&self) -> u64 {
        self.at + self.bytes.len() as u64
    }
}

struct Flight {
    at: u64,
    len: u32,
    pending: Pending,
}

impl Flight {
    fn covers(&self, offset: u64) -> bool {
        self.at <= offset && offset < self.at + self.len as u64
    }
}

impl Ahead {
    fn serve(&self, offset: u64, len: usize) -> Option<Vec<u8>> {
        let chunk = self
            .ready
            .iter()
            .find(|c| c.at <= offset && offset < c.end())?;

        let from = (offset - chunk.at) as usize;
        let to = chunk.bytes.len().min(from + len);

        Some(chunk.bytes[from..to].to_vec())
    }

    fn next(&self, served_to: u64) -> u64 {
        let asked = self.flight.back().map(|f| f.at + f.len as u64);
        let fetched = self.ready.back().map(Chunk::end);

        asked.or(fetched).unwrap_or(served_to).max(served_to)
    }

    fn beyond(&self, served_to: u64) -> usize {
        let fetched = self.ready.iter().filter(|c| c.at >= served_to).count();

        fetched + self.flight.len()
    }
}

impl Stream {
    pub fn open(host: &Host, key: &str, options: Options) -> Result<Stream, Refused> {
        let conn = host.conn()?;
        let value = host
            .send_on(
                &conn,
                "source.open",
                json!({ "key": key }),
                host.timeouts().open,
            )?
            .answer()?;
        let open: wire::Open = wire::decode(value)?;

        let chunk = options.chunk.clamp(1, MAX_READ);
        let seekable = open.seekable && !open.live;

        Ok(Stream {
            host: host.clone(),
            conn,
            id: open.stream,
            hint: open.hint,
            length: open.length,
            seekable,
            live: open.live,
            buffer_whole: open.buffer != Some(wire::Buffer::Ahead),
            duration_ms: open.duration_ms.filter(|ms| *ms > 0),
            chapters: open.chapters,
            options: Options { chunk, ..options },
            ahead: Mutex::new(Ahead::default()),
            memory: AtomicU64::new(0),
            waited: AtomicU64::new(0),
            cold: AtomicU64::new(0),
        })
    }

    pub fn alive(&self) -> bool {
        self.conn.alive()
    }

    pub fn stats(&self) -> Stats {
        Stats {
            memory: self.memory.load(Ordering::Relaxed),
            waited: self.waited.load(Ordering::Relaxed),
            cold: self.cold.load(Ordering::Relaxed),
        }
    }

    pub fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
        if !self.conn.alive() {
            return Err("the plugin exited".into());
        }

        let mut ahead = self
            .ahead
            .lock()
            .map_err(|_| "the stream's buffer is poisoned")?;
        let past_end = ahead.end.or(self.length).is_some_and(|end| offset >= end);
        if past_end || len == 0 {
            return Ok(Vec::new());
        }

        ahead.ready.retain(|c| c.end() > offset);

        let mut first = true;
        let bytes = loop {
            if let Some(bytes) = ahead.serve(offset, len) {
                if first {
                    self.memory.fetch_add(1, Ordering::Relaxed);
                }
                break bytes;
            }

            if ahead.end.is_some_and(|end| offset >= end) {
                break Vec::new();
            }

            match ahead.flight.iter().position(|f| f.covers(offset)) {
                Some(at) => {
                    if first {
                        self.waited.fetch_add(1, Ordering::Relaxed);
                    }

                    for _ in 0..=at {
                        let flight = ahead.flight.pop_front().expect("counted above");
                        self.land(&mut ahead, flight)?;
                    }
                }

                None => {
                    if first {
                        self.cold.fetch_add(1, Ordering::Relaxed);
                    }

                    ahead.flight.clear();
                    ahead.ready.clear();

                    let flight = self.ask(offset)?;
                    ahead.flight.push_back(flight);
                }
            }

            first = false;
        };

        let served_to = offset + bytes.len() as u64;
        self.top_up(&mut ahead, served_to);

        Ok(bytes)
    }

    fn ask(&self, at: u64) -> Result<Flight, String> {
        let len = self.options.chunk;
        let params = json!({ "stream": self.id, "offset": at, "len": len });
        let pending =
            self.host
                .send_on(&self.conn, "source.read", params, self.host.timeouts().read)?;

        Ok(Flight { at, len, pending })
    }

    fn land(&self, ahead: &mut Ahead, flight: Flight) -> Result<(), String> {
        let value = flight.pending.wait()?;
        let read: wire::Read = wire::decode(value)?;
        let bytes = read.bytes(flight.len)?;

        match bytes.is_empty() {
            true => ahead.end = Some(flight.at),
            false => ahead.ready.push_back(Chunk {
                at: flight.at,
                bytes,
            }),
        }

        Ok(())
    }

    fn top_up(&self, ahead: &mut Ahead, served_to: u64) {
        if ahead.end.is_some() || !self.conn.alive() {
            return;
        }

        while ahead.beyond(served_to) < self.options.depth {
            if !self.seekable && !ahead.flight.is_empty() {
                return;
            }

            let at = ahead.next(served_to);
            if self.length.is_some_and(|len| at >= len) {
                return;
            }

            match self.ask(at) {
                Ok(flight) => ahead.flight.push_back(flight),
                Err(_) => return,
            }
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        if !self.conn.alive() {
            return;
        }

        let _ = self.host.send_on(
            &self.conn,
            "source.close",
            json!({ "stream": self.id }),
            self.host.timeouts().read,
        );
    }
}
