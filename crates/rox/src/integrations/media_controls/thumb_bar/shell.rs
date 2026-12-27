use std::cell::RefCell;
use std::rc::Rc;

use gpui::{App, Subscription, Task, Window};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    DefSubclassProc, GetWindowSubclass, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass,
    THB_FLAGS, THB_ICON, THB_TOOLTIP, THBF_DISABLED, THBF_ENABLED, THUMBBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, DestroyIcon, HICON, RegisterWindowMessageW, SM_CXSMICON, WM_COMMAND, WM_NCDESTROY,
    WM_SETTINGCHANGE,
};
use windows::core::w;

use super::{Face, IDS, command, face, ink, pixels, tip_field};
use crate::integrations::media_controls::MediaCommand;
use crate::integrations::taskbar;

const SUBCLASS: usize = 1;

enum Shell {
    /// The window's taskbar button exists: after the window opens, and again each time
    /// Explorer starts, with none of what the last one was told.
    ButtonCreated,
    SettingsChanged,
}

/// What the window procedure reads. It runs inside gpui's own calls too, so it only sends.
struct Hook {
    commands: async_channel::Sender<MediaCommand>,
    shell: async_channel::Sender<Shell>,
    button_created: u32,
}

pub(in super::super) struct ThumbBar {
    hwnd: HWND,
    hook: *mut Hook,
    bar: Rc<RefCell<Bar>>,
    _shell: Task<()>,
    _language: Subscription,
}

impl ThumbBar {
    pub(in super::super) fn new(
        window: &Window,
        commands: async_channel::Sender<MediaCommand>,
        cx: &mut App,
    ) -> Option<ThumbBar> {
        let hwnd = taskbar::window_hwnd(window)?;
        let button_created = unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) };
        if button_created == 0 {
            return None;
        }

        let (shell, heard) = async_channel::unbounded();
        let hook = Box::into_raw(Box::new(Hook {
            commands,
            shell: shell.clone(),
            button_created,
        }));

        // SAFETY: `hook` lives until the subclass is gone, which `release` and WM_NCDESTROY see to.
        if !unsafe { SetWindowSubclass(hwnd, Some(procedure), SUBCLASS, hook as usize) }.as_bool() {
            log::warn!("taskbar: no preview buttons, the window can't be subclassed");
            // SAFETY: nothing else has the pointer.
            drop(unsafe { Box::from_raw(hook) });
            return None;
        }

        // The message can have come before the subclass went in.
        let _ = shell.try_send(Shell::ButtonCreated);

        let bar = Rc::new(RefCell::new(Bar {
            hwnd,
            list: None,
            light: light_taskbar(),
            playing: None,
        }));

        let listening = cx.spawn({
            let bar = bar.clone();
            async move |cx| {
                while let Ok(event) = heard.recv().await {
                    if cx.update(|cx| bar.borrow_mut().heard(event, cx)).is_err() {
                        break;
                    }
                }
            }
        });

        let language = cx.observe_global::<rox_core::settings::LanguageSwitch>({
            let bar = bar.clone();
            move |cx| bar.borrow().update(cx)
        });

        Some(ThumbBar {
            hwnd,
            hook,
            bar,
            _shell: listening,
            _language: language,
        })
    }

    pub(in super::super) fn set_playing(&self, playing: Option<bool>, cx: &App) {
        let mut bar = self.bar.borrow_mut();
        if bar.playing != playing {
            bar.playing = playing;
            bar.update(cx);
        }
    }
}

impl Drop for ThumbBar {
    fn drop(&mut self) {
        let mut installed = 0;

        // SAFETY: a window that's gone answers false. The pointer is only freed while the
        // subclass still holds it, since WM_NCDESTROY frees it otherwise.
        unsafe {
            if GetWindowSubclass(self.hwnd, Some(procedure), SUBCLASS, Some(&mut installed))
                .as_bool()
                && installed == self.hook as usize
            {
                release(self.hwnd, self.hook);
            }
        }
    }
}

struct Bar {
    hwnd: HWND,
    list: Option<ITaskbarList3>,
    light: bool,
    playing: Option<bool>,
}

