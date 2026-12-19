//! The user's own words of key scheme 3 (docs/spec/mobile-scheme.md §9): `%LOCALAPPDATA%\<IDS.timing_dir>\user-words.tsv`, read when a composition
//! starts and the file is not the one read last. Its text is never logged.
use shanjie_core::ffi::{self as core_ffi, ShanjieEngine, ShanjieKey, ShanjieOutput, ShanjiePredJob, ShanjieRerankJob, ShanjieShared};
use shanjie_win_proto::ids::IDS;
use std::ffi::CString;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

pub const FILE_NAME: &str = "user-words.tsv";

/// The engine the words went to, and the file they came from (`None`: there was none). A rebuilt engine is another address than the one it replaces.
#[derive(Clone, Copy, PartialEq)]
struct Applied {
    engine: usize,
    file: Option<(SystemTime, u64)>,
}

static APPLIED: Mutex<Option<Applied>> = Mutex::new(None);

/// # Safety
/// `e` is the live engine under `SHARED`, with no composition.
pub unsafe fn sync(e: *mut ShanjieEngine) {
    if let Some(base) = crate::learn_lock::local_app_data() {
        // SAFETY: forwarded caller contract.
        unsafe { sync_in(e, &base, IDS.timing_dir, &APPLIED) };
    }
}

/// The number of words the engine took, or `None` when nothing changed. A file that may not be read (a link, another owner, over 64 KiB, not
/// UTF-8) counts as no words.
///
/// # Safety
/// As `sync`.
unsafe fn sync_in(e: *mut ShanjieEngine, base: &Path, dir: &str, applied: &Mutex<Option<Applied>>) -> Option<u32> {
    let file = std::fs::symlink_metadata(base.join(dir).join(FILE_NAME)).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    let now = Applied { engine: e as usize, file };
    let mut last = applied.lock().unwrap_or_else(PoisonError::into_inner);
    if *last == Some(now) {
        return None;
    }
    let text = file.and_then(|_| crate::shuangpin_io::read_user_file_in(base, dir, FILE_NAME)).and_then(|b| CString::new(b).ok()).unwrap_or_default();
    let mut n = 0u32;
    // SAFETY: live engine per the caller contract; `text` is NUL-terminated and outlives the call.
    let rc = unsafe { core_ffi::shanjie_engine_set_user_words(e, text.as_ptr(), &mut n) };
    if rc != 0 {
        // SAFETY: as above; NULL clears the words.
        unsafe { core_ffi::shanjie_engine_set_user_words(e, std::ptr::null(), &mut n) };
    }
    *last = Some(now);
    Some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_read_when_it_changes_and_again_for_a_new_engine() {
        let base = std::env::temp_dir().join(format!("jianpin-user-words-{}", std::process::id()));
        let file = base.join("d").join(FILE_NAME);
        std::fs::create_dir_all(base.join("d")).unwrap();
        let applied = Mutex::new(None);
        let (a, b) = (crate::testkit::Direct::new(), crate::testkit::Direct::new());
        // SAFETY: two live engines of this test.
        let sync = |e: &crate::testkit::Direct| unsafe { sync_in(e.0, &base, "d", &applied) };
        assert_eq!((sync(&a), sync(&a)), (Some(0), None), "no file");
        std::fs::write(&file, "冥添\tㄇㄧㄥˊ ㄊㄧㄢ\n").unwrap();
        assert_eq!((sync(&a), sync(&a), sync(&b)), (Some(1), None, Some(1)));
        std::fs::write(&file, "冥添\tㄇㄧㄥˊ ㄊㄧㄢ\n#停用\tㄊㄧㄥˊ ㄩㄥˋ\n我門\tㄨㄛˇ ㄇㄣˊ\n").unwrap();
        assert_eq!(sync(&b), Some(2));
        std::fs::write(&file, [0xFFu8, 0xFE, 0x00]).unwrap();
        assert_eq!(sync(&b), Some(0), "not UTF-8");
        std::fs::remove_dir_all(&base).unwrap();
        assert_eq!(sync(&b), Some(0), "the file is gone");
    }
}
