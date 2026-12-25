//! Carbon's hotkeys, which need no permission from the user. Its events arrive on the main
//! thread, where everything here runs.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::rc::Rc;

use gpui::{App, Keystroke};

use super::{Event, Held, Wanted};

const NO_ERR: i32 = 0;
const EVENT_NOT_HANDLED: i32 = -9874;

const CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const HOT_KEY_PRESSED: u32 = 5;
const PARAM_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
const TYPE_HOT_KEY_ID: u32 = u32::from_be_bytes(*b"hkid");
const SIGNATURE: u32 = u32::from_be_bytes(*b"rox ");

const CMD: u32 = 0x100;
const SHIFT: u32 = 0x200;
const OPTION: u32 = 0x800;
const CONTROL: u32 = 0x1000;

const SPACE_KEY: u16 = 0x31;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

type HotKey = *mut c_void;
type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;

    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: Handler,
        count: usize,
        types: *const EventType,
        data: *mut c_void,
        installed: *mut *mut c_void,
    ) -> i32;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        kind: u32,
        actual_kind: *mut u32,
        size: usize,
        actual_size: *mut usize,
        out: *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        code: u32,
        modifiers: u32,
        id: HotKeyId,
        target: *mut c_void,
        options: u32,
        out: *mut HotKey,
    ) -> i32;
    fn UnregisterEventHotKey(key: HotKey) -> i32;

    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
    fn TISGetInputSourceProperty(source: *mut c_void, name: *const c_void) -> *mut c_void;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const c_void,
        code: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead_keys: *mut u32,
        capacity: usize,
        length: *mut usize,
        out: *mut u16,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
    fn CFRelease(object: *const c_void);
}

/// What the event handler reads: the command each registered number runs.
struct Pressed {
    commands: RefCell<BTreeMap<u32, String>>,
    events: async_channel::Sender<Event>,
}

pub(super) struct Keeper {
    pressed: Rc<Pressed>,
    keys: RefCell<Vec<HotKey>>,
    /// Never the same number twice, so a late press of a dropped key runs nothing.
    next: Cell<u32>,
}

impl Keeper {
    pub(super) fn ask(&self, wanted: Vec<Wanted>) {
        for key in self.keys.borrow_mut().drain(..) {
            unsafe { UnregisterEventHotKey(key) };
        }
        self.pressed.commands.borrow_mut().clear();

        let layout = Layout::current();
        let held = wanted
            .into_iter()
            .map(|want| {
                let held = match self.register(&want, layout.as_ref()) {
                    true => Held::Yes(None),
                    false => Held::No,
                };
                (want.id, held)
            })
            .collect();
        let _ = self.pressed.events.try_send(Event::Settled(held));
    }

    fn register(&self, want: &Wanted, layout: Option<&Layout>) -> bool {
        let typed = |key: &str, command| layout?.key_for(key, command);
        let Some((code, modifiers)) = key_of(&want.chord, typed) else {
            return false;
        };

        let number = self.next.get();
        self.next.set(number + 1);

        let id = HotKeyId {
            signature: SIGNATURE,
            id: number,
        };
        let mut key: HotKey = std::ptr::null_mut();
        let status = unsafe {
            RegisterEventHotKey(
                u32::from(code),
                modifiers,
                id,
                GetApplicationEventTarget(),
                0,
                &mut key,
            )
        };
        if status != NO_ERR || key.is_null() {
            log::warn!("global keys: macOS didn't take {}: {status}", want.chord);
            return false;
        }

        self.keys.borrow_mut().push(key);
        self.pressed
            .commands
            .borrow_mut()
            .insert(number, want.id.clone());
        true
    }
}

pub(super) fn start(events: async_channel::Sender<Event>, _cx: &mut App) -> Option<Keeper> {
    let pressed = Rc::new(Pressed {
        commands: RefCell::default(),
        events,
    });
    let types = [EventType {
        class: CLASS_KEYBOARD,
        kind: HOT_KEY_PRESSED,
    }];

    // The handler stays for as long as rox runs, and so does what it points at.
    let data = Rc::into_raw(pressed.clone()).cast_mut().cast::<c_void>();
    let status = unsafe {
        InstallEventHandler(
            GetApplicationEventTarget(),
            on_press,
            types.len(),
            types.as_ptr(),
            data,
            std::ptr::null_mut(),
        )
    };
    if status != NO_ERR {
        log::warn!("global keys: no handler for them: {status}");
        drop(unsafe { Rc::from_raw(data.cast::<Pressed>().cast_const()) });
        return None;
    }

    Some(Keeper {
        pressed,
        keys: RefCell::default(),
        next: Cell::new(1),
    })
}

extern "C" fn on_press(_call: *mut c_void, event: *mut c_void, data: *mut c_void) -> i32 {
    let mut id = HotKeyId::default();
    let status = unsafe {
        GetEventParameter(
            event,
            PARAM_DIRECT_OBJECT,
            TYPE_HOT_KEY_ID,
            std::ptr::null_mut(),
            size_of::<HotKeyId>(),
            std::ptr::null_mut(),
            (&raw mut id).cast(),
        )
    };
    if status != NO_ERR || id.signature != SIGNATURE {
        return EVENT_NOT_HANDLED;
    }

    let pressed = unsafe { &*data.cast::<Pressed>() };
    if let Some(command) = pressed.commands.borrow().get(&id.id) {
        let _ = pressed.events.try_send(Event::Pressed(command.clone()));
    }
    NO_ERR
}

