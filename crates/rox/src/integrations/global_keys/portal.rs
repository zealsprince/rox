use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::Poll;

use anyhow::{Context as _, bail};
use gpui::{App, Keystroke};
use zbus::export::futures_core::Stream;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use super::{Event, Held, Wanted};
use crate::integrations::session_bus;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
const REQUEST: &str = "org.freedesktop.portal.Request";
const SESSION: &str = "org.freedesktop.portal.Session";

type Granted = Vec<(String, HashMap<String, OwnedValue>)>;

pub(super) struct Keeper(async_channel::Sender<Vec<Wanted>>);

impl Keeper {
    pub(super) fn ask(&self, wanted: Vec<Wanted>) {
        let _ = self.0.try_send(wanted);
    }
}

pub(super) fn start(events: async_channel::Sender<Event>, cx: &mut App) -> Option<Keeper> {
    let (asks, queue) = async_channel::unbounded();
    let executor = cx.background_executor().clone();

    cx.background_executor()
        .spawn(async move {
            // Its own connection, since the portal takes an app's name only before anything else
            // is asked on it.
            let conn = session_bus::connect(&executor).await;
            serve(conn, app_name(), queue, events).await;
        })
        .detach();

    Some(Keeper(asks))
}

/// The name of the menu entry rox was installed with. The portal files an app under it and
/// takes no name without one.
fn app_name() -> Option<&'static str> {
    let folders = dirs::data_dir().into_iter().chain(
        std::env::var("XDG_DATA_DIRS")
            .unwrap_or_else(|_| "/usr/local/share:/usr/share".into())
            .split(':')
            .map(Into::into)
            .collect::<Vec<std::path::PathBuf>>(),
    );
    let folders: Vec<_> = folders.map(|dir| dir.join("applications")).collect();

    [rox_core::install::APP_ID_RDNS, rox_core::APP_ID]
        .into_iter()
        .find(|name| {
            folders
                .iter()
                .any(|dir| dir.join(format!("{name}.desktop")).is_file())
        })
}

/// Where a set of keys has got to. A newer set drops whatever the last one was waiting on.
enum Phase {
    Idle,
    Creating {
        request: OwnedObjectPath,
        wanted: Vec<Wanted>,
    },
    Binding {
        request: OwnedObjectPath,
        session: OwnedObjectPath,
        wanted: Vec<Wanted>,
    },
    Live {
        session: OwnedObjectPath,
        wanted: Vec<Wanted>,
    },
}

enum Next {
    Asked(Vec<Wanted>),
    Said(zbus::Message),
    Closed,
}

async fn serve(
    conn: zbus::Result<zbus::Connection>,
    name: Option<&str>,
    queue: async_channel::Receiver<Vec<Wanted>>,
    events: async_channel::Sender<Event>,
) {
    let opened = match conn {
        Ok(conn) => open(conn, name).await,
        Err(err) => Err(err.into()),
    };
    let (conn, mut messages) = match opened {
        Ok(opened) => opened,
        Err(err) => {
            log::info!("global keys: this desktop holds none for apps: {err:#}");
            let _ = events.send(Event::Unavailable).await;
            return;
        }
    };

    let mut phase = Phase::Idle;
    loop {
        let went = match next(&queue, &mut messages).await {
            Next::Asked(mut wanted) => {
                while let Ok(newer) = queue.try_recv() {
                    wanted = newer;
                }
                drop_phase(&conn, std::mem::replace(&mut phase, Phase::Idle)).await;
                create(&conn, wanted).await.map(|next| phase = next)
            }

            Next::Said(message) => {
                match said(
                    &conn,
                    std::mem::replace(&mut phase, Phase::Idle),
                    &message,
                    &events,
                )
                .await
                {
                    Ok(next) => {
                        phase = next;
                        Ok(())
                    }
                    Err(err) => Err(err),
                }
            }

            Next::Closed => return,
        };

        if let Err(err) = went {
            log::warn!("global keys: the desktop turned them down: {err:#}");
            let _ = events.send(Event::Settled(BTreeMap::new())).await;
            let _ = events.send(Event::Unavailable).await;
        }
    }
}

