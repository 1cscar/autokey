//! The status page (docs/spec/windows-tip.md §7): which input method this program's window has, the ones on the user's list, the keys
//! Windows itself switches them with, and whether the resident host runs. Switching goes through Windows (`ActivateProfile` for the
//! session); no list, default or key of Windows is written here.
use crate::json::JsonWriter;

/// One input method of the user's list. `id` is what `activate` takes back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Method {
    pub id: String,
    pub name: String,
    pub active: bool,
    pub ours: bool,
}

/// `HKCU\Keyboard Layout\Toggle`: what a key code of Windows means. With no value Windows uses its own default.
pub(crate) fn toggle_key(code: Option<&str>, default: &'static str) -> &'static str {
    match code.map(str::trim) {
        None | Some("") => default,
        Some("1") => "左 Alt + Shift",
        Some("2") => "Ctrl + Shift",
        Some("4") => "重音符號鍵（`）",
        Some(_) => "",
    }
}

/// A key of `HKCU\Control Panel\Input Method\Hot Keys` (`Key Modifiers`, `Virtual Key`) as text; empty when none is set.
pub(crate) fn hot_key_text(modifiers: u32, vk: u32) -> String {
    let key = match vk {
        0x20 => "空白鍵".to_owned(),
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => return String::new(),
    };
    let mut s = String::new();
    for (bit, name) in [(2, "Ctrl + "), (1, "Alt + "), (4, "Shift + ")] {
        if modifiers & bit != 0 {
            s.push_str(name);
        }
    }
    s + &key
}

/// The keys that switch input methods, in words. `Win + 空白鍵` is fixed by Windows.
pub(crate) fn switch_keys(language: Option<&str>, layout: Option<&str>) -> String {
    let mut keys = vec!["Win + 空白鍵"];
    for k in [toggle_key(language, "左 Alt + Shift"), toggle_key(layout, "Ctrl + Shift")] {
        if !k.is_empty() && !keys.contains(&k) {
            keys.push(k);
        }
    }
    keys.join("、")
}

/// `takeover`: 0 off, 1 on, 2 paused (§6.12); part of the page's state so that the page redraws when it changes.
pub(crate) fn build_status_json(host_running: bool, models_missing: bool, takeover: u32, methods: &[Method], switch_keys: &str, ime_toggle: &str) -> String {
    let mut j = JsonWriter::new();
    j.obj(|o| {
        o.kv_bool("host_running", host_running);
        o.kv_bool("models_missing", models_missing);
        o.kv_u32("takeover", takeover);
        o.kv_str("switch_keys", switch_keys);
        o.kv_str("ime_toggle", ime_toggle);
        o.kv_arr("methods", |a| {
            for m in methods {
                a.elem_obj(|o| {
                    o.kv_str("id", &m.id);
                    o.kv_str("name", &m.name);
                    o.kv_bool("active", m.active);
                    o.kv_bool("ours", m.ours);
                });
            }
        });
    });
    j.into_string()
}

#[cfg(windows)]
pub(crate) use win::{activate, open_keyboard_settings, start_host, status_json};

#[cfg(windows)]
mod win {
    use super::*;
    use crate::token;
    use shanjie_win_proto::{self as proto, ids::IDS};
    use std::os::windows::process::CommandExt;
    use windows::core::{w, IUnknown, Result, GUID, PCWSTR};
    use windows::Win32::Foundation::{GetLastError, ERROR_FILE_NOT_FOUND, HWND};
    use windows::Win32::Globalization::{GetLocaleInfoW, LocaleNameToLCID, LOCALE_SLOCALIZEDLANGUAGENAME};
    use windows::Win32::System::Com::{CoCreateInstance, CoGetClassObject, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};
    use windows::Win32::System::Pipes::WaitNamedPipeW;
    use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::TextServices::{
        CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr, ITfInputProcessorProfiles, GUID_TFCAT_TIP_KEYBOARD, TF_INPUTPROCESSORPROFILE, TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
        TF_IPPMF_FORSESSION, TF_IPP_FLAG_ENABLED, TF_PROFILETYPE_INPUTPROCESSOR, TF_PROFILETYPE_KEYBOARDLAYOUT,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows_core::Interface;

    /// The host's pipe is there. No connection is made.
    pub(crate) fn host_running() -> bool {
        let Some(name) = token::process_facts().and_then(|me| token::sid_string(&me.user).map(|sid| proto::pipe_name(&sid, me.session))) else { return false };
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: NUL-terminated; waits 1 ms at most; the error is read at once.
        unsafe { WaitNamedPipeW(PCWSTR(name.as_ptr()), 1).as_bool() || GetLastError() != ERROR_FILE_NOT_FOUND }
    }

    /// Has Windows start the host (its COM class), or starts it beside this program when the class is not registered. Blocks until the
    /// host has answered Windows: call it from a background thread. Whether the host is there afterwards.
    pub(crate) fn start_host() -> bool {
        if host_running() {
            return true;
        }
        // SAFETY: COM is initialised and left on this thread; the class object is released before that.
        unsafe {
            let inited = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let class: Result<IUnknown> = CoGetClassObject(&GUID::from_u128(IDS.host_class), CLSCTX_LOCAL_SERVER, None);
            drop(class);
            if inited {
                CoUninitialize();
            }
        }
        if host_running() {
            return true;
        }
        const DETACHED_PROCESS: u32 = 8;
        let Some(host) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("shanjie-host.exe"))) else { return false };
        if std::process::Command::new(host).arg("--resident").creation_flags(DETACHED_PROCESS).spawn().is_err() {
            return false;
        }
        for _ in 0..50 {
            if host_running() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        false
    }

    /// `f` with COM on this thread (the window's thread has it already, then the second call is only counted).
    fn with_com<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
        // SAFETY: balanced below when it succeeded.
        let inited = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let r = f();
        if inited {
            // SAFETY: pairs the call above.
            unsafe { CoUninitialize() };
        }
        r
    }

    fn language_name(langid: u16) -> String {
        let mut buf = [0u16; 128];
        // SAFETY: a live buffer.
        let n = unsafe { GetLocaleInfoW(u32::from(langid), LOCALE_SLOCALIZEDLANGUAGENAME, Some(&mut buf)) } as usize;
        String::from_utf16_lossy(&buf[..n.saturating_sub(1).min(buf.len())])
    }

    fn id_of(p: &TF_INPUTPROCESSORPROFILE) -> String {
        format!("{}|{}|{:x}|{:x}|{:x}", p.dwProfileType, p.langid, p.clsid.to_u128(), p.guidProfile.to_u128(), p.hkl.0 as usize)
    }

    /// The languages the user has added in Windows Settings. Windows also calls input methods of other languages enabled, and may keep
    /// their layouts loaded; its own list leaves them out.
    fn languages() -> Vec<u16> {
        crate::reg::read_user_languages().iter().map(|tag| language_id(tag)).filter(|&l| l != 0).collect()
    }

    /// The language id of a tag such as `zh-Hant-TW`; 0 when Windows does not know it or it has none of its own.
    pub(super) fn language_id(tag: &str) -> u16 {
        let w: Vec<u16> = tag.encode_utf16().chain([0]).collect();
        // SAFETY: NUL-terminated.
        match unsafe { LocaleNameToLCID(PCWSTR(w.as_ptr()), 0) } as u16 {
            0x1000 => 0, // LOCALE_CUSTOM_UNSPECIFIED: shared by every language without an id
            id => id,
        }
    }

    fn methods() -> Result<Vec<Method>> {
        let languages = languages();
        with_com(|| {
            // SAFETY: plain COM calls with live arguments.
            unsafe {
                let mgr: ITfInputProcessorProfileMgr = CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
                let names: ITfInputProcessorProfiles = mgr.cast()?;
                let mut now = TF_INPUTPROCESSORPROFILE::default();
                let now = mgr.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut now).is_ok().then(|| id_of(&now));
                let list = mgr.EnumProfiles(0)?;
                let mut out: Vec<Method> = Vec::new();
                loop {
                    let mut one = [TF_INPUTPROCESSORPROFILE::default()];
                    let mut got = 0u32;
                    if list.Next(&mut one, &mut got).is_err() || got == 0 {
                        break;
                    }
                    let p = &one[0];
                    if p.dwFlags & TF_IPP_FLAG_ENABLED == 0 || p.catid != GUID_TFCAT_TIP_KEYBOARD || (!languages.is_empty() && !languages.contains(&p.langid)) {
                        continue;
                    }
                    let language = language_name(p.langid);
                    let name = if p.dwProfileType == TF_PROFILETYPE_INPUTPROCESSOR {
                        let d = names.GetLanguageProfileDescription(&p.clsid, p.langid, &p.guidProfile).map(|b| b.to_string()).unwrap_or_default();
                        if d.is_empty() { language } else { format!("{d}　{language}") }
                    } else {
                        format!("{language}鍵盤")
                    };
                    let id = id_of(p);
                    if out.iter().all(|m| m.id != id) {
                        out.push(Method { active: now.as_deref() == Some(id.as_str()), ours: p.clsid == GUID::from_u128(IDS.clsid), id, name });
                    }
                }
                Ok(out)
            }
        })
    }

    /// Switches the session to the input method `id` (of `status_json`), as the Windows list does. An id that is not on the list now is refused.
    pub(crate) fn activate(id: &str) -> bool {
        if !methods().is_ok_and(|l| l.iter().any(|m| m.id == id)) {
            return false;
        }
        let f: Vec<&str> = id.split('|').collect();
        let [kind, lang, clsid, profile, hkl] = f[..] else { return false };
        let (Ok(kind), Ok(lang), Ok(clsid), Ok(profile), Ok(hkl)) =
            (kind.parse::<u32>(), lang.parse::<u16>(), u128::from_str_radix(clsid, 16), u128::from_str_radix(profile, 16), usize::from_str_radix(hkl, 16))
        else {
            return false;
        };
        if kind != TF_PROFILETYPE_INPUTPROCESSOR && kind != TF_PROFILETYPE_KEYBOARDLAYOUT {
            return false;
        }
        with_com(|| {
            // SAFETY: plain COM calls with live arguments; the values come from the list read above.
            unsafe {
                let mgr: ITfInputProcessorProfileMgr = CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
                mgr.ActivateProfile(kind, lang, &GUID::from_u128(clsid), &GUID::from_u128(profile), HKL(hkl as *mut _), TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE)
            }
        })
        .is_ok()
    }

    pub(crate) fn status_json() -> String {
        let (language, layout) = crate::reg::read_win_toggle();
        let toggle = crate::reg::read_win_ime_toggle().map(|(m, k)| hot_key_text(m, k)).unwrap_or_default();
        let takeover = match crate::takeover::state() {
            crate::takeover::State::Off => 0,
            crate::takeover::State::On => 1,
            crate::takeover::State::Paused => 2,
        };
        build_status_json(host_running(), crate::models::models_missing(), takeover, &methods().unwrap_or_default(), &switch_keys(language.as_deref(), layout.as_deref()), &toggle)
    }

    /// Windows' own page for input method keys and the default input method.
    pub(crate) fn open_keyboard_settings(hwnd: Option<HWND>) -> bool {
        // SAFETY: a fixed URI of Windows.
        let h = unsafe { ShellExecuteW(hwnd, w!("open"), w!("ms-settings:keyboard-advanced"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        (h.0 as isize) > 32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_shown_are_those_windows_has() {
        assert_eq!(switch_keys(None, None), "Win + 空白鍵、左 Alt + Shift、Ctrl + Shift", "Windows' own defaults");
        assert_eq!(switch_keys(Some("3"), Some("3")), "Win + 空白鍵", "both turned off");
        assert_eq!(switch_keys(Some("2"), Some("2")), "Win + 空白鍵、Ctrl + Shift", "named once");
        assert_eq!(switch_keys(Some("4"), Some("3")), "Win + 空白鍵、重音符號鍵（`）");
        assert_eq!(hot_key_text(0xC002, 0x20), "Ctrl + 空白鍵");
        assert_eq!(hot_key_text(6, 0x31), "Ctrl + Shift + 1");
        assert_eq!(hot_key_text(2, 0x70), "Ctrl + F1");
        assert_eq!(hot_key_text(2, 0xFF), "", "no key set");
    }

    #[test]
    fn the_status_is_one_json_object() {
        let m = Method { id: "1|1028|a|b|0".into(), name: "autokey".into(), active: true, ours: true };
        assert_eq!(
            build_status_json(true, false, 2, &[m], "Win + 空白鍵", ""),
            r#"{"host_running":true,"models_missing":false,"takeover":2,"switch_keys":"Win + 空白鍵","ime_toggle":"","methods":[{"id":"1|1028|a|b|0","name":"autokey","active":true,"ours":true}]}"#
        );
    }

    #[cfg(windows)]
    #[test]
    fn language_tags_become_language_ids() {
        assert_eq!(["zh-Hant-TW", "en-US", "zh-Hans-CN", "no such tag"].map(win::language_id), [0x0404, 0x0409, 0x0804, 0]);
    }

    /// The list of this computer: at most one input method is the active one, and an id that is not on it is refused (nothing is switched).
    #[cfg(windows)]
    #[test]
    fn the_list_is_read_and_a_foreign_id_is_refused() {
        let s = status_json();
        assert!(s.starts_with('{') && s.matches(r#""active":true"#).count() <= 1, "{s}");
        assert!(!activate("1|1028|1|1|0") && !activate("") && !activate("x|y"));
    }
}
