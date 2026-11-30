use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::LazyLock;
use std::task::{Context, Poll};

use gpui::{App, PathPromptOptions};

pub const SWITCH: &str = "ROX_NO_NATIVE_DIALOGS";

static REFUSED: LazyLock<bool> = LazyLock::new(|| switched_on(std::env::var(SWITCH).ok()));

fn switched_on(value: Option<String>) -> bool {
    value.is_some_and(|value| !value.is_empty() && value != "0")
}

pub fn init() {
    if *REFUSED {
        log::info!("{SWITCH} is set: native dialogs, links and reveals are refused");
    }
}

pub fn native_dialogs_refused() -> bool {
    *REFUSED
}

fn refusal(refused: bool, kind: &str, what: &str) -> Option<String> {
    refused.then(|| format!("native {kind} refused: {what}"))
}

fn refuse(kind: &str, what: &str) -> bool {
    match refusal(*REFUSED, kind, what) {
        Some(line) => {
            log::warn!("{line}");
            true
        }
        None => false,
    }
}

pub enum Picker<R> {
    Asked(R),
    Refused,
}

impl<R, T, E> Future for Picker<R>
where
    R: Future<Output = Result<gpui::Result<Option<T>>, E>> + Unpin,
{
    type Output = R::Output;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match self.get_mut() {
            Picker::Asked(rx) => Pin::new(rx).poll(cx),
            Picker::Refused => Poll::Ready(Ok(Ok(None))),
        }
    }
}

pub fn prompt_for_paths(
    cx: &App,
    what: &str,
    options: PathPromptOptions,
) -> Picker<
    impl Future<Output = Result<gpui::Result<Option<Vec<PathBuf>>>, impl Sized + use<>>> + Unpin + use<>,
> {
    if refuse("dialog", what) {
        return Picker::Refused;
    }

    Picker::Asked(cx.prompt_for_paths(options))
}

pub fn prompt_for_new_path(
    cx: &App,
    what: &str,
    directory: &Path,
    suggested_name: Option<&str>,
) -> Picker<
    impl Future<Output = Result<gpui::Result<Option<PathBuf>>, impl Sized + use<>>> + Unpin + use<>,
> {
    if refuse("dialog", what) {
        return Picker::Refused;
    }

    Picker::Asked(cx.prompt_for_new_path(directory, suggested_name))
}

pub fn open_url(cx: &App, what: &str, url: &str) {
    if refuse("link", what) {
        return;
    }

    cx.open_url(url);
}

/// The OS opens whatever it's given, so this is the only check.
pub fn plain_https(url: &str) -> bool {
    if url.len() > LINK_MAX || !url.bytes().all(|b| b.is_ascii_graphic()) {
        return false;
    }

    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };

    let plain_host = !host.is_empty()
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    let plain_port = port.is_none_or(|port| {
        (1..=5).contains(&port.len()) && port.bytes().all(|b| b.is_ascii_digit())
    });

    plain_host && plain_port
}

const LINK_MAX: usize = 2048;

pub fn reveal_path(cx: &App, what: &str, path: &Path) {
    if refuse("reveal", what) {
        return;
    }

    cx.reveal_path(path);
}

pub fn open_with_system(cx: &App, what: &str, path: &Path) {
    if refuse("open", what) {
        return;
    }

    cx.open_with_system(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_is_on_for_anything_but_empty_or_zero() {
        assert!(!switched_on(None));
        assert!(!switched_on(Some(String::new())));
        assert!(!switched_on(Some("0".into())));
        assert!(switched_on(Some("1".into())));
        assert!(switched_on(Some("true".into())));
    }

    #[test]
    fn a_refusal_names_its_caller_and_an_allowed_call_logs_nothing() {
        assert_eq!(
            refusal(true, "dialog", "library: add folder").as_deref(),
            Some("native dialog refused: library: add folder")
        );
        assert_eq!(refusal(false, "dialog", "library: add folder"), None);
    }

    #[test]
    fn only_a_plain_https_link_is_handed_on() {
        for good in [
            "https://www.last.fm/music/Other",
            "https://en.wikipedia.org/wiki/Other_%28band%29",
            "https://host:8443/a?b=c#d",
        ] {
            assert!(plain_https(good), "{good}");
        }

        for bad in [
            "http://www.last.fm/music/Other",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "JAVASCRIPT:alert(1)",
            "https://user:pass@host/",
            "https://[::1]/",
            "https:///path",
            "https://-host/",
            "https://host:99999999/",
            "https://host/a b",
            "https://h\u{f6}st/",
            "steam://run/1",
            "",
        ] {
            assert!(!plain_https(bad), "{bad}");
        }

        let long = format!("https://host/{}", "a".repeat(LINK_MAX));
        assert!(!plain_https(&long));
    }

    fn poll_once<F: Future + Unpin>(mut future: F) -> Poll<F::Output> {
        let mut cx = Context::from_waker(std::task::Waker::noop());
        Pin::new(&mut future).poll(&mut cx)
    }

    #[test]
    fn a_refused_picker_answers_as_a_cancelled_one() {
        type Answer = Result<gpui::Result<Option<Vec<PathBuf>>>, ()>;
        let refused: Picker<std::future::Ready<Answer>> = Picker::Refused;

        match poll_once(refused) {
            Poll::Ready(Ok(Ok(None))) => {}
            _ => panic!("a refused picker should answer Ok(Ok(None)) at once"),
        }
    }

    #[test]
    fn an_asked_picker_passes_the_answer_through() {
        let picked = vec![PathBuf::from("/m/a.flac")];
        let answer: Result<gpui::Result<Option<Vec<PathBuf>>>, ()> = Ok(Ok(Some(picked.clone())));
        let asked = Picker::Asked(std::future::ready(answer));

        match poll_once(asked) {
            Poll::Ready(Ok(Ok(Some(paths)))) => assert_eq!(paths, picked),
            _ => panic!("an asked picker should hand back what the picker said"),
        }
    }
}
