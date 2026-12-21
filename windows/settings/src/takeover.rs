//! 接管輸入法 (docs/spec/windows-tip.md §6.12). With `HKCU\<settings key>\TakeOver` = 1 the user's input method list holds this input
//! method alone: every other one is taken off the list (and noted in `TakeOverSaved`), this one is the default and the session's, and the
//! host puts it back so whenever something else changes the list. Off again, the noted ones are put back. `TakeOverPaused` = 1 (the
//! rescue, when this input method could not type) leaves the list as the user has it until the settings program resumes.
//!
//! Shared by `shanjie-settings` (the switch, the rescue) and `shanjie-host` (which keeps the list), which includes this file by path:
//! it uses only `windows` and `shanjie_win_proto`.
#![allow(dead_code)]

pub const ON: &str = "TakeOver";
pub const PAUSED: &str = "TakeOverPaused";
pub const SAVED: &str = "TakeOverSaved";
/// Microsoft Bopomofo, the one the rescue puts back even when it was not on the list before.
pub const MICROSOFT_BOPOMOFO: &str = "0404:{B115690A-EA02-48D5-A231-E3578D2FDF80}{B2F9C502-1742-11D4-9790-0080C882687E}";
const MICROSOFT_BOPOMOFO_IDS: (u128, u128) = (0xB115690A_EA02_48D5_A231_E3578D2FDF80, 0xB2F9C502_1742_11D4_9790_0080C882687E);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Off,
    On,
    Paused,
}

/// The two DWORDs to the state: only a 1 counts.
pub fn state_of(on: Option<u32>, paused: Option<u32>) -> State {
    match (on, paused) {
        (Some(1), Some(1)) => State::Paused,
        (Some(1), _) => State::On,
        _ => State::Off,
    }
}

/// A GUID as Windows writes it in an input method id: `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
pub fn guid_text(g: u128) -> String {
    format!("{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}", g >> 96, (g >> 80) & 0xFFFF, (g >> 64) & 0xFFFF, (g >> 48) & 0xFFFF, g & 0xFFFF_FFFF_FFFF)
}

