use gpui::App;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use rox_core::settings;

pub(crate) fn reread(cx: &mut App) {
    platform::read(cx);
}

#[cfg(target_os = "linux")]
mod platform {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use gpui::{App, WindowAppearance};
    use zbus::zvariant::{OwnedValue, Value};

    use super::settings;
    use crate::integrations::session_bus::{self, Waiter};

    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const SETTINGS: &str = "org.freedesktop.portal.Settings";

    static BUS: Mutex<Option<zbus::Connection>> = Mutex::new(None);

    static READ_BEFORE: AtomicBool = AtomicBool::new(false);

    // gpui reads the light or dark setting once, at launch, and never again if there was no bus.
    static APPEARANCE_MISSED: AtomicBool = AtomicBool::new(false);

    pub(super) fn read(cx: &mut App) {
        let first = !READ_BEFORE.swap(true, Ordering::Relaxed);
        let missed = APPEARANCE_MISSED.load(Ordering::Relaxed);

        let executor = cx.background_executor().clone();
        let asked = cx.background_executor().spawn(async move {
            let conn = connection(&executor).await?;
            let reduces = ask(&conn).await;
            let dark = if missed {
                prefers_dark(&conn).await
            } else {
                None
            };
            Some((reduces, dark))
        });

        cx.spawn(async move |cx| {
            let asked = asked.await;

            cx.update(|cx| {
                let Some((reduces, dark)) = asked else {
                    settings::note_system_reduces_motion(false, cx);

                    // gpui reads at launch too, so no bus here is taken to mean its read
                    // found none.
                    if first {
                        APPEARANCE_MISSED.store(true, Ordering::Relaxed);
                        session_bus::when_bus_appears(Waiter::Appearance, cx, super::reread);
                    }
                    return;
                };

                settings::note_system_reduces_motion(reduces.unwrap_or(false), cx);

                // The held connection dies with the bus, and reads on it would only fail.
                session_bus::when_bus_lost(Waiter::Appearance, cx, |cx| {
                    *BUS.lock().unwrap() = None;
                    session_bus::when_bus_returns(Waiter::Appearance, cx, super::reread);
                });

                if let Some(dark) = dark {
                    let appearance = if dark {
                        WindowAppearance::Dark
                    } else {
                        WindowAppearance::Light
                    };
                    settings::note_os_appearance(appearance, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    async fn ask(conn: &zbus::Connection) -> Option<bool> {
        if let Some(value) = read_one(conn, "org.freedesktop.appearance", "reduced-motion").await {
            return reduced_motion(&value);
        }

        let value = read_one(conn, "org.gnome.desktop.interface", "enable-animations").await?;
        animations_enabled(&value).map(|on| !on)
    }

    async fn prefers_dark(conn: &zbus::Connection) -> Option<bool> {
        let value = read_one(conn, "org.freedesktop.appearance", "color-scheme").await?;
        color_scheme_dark(&value)
    }

    async fn connection(executor: &gpui::BackgroundExecutor) -> Option<zbus::Connection> {
        let held = BUS.lock().unwrap().clone();
        if held.is_some() {
            return held;
        }

        match session_bus::connect(executor).await {
            Ok(conn) => {
                *BUS.lock().unwrap() = Some(conn.clone());
                Some(conn)
            }
            Err(e) => {
                log::debug!("reduce motion: no session bus, no system preference: {e}");
                None
            }
        }
    }

    async fn read_one(conn: &zbus::Connection, namespace: &str, key: &str) -> Option<OwnedValue> {
        let reply = conn
            .call_method(
                Some(PORTAL),
                PATH,
                Some(SETTINGS),
                "ReadOne",
                &(namespace, key),
            )
            .await
            .inspect_err(|e| log::debug!("desktop settings: no {namespace} {key} here: {e}"))
            .ok()?;

        reply.body().deserialize::<OwnedValue>().ok()
    }

    fn inner<'a>(value: &'a Value<'a>) -> &'a Value<'a> {
        match value {
            Value::Value(boxed) => inner(boxed),
            other => other,
        }
    }

    pub(super) fn reduced_motion(value: &Value<'_>) -> Option<bool> {
        match inner(value) {
            Value::U32(n) => Some(*n == 1),
            _ => None,
        }
    }

    /// The portal's color-scheme: 1 prefers dark, and 0 (no preference) and 2 read as light,
    /// the way gpui maps them.
    pub(super) fn color_scheme_dark(value: &Value<'_>) -> Option<bool> {
        match inner(value) {
            Value::U32(n) => Some(*n == 1),
            _ => None,
        }
    }

    pub(super) fn animations_enabled(value: &Value<'_>) -> Option<bool> {
        match inner(value) {
            Value::Bool(on) => Some(*on),
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_portal_key_reads_one_as_reduce_and_anything_else_as_none() {
            assert_eq!(reduced_motion(&Value::U32(1)), Some(true));
            assert_eq!(reduced_motion(&Value::U32(0)), Some(false));
            assert_eq!(reduced_motion(&Value::U32(7)), Some(false));
            assert_eq!(
                reduced_motion(&Value::Value(Box::new(Value::U32(1)))),
                Some(true)
            );
            assert_eq!(reduced_motion(&Value::Bool(true)), None);
        }

        #[test]
        fn only_a_color_scheme_of_one_reads_as_dark() {
            assert_eq!(color_scheme_dark(&Value::U32(1)), Some(true));
            assert_eq!(color_scheme_dark(&Value::U32(0)), Some(false));
            assert_eq!(color_scheme_dark(&Value::U32(2)), Some(false));
            assert_eq!(
                color_scheme_dark(&Value::Value(Box::new(Value::U32(1)))),
                Some(true)
            );
            assert_eq!(color_scheme_dark(&Value::Bool(true)), None);
        }

        #[test]
        fn gnome_reduces_motion_when_animations_are_off() {
            assert_eq!(animations_enabled(&Value::Bool(false)), Some(false));
            assert_eq!(animations_enabled(&Value::Bool(true)), Some(true));
            assert_eq!(animations_enabled(&Value::U32(0)), None);
        }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use gpui::App;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    use windows_sys::core::BOOL;

    use super::settings;

    pub(super) fn read(cx: &mut App) {
        let mut on: BOOL = 1;
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL through pvParam, which points at `on`.
        let read = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut on as *mut BOOL).cast(),
                0,
            )
        };
        settings::note_system_reduces_motion(read != 0 && on == 0, cx);
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod platform {
    use gpui::App;

    pub(super) fn read(_: &mut App) {}
}
