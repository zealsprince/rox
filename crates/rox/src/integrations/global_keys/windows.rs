use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use gpui::{App, Keystroke};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
    VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_INSERT, VK_LEFT, VK_NEXT,
    VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP, VkKeyScanW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY, WM_USER,
};

use super::{Event, Held, Wanted};

const WM_ROX_KEYS: u32 = WM_APP + 1;

/// Windows sends a hotkey to the thread that registered it, so one thread does both.
pub(super) struct Keeper {
    thread: u32,
    asked: Arc<Mutex<Vec<Wanted>>>,
}

impl Keeper {
    pub(super) fn ask(&self, wanted: Vec<Wanted>) {
        *self.asked.lock().unwrap_or_else(PoisonError::into_inner) = wanted;
        unsafe { PostThreadMessageW(self.thread, WM_ROX_KEYS, 0, 0) };
    }
}

pub(super) fn start(events: async_channel::Sender<Event>, _cx: &mut App) -> Option<Keeper> {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (ready, up) = std::sync::mpsc::channel();

    let theirs = asked.clone();
    std::thread::Builder::new()
        .name("rox-global-keys".into())
        .spawn(move || {
            // PostThreadMessage drops messages for a thread with no queue yet, so force one first.
            let mut probe = MSG::default();
            unsafe {
                PeekMessageW(
                    &mut probe,
                    std::ptr::null_mut(),
                    WM_USER,
                    WM_USER,
                    PM_NOREMOVE,
                )
            };

            if ready.send(unsafe { GetCurrentThreadId() }).is_ok() {
                run(&theirs, &events);
            }
        })
        .ok()?;

    let thread = up.recv().ok()?;
    Some(Keeper { thread, asked })
}

fn run(asked: &Mutex<Vec<Wanted>>, events: &async_channel::Sender<Event>) {
    let mut wanted: Vec<Wanted> = Vec::new();

    loop {
        let mut msg = MSG::default();
        if unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } <= 0 {
            return;
        }

        match msg.message {
            WM_ROX_KEYS => {
                for ix in 0..wanted.len() {
                    unsafe { UnregisterHotKey(std::ptr::null_mut(), ix as i32) };
                }

                wanted = asked.lock().unwrap_or_else(PoisonError::into_inner).clone();
                let held: BTreeMap<_, _> = wanted
                    .iter()
                    .enumerate()
                    .map(|(ix, want)| (want.id.clone(), register(ix, want)))
                    .collect();
                let _ = events.try_send(Event::Settled(held));
            }

            WM_HOTKEY => {
                if let Some(want) = wanted.get(msg.wParam) {
                    let _ = events.try_send(Event::Pressed(want.id.clone()));
                }
            }

            _ => {}
        }
    }
}

fn register(ix: usize, want: &Wanted) -> Held {
    let Some((modifiers, key)) = key_of(&want.chord) else {
        return Held::No;
    };
    let modifiers = match want.repeats {
        true => modifiers,
        false => modifiers | MOD_NOREPEAT,
    };

    let taken = unsafe { RegisterHotKey(std::ptr::null_mut(), ix as i32, modifiers, key) } == 0;
    match taken {
        true => Held::No,
        false => Held::Yes(None),
    }
}

fn key_of(chord: &str) -> Option<(u32, u32)> {
    let stroke = Keystroke::parse(chord).ok()?;
    let m = stroke.modifiers;

    let mut modifiers = 0;
    for (on, flag) in [
        (m.control, MOD_CONTROL),
        (m.alt, MOD_ALT),
        (m.shift, MOD_SHIFT),
        (m.platform, MOD_WIN),
    ] {
        if on {
            modifiers |= flag;
        }
    }

    let key = match stroke.key.as_str() {
        "space" => VK_SPACE,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        "insert" => VK_INSERT,
        "delete" => VK_DELETE,
        "backspace" => VK_BACK,
        "enter" => VK_RETURN,
        "tab" => VK_TAB,
        "escape" => VK_ESCAPE,

        key => match super::function_key(key) {
            Some(number) => VK_F1 + number - 1,
            None => typed(key, &mut modifiers)?,
        },
    };

    Some((modifiers, u32::from(key)))
}

/// The key that types a character on the current layout, with the Shift it takes.
fn typed(key: &str, modifiers: &mut u32) -> Option<u16> {
    let mut units = key.encode_utf16();
    let (Some(unit), None) = (units.next(), units.next()) else {
        return None;
    };

    let scan = unsafe { VkKeyScanW(unit) };
    if scan == -1 {
        return None;
    }
    if scan & 0x100 != 0 {
        *modifiers |= MOD_SHIFT;
    }
    Some((scan & 0xff) as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chord_becomes_its_modifiers_and_key() {
        assert_eq!(
            key_of("ctrl-alt-p"),
            Some((MOD_CONTROL | MOD_ALT, u32::from(b'P')))
        );
        assert_eq!(key_of("f13"), Some((0, u32::from(VK_F1) + 12)));
        assert_eq!(key_of("alt-left"), Some((MOD_ALT, u32::from(VK_LEFT))));
        assert_eq!(key_of("ctrl-nonsense"), None);
    }
}
