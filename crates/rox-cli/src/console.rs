//! A release rox.exe is a GUI-subsystem program, so Windows gives it no console and its output
//! goes nowhere. `rox ctl` borrows the console of the terminal that started it.

#[cfg(windows)]
pub fn attach() {
    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
    };

    // SAFETY: both calls take plain values and only read or set this process's console state.
    unsafe {
        // A redirect or a pipe already handed over its handle, and that's where output belongs.
        if !GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            return;
        }

        // Started from Explorer there's no parent console, and the call fails with nothing lost.
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
pub fn attach() {}
