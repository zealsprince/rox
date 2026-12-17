//! A renderer's requests for the files in the folders its card names, one JSON line on stdout:
//! `{"files":{"id":1,"ask":"list","path":"..."}}`. The answer comes back on stdin as
//! `{"files":{"id":1,"result":{...}}}` or `{"files":{"id":1,"error":"..."}}`. A request is no
//! frame announce, and the work runs on a thread of its own, never the reader's.

use std::sync::Arc;
use std::time::{Duration, Instant};

use rox_plugins::files::{self, Handover};
use serde_json::{Value, json};

/// The longest line the reader takes whole: a path of 4 KiB and the rest of the request.
pub(super) const LINE_MAX: usize = 4096 + 256;

/// Requests a second, inside the flood rule's count of lines. Past it a request is refused.
const ASKS: u32 = 32;
const SPAN: Duration = Duration::from_secs(1);

/// What one session may ask, and of which process.
pub(super) struct Desk {
    handover: Arc<Handover>,
    pid: u32,
    since: Option<Instant>,
    asked: u32,
}

impl Desk {
    pub(super) fn new(handover: Arc<Handover>, pid: u32) -> Desk {
        Desk {
            handover,
            pid,
            since: None,
            asked: 0,
        }
    }

    /// False when the line is no request. `answer` gets the line to write on stdin, from
    /// whichever thread finished it.
    pub(super) fn ask(
        &mut self,
        line: &[u8],
        now: Instant,
        answer: impl FnOnce(String) + Send + 'static,
    ) -> bool {
        let Some((id, ask)) = request(line) else {
            return false;
        };

        let ask = match ask {
            Ok(ask) => ask,
            Err(why) => {
                answer(answer_line(id, Err(why)));
                return true;
            }
        };

        if !self.within(now) {
            answer(answer_line(
                id,
                Err(format!("more than {ASKS} requests a second")),
            ));
            return true;
        }

        let Some(slot) = self.handover.begin() else {
            answer(answer_line(
                id,
                Err(format!(
                    "{} requests are waiting: wait for an answer before asking again",
                    files::IN_FLIGHT
                )),
            ));
            return true;
        };

        let pid = self.pid;
        let spawned = std::thread::Builder::new()
            .name("renderer-files".into())
            .spawn(move || {
                let result = slot.handover().answer(&ask, pid);
                answer(answer_line(id, result));
            });
        if let Err(e) = spawned {
            log::warn!("renderer files: no thread for a request: {e}");
        }

        true
    }

    fn within(&mut self, now: Instant) -> bool {
        let since = *self.since.get_or_insert(now);
        if now.saturating_duration_since(since) >= SPAN {
            self.since = Some(now);
            self.asked = 0;
        }

        self.asked += 1;
        self.asked <= ASKS
    }
}

/// The request's id and what it asks, or None when the line isn't one.
fn request(line: &[u8]) -> Option<(u64, Result<files::Ask, String>)> {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    if !line.starts_with(b"{\"files\"") {
        return None;
    }

    let value: Value = serde_json::from_slice(line).ok()?;
    let body = value.get("files")?;
    let id = body.get("id")?.as_u64()?;

    let ask = match body.get("ask").and_then(Value::as_str) {
        Some(name) if !name.contains('.') => files::parse(&format!("files.{name}"), body),
        _ => Err("a files request names its ask: roots, list, open or close".into()),
    };

    Some((id, ask))
}

fn answer_line(id: u64, result: Result<Value, String>) -> String {
    let body = match result {
        Ok(result) => json!({ "id": id, "result": result }),
        Err(error) => json!({ "id": id, "error": error }),
    };

    let mut line = json!({ "files": body }).to_string();
    line.push('\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_reads_and_anything_else_is_left_alone() {
        let (id, ask) = request(br#"{"files":{"id":7,"ask":"open","path":"/m/a.lrc"}}"#).unwrap();
        assert_eq!(id, 7);
        assert_eq!(
            ask,
            Ok(files::Ask::Open {
                path: "/m/a.lrc".into()
            })
        );

        let (_, ask) = request(b"{\"files\":{\"id\":1,\"ask\":\"roots\"}}\r").unwrap();
        assert_eq!(ask, Ok(files::Ask::Roots));

        let (_, ask) = request(br#"{"files":{"id":2,"ask":"delete","path":"/m"}}"#).unwrap();
        assert!(ask.is_err());

        assert!(request(b"f 12 0").is_none());
        assert!(request(br#"{"files":{"ask":"roots"}}"#).is_none(), "no id");
    }

    #[test]
    fn the_stand_in_answers_as_rox_does() {
        let source = include_str!("../../../../../examples/renderers/standin.py");
        let value = |name: &str| {
            source
                .lines()
                .find_map(|line| line.strip_prefix(&format!("{name} = ")))
                .and_then(|value| value.split("  #").next())
                .unwrap_or_else(|| panic!("standin.py has no {name}"))
                .trim()
                .to_string()
        };

        assert_eq!(value("FILES_REFUSED"), format!("{:?}", files::REFUSED));
        assert_eq!(value("FILES_LIST_DEFAULT"), files::LIST_DEFAULT.to_string());
        assert_eq!(value("FILES_LIST_MAX"), files::LIST_MAX.to_string());
    }

    #[test]
    fn past_its_rate_a_request_is_refused() {
        let handover = Arc::new(Handover::new(Vec::new(), None, None));
        let mut desk = Desk::new(handover, 0);
        let now = Instant::now();

        let (tx, rx) = std::sync::mpsc::channel();
        for id in 0..=ASKS {
            let tx = tx.clone();
            let line = format!(r#"{{"files":{{"id":{id},"ask":"roots"}}}}"#);
            assert!(desk.ask(line.as_bytes(), now, move |line| {
                let _ = tx.send(line);
            }));
        }
        drop(tx);

        let answers: Vec<String> = rx.iter().collect();
        assert_eq!(answers.len(), ASKS as usize + 1);
        let refused = answers
            .iter()
            .filter(|line| line.contains("a second"))
            .count();
        assert_eq!(refused, 1, "{answers:?}");

        assert!(desk.within(now + SPAN), "a new span");
    }
}
