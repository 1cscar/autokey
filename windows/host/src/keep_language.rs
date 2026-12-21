//! 接管輸入法, the part a list cannot do (docs/spec/windows-tip.md §6.15). Windows may keep an input method loaded that is on no list the user
//! sees (measured: Microsoft Pinyin on a machine whose system locale is Simplified Chinese), and after a permission prompt it gives that one to
//! newly opened browsers. While the takeover is on, the window with the keyboard gets this input method back. Nothing is uninstalled or written.
use crate::takeover::{self, State};
use shanjie_win_proto::ids::IDS;
use std::cell::Cell;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetGUIThreadInfo, GetMessageW, GetWindowThreadProcessId, SetTimer, EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, GUITHREADINFO, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

/// zh-TW, the language of this input method.
const OURS: u16 = 0x0404;
/// A window that keeps its other language is left alone after this many tries, until another one has the keyboard.
const TRIES: u32 = 3;
/// Finds a change of language that came without a change of focus.
const CHECK_MS: u32 = 1000;

/// What to do for the thread `thread` with the keyboard, whose language is `lang` (0: Windows does not say). `tried` is the last thread
/// helped and how often; the new value of it, and whether to help now.
fn decide(lang: u16, thread: u32, tried: (u32, u32)) -> ((u32, u32), bool) {
    if lang == OURS {
        return ((0, 0), false);
    }
    let n = if tried.0 == thread { tried.1 } else { 0 };
    if lang == 0 || thread == 0 || n >= TRIES {
        return ((thread, n), false);
    }
    ((thread, n + 1), true)
}

thread_local!(static TRIED: Cell<(u32, u32)> = const { Cell::new((0, 0)) });

fn check() {
    let mut g = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // SAFETY: a sized out structure; plain queries of the foreground thread.
    let (thread, lang) = unsafe {
        if GetGUIThreadInfo(0, &mut g).is_err() {
            return;
        }
        let w = if g.hwndFocus.is_invalid() { g.hwndActive } else { g.hwndFocus };
        let t = if w.is_invalid() { 0 } else { GetWindowThreadProcessId(w, None) };
        (t, if t == 0 { 0 } else { GetKeyboardLayout(t).0 as usize as u16 })
    };
    let (tried, help) = decide(lang, thread, TRIED.get());
    if !help {
        TRIED.set(tried);
    } else if takeover::state() == State::On {
        TRIED.set(tried);
        takeover::activate(IDS.clsid, IDS.profile);
    }
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    crate::guard::run((), check);
}

/// Never returns: a message loop for the focus events and a slow timer.
pub fn watch() {
    // SAFETY: an out-of-context hook on this thread, which pumps messages for the life of the process; a thread timer.
    unsafe {
        for e in [EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_FOCUS] {
            let _ = SetWinEventHook(e, e, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        SetTimer(None, 0, CHECK_MS, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.hwnd.is_invalid() {
                crate::guard::run((), check);
            } else {
                DispatchMessageW(&m);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_language_is_answered_and_not_for_ever() {
        assert_eq!(decide(0x0404, 7, (7, 2)), ((0, 0), false), "ours: the count starts over");
        assert_eq!(decide(0, 7, (0, 0)), ((7, 0), false), "Windows does not say");
        let (mut tried, mut helped) = ((0, 0), 0);
        for _ in 0..10 {
            let (t, h) = decide(0x0804, 7, tried);
            tried = t;
            helped += u32::from(h);
        }
        assert_eq!(helped, TRIES);
        assert_eq!(decide(0x0409, 8, tried), ((8, 1), true), "another window is helped");
    }
}