impl Bar {
    fn heard(&mut self, event: Shell, cx: &App) {
        match event {
            Shell::ButtonCreated => {
                self.list = taskbar::create_list();
                self.add(cx);
            }

            Shell::SettingsChanged => {
                let light = light_taskbar();
                if self.light != light {
                    self.light = light;
                    self.update(cx);
                }
            }
        }
    }

    /// A button takes its set once, and the call fails when it already has one.
    fn add(&self, cx: &App) {
        let Some(list) = &self.list else {
            return;
        };

        let buttons = self.buttons(cx);
        if unsafe { list.ThumbBarAddButtons(self.hwnd, &buttons) }.is_err() {
            let _ = unsafe { list.ThumbBarUpdateButtons(self.hwnd, &buttons) };
        }
        discard(&buttons);
    }

    fn update(&self, cx: &App) {
        let Some(list) = &self.list else {
            return;
        };

        let buttons = self.buttons(cx);
        let _ = unsafe { list.ThumbBarUpdateButtons(self.hwnd, &buttons) };
        discard(&buttons);
    }

    fn buttons(&self, cx: &App) -> [THUMBBUTTON; 3] {
        let side = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(self.hwnd)) };
        let side = side.max(16) as u32;

        IDS.map(|id| {
            let Face { icon, tip, enabled } = face(id, self.playing);

            THUMBBUTTON {
                dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                iId: u32::from(id),
                iBitmap: 0,
                hIcon: pixels(icon, side, ink(self.light), cx)
                    .and_then(|pixels| create_icon(side, &pixels))
                    .unwrap_or_default(),
                szTip: tip_field(&tip),
                dwFlags: if enabled { THBF_ENABLED } else { THBF_DISABLED },
            }
        })
    }
}

/// `pixels` is `side` by `side` BGRA.
fn create_icon(side: u32, pixels: &[u8]) -> Option<HICON> {
    // One bit a pixel in rows of whole words. Windows goes by the alpha and still reads it.
    let mask = vec![0u8; (side.div_ceil(16) * 2 * side) as usize];

    // SAFETY: both buffers cover `side` rows at their depth.
    unsafe {
        CreateIcon(
            None,
            side as i32,
            side as i32,
            1,
            32,
            mask.as_ptr(),
            pixels.as_ptr(),
        )
    }
    .ok()
}

/// The taskbar copies the icons it's handed.
fn discard(buttons: &[THUMBBUTTON]) {
    for button in buttons {
        if !button.hIcon.is_invalid() {
            let _ = unsafe { DestroyIcon(button.hIcon) };
        }
    }
}

/// The taskbar's own theme, which can differ from the one apps are asked to use. Windows
/// before 1903 has no such value and a dark taskbar.
fn light_taskbar() -> bool {
    let mut light = 0u32;
    let mut bytes = size_of::<u32>() as u32;

    // SAFETY: `bytes` is the size of `light`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut bytes),
        )
    };

    status == ERROR_SUCCESS && light != 0
}

/// # Safety
/// `hook` is the one the subclass was installed with, and is not used again.
unsafe fn release(hwnd: HWND, hook: *mut Hook) {
    unsafe {
        let _ = RemoveWindowSubclass(hwnd, Some(procedure), SUBCLASS);
        drop(Box::from_raw(hook));
    }
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    hook: usize,
) -> LRESULT {
    let hook = hook as *mut Hook;

    if message == WM_NCDESTROY {
        // SAFETY: the last message a window gets, so nothing reads the hook after it.
        unsafe { release(hwnd, hook) };
        return unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
    }

    // SAFETY: installed, so not released yet. The borrow ends before the window's own procedure
    // runs, since that can close the window and drop the ThumbBar.
    let handled = unsafe { &*hook }.hears(message, wparam);
    if handled {
        return LRESULT(0);
    }

    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

impl Hook {
    /// Whether the message was a click on one of the buttons, and so is dealt with.
    fn hears(&self, message: u32, wparam: WPARAM) -> bool {
        if message == self.button_created {
            let _ = self.shell.try_send(Shell::ButtonCreated);
            return false;
        }

        match message {
            WM_COMMAND => {
                let Some(command) = command(wparam.0) else {
                    return false;
                };
                let _ = self.commands.try_send(command);
                true
            }

            WM_SETTINGCHANGE => {
                let _ = self.shell.try_send(Shell::SettingsChanged);
                false
            }

            _ => false,
        }
    }
}
