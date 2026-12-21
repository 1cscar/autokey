//! Up to 0.2.2 this product was named Jianpin (docs/spec/windows-tip.md §6.14). The user's settings key and data folder of that name are renamed
//! once, before anything reads them. Both renames are atomic and only happen when the new name does not exist, so the host and the settings
//! program may both call this. Included by the host with `#[path]`.
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, RegRenameKey, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

const OLD_NAME: &str = "Jianpin";

/// Renames the subkey `old` of `HKCU\<parent>` to `new`; `false` when there is no `old`, or `new` is there already.
fn rename_key(parent: &str, old: &str, new: &str) -> bool {
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
    let (parent, old, new) = (wide(parent), wide(old), wide(new));
    let mut k = HKEY::default();
    // SAFETY: NUL-terminated names; the key is closed below.
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(parent.as_ptr()), None, KEY_READ | KEY_WRITE, &mut k) != ERROR_SUCCESS {
            return false;
        }
        let done = RegRenameKey(k, PCWSTR(old.as_ptr()), PCWSTR(new.as_ptr())) == ERROR_SUCCESS;
        let _ = RegCloseKey(k);
        done
    }
}

/// Renames the folder `old` in `base` to `new`; `false` when there is no `old`, or `new` is there already.
fn rename_folder(base: &Path, old: &str, new: &str) -> bool {
    let (from, to) = (base.join(old), base.join(new));
    from.is_dir() && !to.exists() && std::fs::rename(from, to).is_ok()
}

/// The release build takes over what the product had under its old name.
pub(crate) fn run(local_app_data: Option<&Path>) {
    if !cfg!(feature = "release-ids") {
        return;
    }
    let ids = &shanjie_win_proto::ids::IDS;
    if let Some(name) = ids.settings_key.strip_prefix(r"Software\") {
        let _ = rename_key("Software", OLD_NAME, name);
    }
    if let Some(base) = local_app_data {
        let _ = rename_folder(base, OLD_NAME, ids.timing_dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::System::Registry::{RegDeleteTreeW, RegGetValueW, RegSetKeyValueW, REG_DWORD, RRF_RT_REG_DWORD};

    #[test]
    fn the_settings_move_once_and_never_over_newer_ones() {
        let base = format!(r"Software\autokey-migrate-test-{}", std::process::id());
        let wide = |s: String| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
        let set = |sub: &str, v: u32| {
            let key = wide(format!(r"{base}\{sub}"));
            // SAFETY: a DWORD of this test's own key.
            assert_eq!(unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), w!("KeyScheme"), REG_DWORD.0, Some((&v as *const u32).cast()), 4) }, ERROR_SUCCESS);
        };
        let get = |sub: &str| {
            let (key, mut v, mut n) = (wide(format!(r"{base}\{sub}")), 0u32, 4u32);
            // SAFETY: a DWORD of this test's own key.
            let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), w!("KeyScheme"), RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut n)) };
            (r == ERROR_SUCCESS).then_some(v)
        };
        assert!(!rename_key(&base, "old", "new"), "nothing to move");
        set("old", 3);
        set(r"old\AppProfiles", 7);
        assert!(rename_key(&base, "old", "new"));
        assert_eq!((get("new"), get(r"new\AppProfiles"), get("old")), (Some(3), Some(7), None));
        set("old", 1);
        assert!(!rename_key(&base, "old", "new"), "the new settings stay");
        assert_eq!(get("new"), Some(3));
        let key = wide(base.clone());
        // SAFETY: this test's own key.
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr())) };
    }

    #[test]
    fn the_folder_moves_once_and_never_over_a_newer_one() {
        let base = std::env::temp_dir().join(format!("autokey-migrate-{}", std::process::id()));
        std::fs::create_dir_all(base.join("Old").join("learning")).unwrap();
        std::fs::write(base.join("Old").join("learning").join("learning.tsv"), "x").unwrap();
        assert!(rename_folder(&base, "Old", "new"));
        assert!(base.join("new").join("learning").join("learning.tsv").is_file() && !base.join("Old").exists());
        std::fs::create_dir_all(base.join("Old")).unwrap();
        assert!(!rename_folder(&base, "Old", "new"));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
