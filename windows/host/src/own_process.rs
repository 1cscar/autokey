//! This process as the installer and the text service see it (docs/spec/windows-tip.md §5.2, §6.7).
use std::sync::OnceLock;
use windows::core::{Result, PWSTR};
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Authorization::{
    GetSecurityInfo, SetEntriesInAclW, SetSecurityInfo, EXPLICIT_ACCESS_W, GRANT_ACCESS, SE_KERNEL_OBJECT, TRUSTEE_IS_SID, TRUSTEE_W,
};
use windows::Win32::Security::{CreateWellKnownSid, WinLocalSystemSid, ACL, DACL_SECURITY_INFORMATION, NO_INHERITANCE, PSECURITY_DESCRIPTOR, PSID, SECURITY_MAX_SID_SIZE};
use windows::Win32::System::Threading::{
    GetCurrentProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};

/// What `KillHost` of the installer (windows/installer-ca) opens this process with.
const INSTALLER_ACCESS: u32 = PROCESS_QUERY_LIMITED_INFORMATION.0 | PROCESS_TERMINATE.0 | PROCESS_SYNCHRONIZE.0;

/// Lets SYSTEM ask for this process's path and end it. A host the COM service starts gives SYSTEM no more than SYNCHRONIZE, so the
/// installer could not end it: it went on from its moved file, and every key passed through as English.
pub fn let_installer_end_it() -> Result<()> {
    let mut sid = [0u32; (SECURITY_MAX_SID_SIZE as usize).div_ceil(4)];
    let mut len = SECURITY_MAX_SID_SIZE;
    let sid = PSID(sid.as_mut_ptr().cast());
    let (mut old, mut sd, mut new) = (std::ptr::null_mut::<ACL>(), PSECURITY_DESCRIPTOR::default(), std::ptr::null_mut::<ACL>());
    // SAFETY: `sid` outlives its uses; `old` lives in `sd`, which is freed after the last use of it, as is `new`.
    unsafe {
        CreateWellKnownSid(WinLocalSystemSid, None, Some(sid), &mut len)?;
        GetSecurityInfo(GetCurrentProcess(), SE_KERNEL_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(&mut old), None, Some(&mut sd)).ok()?;
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: INSTALLER_ACCESS,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: NO_INHERITANCE,
            Trustee: TRUSTEE_W { TrusteeForm: TRUSTEE_IS_SID, ptstrName: PWSTR(sid.0.cast()), ..Default::default() },
        };
        let done = SetEntriesInAclW(Some(&[entry]), Some(old), &mut new)
            .ok()
            .and_then(|()| SetSecurityInfo(GetCurrentProcess(), SE_KERNEL_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(new), None).ok());
        let _ = LocalFree(Some(HLOCAL(new.cast())));
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        done
    }
}

/// Where Windows says this process's file is now; it follows a rename.
fn image() -> Option<Vec<u16>> {
    let mut buf = vec![0u16; 32_768];
    let mut n = buf.len() as u32;
    // SAFETY: `buf` holds `n` units.
    unsafe { QueryFullProcessImageNameW(GetCurrentProcess(), PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n) }.ok()?;
    buf.truncate(n as usize);
    Some(buf)
}

static STARTED_AS: OnceLock<Option<Vec<u16>>> = OnceLock::new();

pub fn note_image() {
    let _ = STARTED_AS.set(image());
}

/// The installer moved this program's file away (it does so with a file in use). The text service trusts only the host at the installed
/// path, so this process must give up the pipe for a new one. `false` when it cannot be told.
pub fn replaced() -> bool {
    moved(STARTED_AS.get().and_then(Option::as_deref), image().as_deref())
}

fn moved(start: Option<&[u16]>, now: Option<&[u16]>) -> bool {
    matches!((start, now), (Some(a), Some(b)) if a != b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Security::Authorization::GetEffectiveRightsFromAclW;

    #[test]
    fn system_may_query_and_end_this_process() {
        let_installer_end_it().expect("own DACL");
        let mut sid = [0u32; (SECURITY_MAX_SID_SIZE as usize).div_ceil(4)];
        let mut len = SECURITY_MAX_SID_SIZE;
        let sid = PSID(sid.as_mut_ptr().cast());
        let (mut acl, mut sd, mut rights) = (std::ptr::null_mut::<ACL>(), PSECURITY_DESCRIPTOR::default(), 0u32);
        // SAFETY: as in `let_installer_end_it`.
        unsafe {
            CreateWellKnownSid(WinLocalSystemSid, None, Some(sid), &mut len).unwrap();
            GetSecurityInfo(GetCurrentProcess(), SE_KERNEL_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(&mut acl), None, Some(&mut sd)).ok().unwrap();
            let who = TRUSTEE_W { TrusteeForm: TRUSTEE_IS_SID, ptstrName: PWSTR(sid.0.cast()), ..Default::default() };
            GetEffectiveRightsFromAclW(acl, &who, &mut rights).ok().unwrap();
            let _ = LocalFree(Some(HLOCAL(sd.0)));
        }
        assert_eq!(rights & INSTALLER_ACCESS, INSTALLER_ACCESS);
    }

    #[test]
    fn only_a_known_change_of_path_counts_as_replaced() {
        let (a, b) = ([1u16, 2], [1u16, 3]);
        assert!(moved(Some(&a), Some(&b)));
        assert!(!moved(Some(&a), Some(&a)) && !moved(None, Some(&b)) && !moved(Some(&a), None));
        assert!(image().is_some_and(|p| !p.is_empty()));
    }
}