/// The id of a zh-TW text service, as the list and `InstallLayoutOrTip` have it.
pub fn tip_id(clsid: u128, profile: u128) -> String {
    format!("0404:{}{}", guid_text(clsid), guid_text(profile))
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The ids of `list` that are not `ours`, each once.
pub fn others(list: &[String], ours: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in list {
        if !same(id, ours) && !out.iter().any(|o| same(o, id)) {
            out.push(id.clone());
        }
    }
    out
}

/// `saved` and then the ids of `more` it does not have yet.
pub fn merged(saved: &[String], more: &[String]) -> Vec<String> {
    let mut out = saved.to_vec();
    for id in more {
        if !out.iter().any(|o| same(o, id)) {
            out.push(id.clone());
        }
    }
    out
}

/// The input methods of a language key of `User Profile`: values named like an id (`0404:...`, `0409:00000409`) with a DWORD order.
pub fn ordered_ids(values: &mut [(String, u32)]) -> Vec<String> {
    values.sort_by_key(|(_, order)| *order);
    values.iter().filter(|(name, _)| name.len() > 5 && name.as_bytes()[4] == b':' && name[..4].bytes().all(|b| b.is_ascii_hexdigit())).map(|(n, _)| n.clone()).collect()
}

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use super::*;
    use shanjie_win_proto::ids::IDS;
    use std::sync::OnceLock;
    use windows::core::{w, BOOL, GUID, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, HANDLE};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteKeyValueW, RegEnumValueW, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW, RegSetKeyValueW, HKEY, HKEY_CURRENT_USER, KEY_NOTIFY,
        KEY_READ, REG_DWORD, REG_MULTI_SZ, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, RRF_RT_REG_DWORD, RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ,
    };
    use windows::Win32::System::Threading::{CreateEventW, WaitForMultipleObjects};
    use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
    use windows::Win32::UI::TextServices::{
        CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr, GUID_TFCAT_TIP_KEYBOARD, TF_INPUTPROCESSORPROFILE, TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_FORSESSION,
        TF_PROFILETYPE_INPUTPROCESSOR,
    };

    const USER_PROFILE: PCWSTR = w!(r"Control Panel\International\User Profile");
    /// `InstallLayoutOrTip` flag: take the id off the list.
    const ILOT_UNINSTALL: u32 = 1;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn settings_key() -> Vec<u16> {
        wide(IDS.settings_key)
    }

    /// This build's own id.
    pub fn ours() -> String {
        tip_id(IDS.clsid, IDS.profile)
    }

    fn read_dword(name: &str) -> Option<u32> {
        let (key, name) = (settings_key(), wide(name));
        let mut v = 0u32;
        let mut n = 4u32;
        // SAFETY: NUL-terminated names and a 4-byte buffer.
        let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut n)) };
        (rc == ERROR_SUCCESS).then_some(v)
    }

    fn write_dword(name: &str, v: u32) -> bool {
        let (key, name) = (settings_key(), wide(name));
        // SAFETY: NUL-terminated names and a 4-byte value.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), REG_DWORD.0, Some((&v as *const u32).cast()), 4) == ERROR_SUCCESS }
    }

    fn delete(name: &str) {
        let (key, name) = (settings_key(), wide(name));
        // SAFETY: NUL-terminated names.
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr())) };
    }

    /// A REG_SZ or REG_MULTI_SZ of `HKCU\<key>` as its strings (empty when absent).
    fn read_strings(key: PCWSTR, name: &str, multi: bool) -> Vec<String> {
        let name = wide(name);
        let flags = if multi { RRF_RT_REG_MULTI_SZ } else { RRF_RT_REG_SZ };
        let mut bytes = 0u32;
        // SAFETY: size query, then a buffer of that size; the strings are NUL-separated UTF-16.
        unsafe {
            if RegGetValueW(HKEY_CURRENT_USER, key, PCWSTR(name.as_ptr()), flags, None, None, Some(&mut bytes)) != ERROR_SUCCESS {
                return Vec::new();
            }
            let mut buf = vec![0u16; (bytes as usize).div_ceil(2) + 2];
            let mut bytes = (buf.len() * 2) as u32;
            if RegGetValueW(HKEY_CURRENT_USER, key, PCWSTR(name.as_ptr()), flags, None, Some(buf.as_mut_ptr().cast()), Some(&mut bytes)) != ERROR_SUCCESS {
                return Vec::new();
            }
            buf.truncate(bytes as usize / 2);
            buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
        }
    }

    fn saved() -> Vec<String> {
        let key = settings_key();
        read_strings(PCWSTR(key.as_ptr()), SAVED, true)
    }

    fn write_saved(ids: &[String]) -> bool {
        if ids.is_empty() {
            delete(SAVED);
            return true;
        }
        let data: Vec<u16> = ids.iter().flat_map(|s| s.encode_utf16().chain([0])).chain([0]).collect();
        let (key, name) = (settings_key(), wide(SAVED));
        // SAFETY: NUL-terminated names; a double-NUL-terminated multi-string.
        unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), REG_MULTI_SZ.0, Some(data.as_ptr().cast()), (data.len() * 2) as u32) == ERROR_SUCCESS
        }
    }

    pub fn state() -> State {
        state_of(read_dword(ON), read_dword(PAUSED))
    }

    /// The user's list as Windows Settings shows it: the languages in order, each with its input methods in order.
    pub fn user_list() -> Vec<String> {
        let mut out = Vec::new();
        for lang in read_strings(USER_PROFILE, "Languages", true) {
            let path = wide(&format!(r"Control Panel\International\User Profile\{lang}"));
            let mut key = HKEY::default();
            // SAFETY: NUL-terminated path; the key is closed below.
            if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()), None, KEY_READ, &mut key) } != ERROR_SUCCESS {
                continue;
            }
            let mut values = Vec::new();
            for i in 0.. {
                let mut name = [0u16; 260];
                let mut len = name.len() as u32;
                let mut kind = 0u32;
                let mut data = 0u32;
                let mut size = 4u32;
                // SAFETY: live buffers with their sizes.
                let rc = unsafe { RegEnumValueW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, Some(&mut kind), Some((&mut data as *mut u32).cast()), Some(&mut size)) };
                if rc == ERROR_NO_MORE_ITEMS {
                    break;
                }
                if (rc == ERROR_SUCCESS && kind == REG_DWORD.0) || rc == ERROR_MORE_DATA {
                    values.push((String::from_utf16_lossy(&name[..len as usize]), if rc == ERROR_SUCCESS { data } else { u32::MAX }));
                }
            }
            // SAFETY: opened above.
            let _ = unsafe { RegCloseKey(key) };
            out.extend(ordered_ids(&mut values));
        }
        out
    }

    fn default_id() -> Option<String> {
        read_strings(USER_PROFILE, "InputMethodOverride", false).into_iter().next()
    }

    type LayoutFn = unsafe extern "system" fn(PCWSTR, u32) -> BOOL;

    /// `InstallLayoutOrTip` and `SetDefaultLayoutOrTip` of System32 `input.dll`, which stays loaded (unloading it right after the calls
    /// is what crashed the installer's custom action, docs/spec/windows-tip.md §6.3).
    fn input_dll() -> Option<(LayoutFn, LayoutFn)> {
        static FNS: OnceLock<Option<(usize, usize)>> = OnceLock::new();
        let (a, b) = (*FNS.get_or_init(|| {
            // SAFETY: a System32 DLL by name; the procedures have the ABI `BOOL WINAPI f(LPCWSTR, DWORD)`.
            unsafe {
                let lib = LoadLibraryExW(w!("input.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
                let install = GetProcAddress(lib, windows::core::s!("InstallLayoutOrTip"))?;
                let default = GetProcAddress(lib, windows::core::s!("SetDefaultLayoutOrTip"))?;
                Some((install as usize, default as usize))
            }
        }))?;
        // SAFETY: the addresses of the two procedures above, in a DLL that is never unloaded.
        unsafe { Some((std::mem::transmute::<usize, LayoutFn>(a), std::mem::transmute::<usize, LayoutFn>(b))) }
    }

    fn install(id: &str, flags: u32) -> bool {
        let Some((install, _)) = input_dll() else { return false };
        let id = wide(id);
        // SAFETY: a NUL-terminated id.
        unsafe { install(PCWSTR(id.as_ptr()), flags).as_bool() }
    }

    fn set_default(id: &str) -> bool {
        let Some((_, default)) = input_dll() else { return false };
        let id = wide(id);
        // SAFETY: a NUL-terminated id.
        unsafe { default(PCWSTR(id.as_ptr()), 0).as_bool() }
    }

    /// The session's input method becomes the zh-TW text service `clsid`/`profile`, as the Windows list does. Right after the list
    /// changed Windows may not take it yet (measured: the rescue's first call left the session as it was), so it is asked again until the
    /// session has it, for at most 3 s. Whether it has it.
    pub fn activate(clsid: u128, profile: u128) -> bool {
        // SAFETY: COM on this thread for the calls, balanced; plain arguments.
        unsafe {
            let inited = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let mut done = false;
            for _ in 0..15 {
                if let Ok(m) = CoCreateInstance::<_, ITfInputProcessorProfileMgr>(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) {
                    let _ = m.ActivateProfile(
                        TF_PROFILETYPE_INPUTPROCESSOR,
                        0x0404,
                        &GUID::from_u128(clsid),
                        &GUID::from_u128(profile),
                        HKL::default(),
                        TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
                    );
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    let mut now = TF_INPUTPROCESSORPROFILE::default();
                    if m.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut now).is_ok() && now.clsid == GUID::from_u128(clsid) {
                        done = true;
                        break;
                    }
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            }
            if inited {
                CoUninitialize();
            }
            done
        }
    }

    /// What `apply` did, for the host's diagnostics.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct Applied {
        pub removed: u32,
        pub restored: u32,
        pub failed: u32,
    }

    /// Makes the list match the state: On takes every other input method off (noting it first), Off puts the noted ones back, Paused
    /// changes nothing. Safe to call any number of times.
    pub fn apply() -> Applied {
        let mut a = Applied::default();
        match state() {
            State::Paused => {}
            State::Off => {
                let back = saved();
                for id in &back {
                    if install(id, 0) {
                        a.restored += 1;
                    } else {
                        a.failed += 1;
                    }
                }
                if !back.is_empty() {
                    write_saved(&[]);
                }
            }
            State::On => {
                let ours = ours();
                let list = user_list();
                if !list.iter().any(|id| same(id, &ours)) && !install(&ours, 0) {
                    // Without this one on the list nothing else is taken off.
                    a.failed += 1;
                    return a;
                }
                let others = others(&list, &ours);
                if !others.is_empty() {
                    // Noted before anything is taken off, so a crash in between loses nothing.
                    if !write_saved(&merged(&saved(), &others)) {
                        a.failed += 1;
                        return a;
                    }
                    for id in &others {
                        if install(id, ILOT_UNINSTALL) {
                            a.removed += 1;
                        } else {
                            a.failed += 1;
                        }
                    }
                    activate(IDS.clsid, IDS.profile);
                }
                if !default_id().is_some_and(|d| same(&d, &ours)) && !set_default(&ours) {
                    a.failed += 1;
                }
            }
        }
        a
    }

    /// The switch of the settings program. Either way a pause ends.
    pub fn set(on: bool) -> Applied {
        delete(PAUSED);
        write_dword(ON, u32::from(on));
        apply()
    }

    /// The settings program's "resume": the pause ends and the list is taken over again.
    pub fn resume() -> Applied {
        delete(PAUSED);
        apply()
    }

    /// When this input method cannot type (the text service starts `shanjie-settings.exe --takeover-rescue`): the takeover is paused,
    /// the noted input methods and Microsoft Bopomofo are put back and Microsoft Bopomofo becomes the session's. False when the takeover
    /// was not on (nothing is done).
    pub fn rescue() -> bool {
        if state() != State::On {
            return false;
        }
        write_dword(PAUSED, 1);
        for id in saved() {
            install(&id, 0);
        }
        if !user_list().iter().any(|id| same(id, MICROSOFT_BOPOMOFO)) {
            install(MICROSOFT_BOPOMOFO, 0);
        }
        activate(MICROSOFT_BOPOMOFO_IDS.0, MICROSOFT_BOPOMOFO_IDS.1);
        true
    }

    struct Event(HANDLE);
    impl Drop for Event {
        fn drop(&mut self) {
            // SAFETY: created by `CreateEventW`, closed once.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// The host's watch (never returns): applies now, then again each time the settings key or the user's list changes, and every
    /// 10 s in case a change was missed. `on_applied` sees what each pass that changed something did.
    pub fn watch(on_applied: impl Fn(Applied)) -> ! {
        let key = settings_key();
        loop {
            let open = |path: PCWSTR| {
                let mut k = HKEY::default();
                // SAFETY: NUL-terminated path; closed below.
                (unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_NOTIFY, &mut k) } == ERROR_SUCCESS).then_some(k)
            };
            let keys = [open(PCWSTR(key.as_ptr())), open(USER_PROFILE)];
            // SAFETY: plain auto-reset events.
            let events: Vec<Event> = (0..2).filter_map(|_| unsafe { CreateEventW(None, false, false, None) }.ok().map(Event)).collect();
            if events.len() == 2 {
                for (k, e) in keys.iter().zip(&events) {
                    if let Some(k) = k {
                        // SAFETY: an open key and a live event; asynchronous.
                        let _ = unsafe { RegNotifyChangeKeyValue(*k, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, Some(e.0), true) };
                    }
                }
            }
            let a = apply();
            if a != Applied::default() {
                on_applied(a);
            }
            if events.len() == 2 {
                let handles = [events[0].0, events[1].0];
                // SAFETY: live events.
                let _ = unsafe { WaitForMultipleObjects(&handles, false, 10_000) };
            } else {
                std::thread::sleep(std::time::Duration::from_secs(10));
            }
            // A burst of changes (Windows Settings writes several values) is taken as one.
            std::thread::sleep(std::time::Duration::from_millis(300));
            for k in keys.into_iter().flatten() {
                // SAFETY: opened above.
                let _ = unsafe { RegCloseKey(k) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_written_as_windows_writes_them() {
        assert_eq!(tip_id(0xB115690A_EA02_48D5_A231_E3578D2FDF80, 0xB2F9C502_1742_11D4_9790_0080C882687E), MICROSOFT_BOPOMOFO);
        assert_eq!(guid_text(0xce257edd_b4af_4b81_8ece_17abb9130231), "{CE257EDD-B4AF-4B81-8ECE-17ABB9130231}");
    }

    #[test]
    fn only_a_one_turns_it_on_and_a_pause_needs_it_on() {
        assert_eq!(state_of(None, None), State::Off);
        assert_eq!(state_of(Some(0), Some(1)), State::Off);
        assert_eq!(state_of(Some(2), None), State::Off);
        assert_eq!(state_of(Some(1), None), State::On);
        assert_eq!(state_of(Some(1), Some(0)), State::On);
        assert_eq!(state_of(Some(1), Some(1)), State::Paused);
    }

    #[test]
    fn every_other_input_method_is_noted_once_in_order() {
        let ours = "0404:{CE257EDD-B4AF-4B81-8ECE-17ABB9130231}{73D7F8C7-44C0-4EE5-93EE-97A35E169C5D}".to_owned();
        let list = vec![ours.to_lowercase(), MICROSOFT_BOPOMOFO.to_owned(), "0409:00000409".to_owned(), "0409:00000409".to_owned()];
        let o = others(&list, &ours);
        assert_eq!(o, [MICROSOFT_BOPOMOFO, "0409:00000409"], "ours is left whatever its case; each once");
        let saved = vec!["0409:00000409".to_owned(), "0411:{X}{Y}".to_owned()];
        assert_eq!(merged(&saved, &o), ["0409:00000409", "0411:{X}{Y}", MICROSOFT_BOPOMOFO], "what was noted before stays first");
    }

    #[test]
    fn a_language_key_gives_its_input_methods_in_order() {
        let mut v = vec![
            ("CachedLanguageName".to_owned(), 0),
            (MICROSOFT_BOPOMOFO.to_owned(), 2),
            ("0404:{CE257EDD-B4AF-4B81-8ECE-17ABB9130231}{73D7F8C7-44C0-4EE5-93EE-97A35E169C5D}".to_owned(), 1),
            ("0409:00000409".to_owned(), 3),
        ];
        let ids = ordered_ids(&mut v);
        assert_eq!(ids.len(), 3);
        assert!(ids[0].starts_with("0404:{CE25") && ids[1] == MICROSOFT_BOPOMOFO && ids[2] == "0409:00000409");
    }
}