/// A chord as a key code and Carbon's modifiers. `typed` finds the key that types a character,
/// and whether that takes Shift.
fn key_of(chord: &str, typed: impl Fn(&str, bool) -> Option<(u16, bool)>) -> Option<(u16, u32)> {
    let stroke = Keystroke::parse(chord).ok()?;
    let m = stroke.modifiers;

    let mut modifiers = 0;
    for (on, flag) in [
        (m.platform, CMD),
        (m.shift, SHIFT),
        (m.alt, OPTION),
        (m.control, CONTROL),
    ] {
        if on {
            modifiers |= flag;
        }
    }

    let code = match stroke.key.as_str() {
        "space" => SPACE_KEY,
        "enter" => 0x24,
        "tab" => 0x30,
        "backspace" => 0x33,
        "escape" => 0x35,
        "insert" => 0x72,
        "home" => 0x73,
        "pageup" => 0x74,
        "delete" => 0x75,
        "end" => 0x77,
        "pagedown" => 0x79,
        "left" => 0x7b,
        "right" => 0x7c,
        "down" => 0x7d,
        "up" => 0x7e,

        key => match super::function_key(key) {
            Some(number) => function_code(number)?,

            None => {
                let (code, shifted) = typed(key, m.platform)?;
                if shifted {
                    modifiers |= SHIFT;
                }
                code
            }
        },
    };

    Some((code, modifiers))
}

/// Mac keyboards stop at F20.
fn function_code(number: u16) -> Option<u16> {
    const CODES: [u16; 20] = [
        0x7a, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6d, 0x67, 0x6f, 0x69, 0x6b, 0x71,
        0x6a, 0x40, 0x4f, 0x50, 0x5a,
    ];
    CODES.get(usize::from(number.checked_sub(1)?)).copied()
}

/// The current keyboard layout. A hotkey is a place on the keyboard, and a chord is recorded as
/// the character that place types.
struct Layout {
    source: *mut c_void,
    data: *const c_void,
}

impl Layout {
    fn current() -> Option<Self> {
        let source = unsafe { TISCopyCurrentKeyboardLayoutInputSource() };
        if source.is_null() {
            return None;
        }

        let mut layout = Layout {
            source,
            data: std::ptr::null(),
        };
        let data = unsafe { TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) };
        if data.is_null() {
            return None;
        }

        layout.data = unsafe { CFDataGetBytePtr(data) }.cast();
        (!layout.data.is_null()).then_some(layout)
    }

    /// Some layouts type other characters with Cmd held, and gpui records a Cmd chord by those.
    /// It does the same for any chord on a layout that types no Latin letters.
    fn key_for(&self, key: &str, command: bool) -> Option<(u16, bool)> {
        const PLAIN: u32 = 0;
        const WITH_CMD: u32 = 1;
        const WITH_SHIFT: u32 = 2;

        let layers = match command {
            true => [WITH_CMD, PLAIN],
            false => [PLAIN, WITH_CMD],
        };
        for layer in layers {
            for shift in [0, WITH_SHIFT] {
                let code = (0..0x80).find(|code| self.types(*code, layer | shift) == key);
                if let Some(code) = code {
                    return Some((code, shift != 0));
                }
            }
        }

        None
    }

    fn types(&self, code: u16, modifiers: u32) -> String {
        const KEY_DOWN: u16 = 0;
        let keyboard = u32::from(unsafe { LMGetKbdType() });

        let mut dead_keys = 0;
        let mut length = 0;
        let mut typed = [0u16; 4];
        let mut press = |code| unsafe {
            UCKeyTranslate(
                self.data,
                code,
                KEY_DOWN,
                modifiers,
                keyboard,
                0,
                &mut dead_keys,
                typed.len(),
                &mut length,
                typed.as_mut_ptr(),
            );
            dead_keys
        };

        // An accent waits for its letter, and Space makes it type itself.
        if press(code) != 0 {
            press(SPACE_KEY);
        }
        String::from_utf16_lossy(&typed[..length.min(typed.len())])
    }
}

impl Drop for Layout {
    fn drop(&mut self) {
        unsafe { CFRelease(self.source) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chord_becomes_its_key_code_and_modifiers() {
        let typed = |key: &str, _| match key {
            "p" => Some((0x23, false)),
            "!" => Some((0x12, true)),
            _ => None,
        };

        for (chord, wanted) in [
            ("cmd-alt-p", Some((0x23, CMD | OPTION))),
            ("ctrl-!", Some((0x12, CONTROL | SHIFT))),
            ("ctrl-left", Some((0x7b, CONTROL))),
            ("f13", Some((0x69, 0))),
            ("f24", None),
            ("ctrl-nonsense", None),
        ] {
            assert_eq!(key_of(chord, typed), wanted, "{chord}");
        }
    }

    #[test]
    fn the_current_layout_finds_its_own_keys() {
        let layout = Layout::current().expect("a keyboard layout");
        let typed = layout.types(0, 0);
        assert_eq!(layout.key_for(&typed, false), Some((0, false)));
    }
}