async fn open(
    conn: zbus::Connection,
    name: Option<&str>,
) -> anyhow::Result<(zbus::Connection, zbus::MessageStream)> {
    if let Some(name) = name
        && rox_core::install::kind() != rox_core::install::Kind::Flatpak
    {
        let registered = conn
            .call_method(
                Some(PORTAL),
                PATH,
                Some("org.freedesktop.host.portal.Registry"),
                "Register",
                &(name, HashMap::<&str, Value>::new()),
            )
            .await;
        // An older portal has no such call and works the name out itself.
        if let Err(err) = registered {
            log::info!("global keys: the portal took no app name: {err}");
        }
    }

    let _version: OwnedValue = conn
        .call_method(
            Some(PORTAL),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(SHORTCUTS, "version"),
        )
        .await
        .context("no GlobalShortcuts portal")?
        .body()
        .deserialize()?;

    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path_namespace(PATH)?
        .build();
    let messages = zbus::MessageStream::for_match_rule(rule, &conn, None).await?;

    Ok((conn, messages))
}

async fn next(
    queue: &async_channel::Receiver<Vec<Wanted>>,
    messages: &mut zbus::MessageStream,
) -> Next {
    let mut asked = pin!(queue.recv());

    std::future::poll_fn(|cx| {
        if let Poll::Ready(asked) = asked.as_mut().poll(cx) {
            return Poll::Ready(asked.map_or(Next::Closed, Next::Asked));
        }

        loop {
            match Pin::new(&mut *messages).poll_next(cx) {
                Poll::Ready(Some(Ok(message))) => return Poll::Ready(Next::Said(message)),
                Poll::Ready(Some(Err(_))) => {}
                Poll::Ready(None) => return Poll::Ready(Next::Closed),
                Poll::Pending => return Poll::Pending,
            }
        }
    })
    .await
}

/// Never the same twice, so a late answer to a dropped request matches nothing.
fn token() -> String {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    format!("rox_keys_{}", COUNT.fetch_add(1, Ordering::Relaxed))
}

async fn create(conn: &zbus::Connection, wanted: Vec<Wanted>) -> anyhow::Result<Phase> {
    let options = HashMap::from([
        ("handle_token", Value::from(token())),
        ("session_handle_token", Value::from(token())),
    ]);
    let request = ask(conn, "CreateSession", &(options,)).await?;

    Ok(Phase::Creating { request, wanted })
}

/// Binds the whole set, an empty one included: the desktop forgets what isn't in it.
async fn bind(
    conn: &zbus::Connection,
    session: OwnedObjectPath,
    wanted: Vec<Wanted>,
) -> anyhow::Result<Phase> {
    let shortcuts: Vec<_> = wanted
        .iter()
        .map(|want| {
            let mut about = HashMap::from([("description", Value::from(want.label.as_str()))]);
            if let Some(trigger) = trigger(&want.chord) {
                about.insert("preferred_trigger", Value::from(trigger));
            }
            (name_of(want), about)
        })
        .collect();
    let options = HashMap::from([("handle_token", Value::from(token()))]);
    let request = ask(conn, "BindShortcuts", &(&session, shortcuts, "", options)).await?;

    Ok(Phase::Binding {
        request,
        session,
        wanted,
    })
}

async fn ask<B>(conn: &zbus::Connection, method: &str, body: &B) -> anyhow::Result<OwnedObjectPath>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let reply = conn
        .call_method(Some(PORTAL), PATH, Some(SHORTCUTS), method, body)
        .await?;
    Ok(reply.body().deserialize()?)
}

