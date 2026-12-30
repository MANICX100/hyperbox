//! The system's emoji panel. Windows has no call that opens it: Hyperbox presses its key, Win+.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_LWIN,
    VK_OEM_PERIOD,
};

fn key(code: VIRTUAL_KEY, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// False when the press did not go out, or when it just came back to Hyperbox: Windows did not
/// take it, so there is no panel.
pub fn show() -> bool {
    static PRESSED: Mutex<Option<Instant>> = Mutex::new(None);
    let mut pressed = PRESSED.lock().unwrap_or_else(|e| e.into_inner());
    if pressed.is_some_and(|at| at.elapsed() < Duration::from_millis(500)) {
        *pressed = None;
        return false;
    }
    let keys = [
        key(VK_LWIN, 0),
        key(VK_OEM_PERIOD, 0),
        key(VK_OEM_PERIOD, KEYEVENTF_KEYUP),
        key(VK_LWIN, KEYEVENTF_KEYUP),
    ];
    // SAFETY: the pointer and the count are those of `keys`, and the size is that of its items.
    let sent = unsafe {
        SendInput(
            keys.len() as u32,
            keys.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    let ok = sent == keys.len() as u32;
    *pressed = ok.then(Instant::now);
    ok
}