async fn said(
    conn: &zbus::Connection,
    phase: Phase,
    message: &zbus::Message,
    events: &async_channel::Sender<Event>,
) -> anyhow::Result<Phase> {
    let header = message.header();
    let member = header.member().map(|member| member.as_str());
    let from = |path: &OwnedObjectPath| header.path().is_some_and(|at| *at == path.as_ref());

    match (phase, member) {
        (Phase::Creating { request, wanted }, Some("Response")) if from(&request) => {
            let (code, mut results): (u32, HashMap<String, OwnedValue>) =
                message.body().deserialize()?;
            if code != 0 {
                bail!("no session, code {code}");
            }

            let session: String = results
                .remove("session_handle")
                .context("a session without its handle")?
                .try_into()?;
            bind(conn, ObjectPath::try_from(session)?.into(), wanted).await
        }

        (
            Phase::Binding {
                request,
                session,
                wanted,
            },
            Some("Response"),
        ) if from(&request) => {
            let (_, mut results): (u32, HashMap<String, OwnedValue>) =
                message.body().deserialize()?;
            // Turned down, the answer lists nothing.
            let granted: Granted = match results.remove("shortcuts") {
                Some(shortcuts) => shortcuts.try_into()?,
                None => Vec::new(),
            };

            let _ = events.send(Event::Settled(settle(&wanted, &granted))).await;
            Ok(Phase::Live { session, wanted })
        }

        (Phase::Live { session, wanted }, Some("Activated")) => {
            let (at, name, _, _): (OwnedObjectPath, String, u64, HashMap<String, OwnedValue>) =
                message.body().deserialize()?;
            let pressed = wanted.iter().find(|want| name_of(want) == name);

            if let (true, Some(want)) = (at == session, pressed) {
                let _ = events.send(Event::Pressed(want.id.clone())).await;
            }
            Ok(Phase::Live { session, wanted })
        }

        (Phase::Live { session, wanted }, Some("ShortcutsChanged")) => {
            let (at, granted): (OwnedObjectPath, Granted) = message.body().deserialize()?;
            if at == session {
                let _ = events.send(Event::Settled(settle(&wanted, &granted))).await;
            }
            Ok(Phase::Live { session, wanted })
        }

        (phase, _) => Ok(phase),
    }
}

async fn drop_phase(conn: &zbus::Connection, phase: Phase) {
    let (request, session) = match phase {
        Phase::Idle => (None, None),
        Phase::Creating { request, .. } => (Some(request), None),
        Phase::Binding {
            request, session, ..
        } => (Some(request), Some(session)),
        Phase::Live { session, .. } => (None, Some(session)),
    };

    for (path, interface) in [(request, REQUEST), (session, SESSION)] {
        let Some(path) = path else {
            continue;
        };
        let _ = conn
            .call_method(Some(PORTAL), &path, Some(interface), "Close", &())
            .await;
    }
}

/// A shortcut's name with the desktop. A desktop that knows the name keeps the key it has for
/// it, so the key is part of the name and a new one is asked about again.
fn name_of(want: &Wanted) -> String {
    format!("{}@{}", want.id, want.chord)
}

fn settle(wanted: &[Wanted], granted: &Granted) -> BTreeMap<String, Held> {
    wanted
        .iter()
        .map(|want| {
            let name = name_of(want);
            let key = granted
                .iter()
                .find(|(granted, _)| *granted == name)
                .and_then(|(_, about)| about.get("trigger_description"))
                .and_then(|text| String::try_from(text.clone()).ok())
                .filter(|text| !text.is_empty());

            let held = key.map_or(Held::No, |key| Held::Yes(Some(key)));
            (want.id.clone(), held)
        })
        .collect()
}

/// A chord as the XDG shortcuts spec writes it: `CTRL+ALT+p`, the key by its xkb name.
fn trigger(chord: &str) -> Option<String> {
    let stroke = Keystroke::parse(chord).ok()?;
    let m = stroke.modifiers;

    let mut parts: Vec<String> = [
        (m.control, "CTRL"),
        (m.alt, "ALT"),
        (m.shift, "SHIFT"),
        (m.platform, "LOGO"),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, name)| name.to_string())
    .collect();

    let key = match stroke.key.as_str() {
        "space" => "space".to_string(),
        "left" => "Left".to_string(),
        "right" => "Right".to_string(),
        "up" => "Up".to_string(),
        "down" => "Down".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" => "Page_Up".to_string(),
        "pagedown" => "Page_Down".to_string(),
        "insert" => "Insert".to_string(),
        "delete" => "Delete".to_string(),
        "backspace" => "BackSpace".to_string(),
        "enter" => "Return".to_string(),
        "tab" => "Tab".to_string(),
        "escape" => "Escape".to_string(),
        "," => "comma".to_string(),
        "." => "period".to_string(),
        "/" => "slash".to_string(),
        "\\" => "backslash".to_string(),
        ";" => "semicolon".to_string(),
        "'" => "apostrophe".to_string(),
        "`" => "grave".to_string(),
        "-" => "minus".to_string(),
        "=" => "equal".to_string(),
        "+" => "plus".to_string(),
        "[" => "bracketleft".to_string(),
        "]" => "bracketright".to_string(),
        key if super::function_key(key).is_some() => key.to_uppercase(),
        key if key.chars().count() == 1 && key.chars().all(char::is_alphanumeric) => {
            key.to_string()
        }
        _ => return None,
    };
    parts.push(key);

    Some(parts.join("+"))
}

#[cfg(test)]
mod tests {
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn a_chord_is_written_as_the_spec_names_it() {
        for (chord, spec) in [
            ("ctrl-alt-p", Some("CTRL+ALT+p")),
            ("super-shift-left", Some("SHIFT+LOGO+Left")),
            ("f9", Some("F9")),
            ("ctrl-,", Some("CTRL+comma")),
            ("alt-nonsense", None),
        ] {
            assert_eq!(trigger(chord).as_deref(), spec, "{chord}");
        }
    }

    fn want(id: &str, chord: &str) -> Wanted {
        Wanted {
            id: id.into(),
            chord: chord.into(),
            label: id.into(),
            repeats: false,
        }
    }

    /// A portal that grants everything but F9, and notes what it was asked.
    #[derive(Clone, Default)]
    struct Desktop {
        bound: Arc<Mutex<Vec<Vec<String>>>>,
        closed: Arc<Mutex<u32>>,
    }

    struct Closes(Desktop);

    #[zbus::interface(name = "org.freedesktop.portal.Session")]
    impl Closes {
        fn close(&self) {
            *self.0.closed.lock().unwrap() += 1;
        }
    }

    type Options = HashMap<String, OwnedValue>;

    fn token_in(options: &Options, name: &str) -> String {
        options[name].try_clone().unwrap().try_into().unwrap()
    }

    async fn answer(conn: &zbus::Connection, path: &str, results: HashMap<&str, Value<'_>>) {
        conn.emit_signal(None::<&str>, path, REQUEST, "Response", &(0u32, results))
            .await
            .unwrap();
    }

    #[zbus::interface(name = "org.freedesktop.portal.GlobalShortcuts")]
    impl Desktop {
        #[zbus(property, name = "version")]
        fn version(&self) -> u32 {
            1
        }

        async fn create_session(
            &self,
            options: Options,
            #[zbus(connection)] conn: &zbus::Connection,
        ) -> OwnedObjectPath {
            let request = format!("{PATH}/request/{}", token_in(&options, "handle_token"));
            let session = format!(
                "{PATH}/session/{}",
                token_in(&options, "session_handle_token")
            );
            conn.object_server()
                .at(session.as_str(), Closes(self.clone()))
                .await
                .unwrap();

            let results = HashMap::from([("session_handle", Value::from(session))]);
            answer(conn, &request, results).await;
            ObjectPath::try_from(request).unwrap().into()
        }

        async fn bind_shortcuts(
            &self,
            _session: OwnedObjectPath,
            shortcuts: Granted,
            _parent: String,
            options: Options,
            #[zbus(connection)] conn: &zbus::Connection,
        ) -> OwnedObjectPath {
            let names = shortcuts.iter().map(|(name, _)| name.clone()).collect();
            self.bound.lock().unwrap().push(names);

            let granted: Vec<(String, HashMap<&str, Value>)> = shortcuts
                .iter()
                .map(|(name, about)| {
                    let trigger = token_in(about, "preferred_trigger");
                    let key = if trigger == "F9" {
                        String::new()
                    } else {
                        trigger
                    };
                    (
                        name.clone(),
                        HashMap::from([("trigger_description", Value::from(key))]),
                    )
                })
                .collect();

            let request = format!("{PATH}/request/{}", token_in(&options, "handle_token"));
            let results = HashMap::from([("shortcuts", Value::from(granted))]);
            answer(conn, &request, results).await;
            ObjectPath::try_from(request).unwrap().into()
        }
    }

    struct Bus {
        daemon: Child,
        address: String,
        _dir: tempfile::TempDir,
    }

    impl Bus {
        fn start() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let (socket, config) = (dir.path().join("bus"), dir.path().join("bus.conf"));
            std::fs::write(
                &config,
                format!(
                    "<busconfig><type>session</type><listen>unix:path={}</listen>\
                     <auth>EXTERNAL</auth><policy context=\"default\">\
                     <allow send_destination=\"*\" eavesdrop=\"true\"/>\
                     <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
                    socket.display()
                ),
            )
            .unwrap();
            let daemon = Command::new("dbus-daemon")
                .arg(format!("--config-file={}", config.display()))
                .arg("--nofork")
                .stdout(Stdio::null())
                .spawn()
                .expect("dbus-daemon on PATH");

            let until = Instant::now() + Duration::from_secs(5);
            while !socket.exists() {
                assert!(Instant::now() < until, "dbus-daemon made no socket");
                std::thread::sleep(Duration::from_millis(20));
            }

            Bus {
                daemon,
                address: format!("unix:path={}", socket.display()),
                _dir: dir,
            }
        }

        async fn connect(&self) -> zbus::Connection {
            zbus::connection::Builder::address(self.address.as_str())
                .unwrap()
                .method_timeout(Duration::from_secs(5))
                .build()
                .await
                .unwrap()
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    fn settled(event: Event) -> BTreeMap<String, Held> {
        match event {
            Event::Settled(held) => held,
            Event::Pressed(id) => panic!("{id} was pressed"),
            Event::Unavailable => panic!("no portal"),
        }
    }

    #[test]
    #[ignore = "starts a dbus-daemon"]
    fn keys_are_bound_pressed_changed_and_given_back() {
        let bus = Bus::start();

        async_io::block_on(async {
            let desktop = Desktop::default();
            let host = bus.connect().await;
            host.object_server()
                .at(PATH, desktop.clone())
                .await
                .unwrap();
            host.request_name(PORTAL).await.unwrap();

            let (asks, queue) = async_channel::unbounded();
            let (events, inbox) = async_channel::unbounded();
            let conn = bus.connect().await;
            let served = std::thread::spawn(move || {
                async_io::block_on(serve(Ok(conn), None, queue, events));
            });
            let keeper = Keeper(asks);

            keeper.ask(vec![
                want("toggle_playback", "ctrl-alt-p"),
                want("stop", "f9"),
            ]);
            let held = settled(inbox.recv().await.unwrap());
            assert_eq!(
                held["toggle_playback"],
                Held::Yes(Some("CTRL+ALT+p".into()))
            );
            assert_eq!(held["stop"], Held::No);

            // A press for a session that isn't rox's own is nobody's.
            let session = format!("{PATH}/session/rox_keys_1");
            for (at, name) in [
                (format!("{PATH}/session/other"), "stop@f9"),
                (session, "toggle_playback@ctrl-alt-p"),
            ] {
                let body = (
                    ObjectPath::try_from(at).unwrap(),
                    name,
                    0u64,
                    HashMap::<&str, Value>::new(),
                );
                host.emit_signal(None::<&str>, PATH, SHORTCUTS, "Activated", &body)
                    .await
                    .unwrap();
            }
            match inbox.recv().await.unwrap() {
                Event::Pressed(id) => assert_eq!(id, "toggle_playback"),
                _ => panic!("no press"),
            }

            keeper.ask(vec![want("toggle_playback", "ctrl-alt-o")]);
            settled(inbox.recv().await.unwrap());
            keeper.ask(Vec::new());
            assert!(settled(inbox.recv().await.unwrap()).is_empty());

            assert_eq!(
                *desktop.bound.lock().unwrap(),
                [
                    vec!["toggle_playback@ctrl-alt-p".to_string(), "stop@f9".into()],
                    vec!["toggle_playback@ctrl-alt-o".into()],
                    vec![],
                ]
            );
            assert_eq!(*desktop.closed.lock().unwrap(), 2);

            drop(keeper);
            served.join().unwrap();
        });
    }

    #[test]
    #[ignore = "starts a dbus-daemon"]
    fn a_desktop_without_the_portal_says_so() {
        let bus = Bus::start();

        async_io::block_on(async {
            let (_asks, queue) = async_channel::unbounded();
            let (events, inbox) = async_channel::unbounded();
            serve(Ok(bus.connect().await), None, queue, events).await;
            assert!(matches!(inbox.recv().await, Ok(Event::Unavailable)));
        });
    }
}
