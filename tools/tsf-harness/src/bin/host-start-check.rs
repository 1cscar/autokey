//! Hand-run check of docs/spec/windows-tip.md §5.2: does Windows start the resident host for a program that may not start it itself?
//! `host-start-check call [installed]` asks COM for the host's class from this process, whatever it is, and exits 0 when that worked.
//! `host-start-check sandbox [installed]` runs `call` in an AppContainer (its folder must be readable by ALL APPLICATION PACKAGES).
use std::os::windows::ffi::OsStrExt;
use windows::core::{w, IUnknown, Result, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Security::Isolation::{CreateAppContainerProfile, DeleteAppContainerProfile};
use windows::Win32::Security::SECURITY_CAPABILITIES;
use windows::Win32::System::Com::{CoGetClassObject, CoInitializeEx, CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::*;

// The values of windows/proto/src/ids.rs.
const HOST_CLASS_DEV: GUID = GUID::from_u128(0x442e7fde_ddae_4a58_abf0_e9bae9b11c1d);
const HOST_CLASS_INSTALLED: GUID = GUID::from_u128(0x6d10ea27_bb79_4347_aab9_8773015dd1b5);

fn call(class: &GUID) -> i32 {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let t = std::time::Instant::now();
        let r: Result<IUnknown> = CoGetClassObject(class, CLSCTX_LOCAL_SERVER, None);
        println!("class object: {:?} after {:?}", r.as_ref().map(|_| "ok"), t.elapsed());
        r.map_or_else(|e| e.code().0, |_| 0)
    }
}

fn sandbox(extra: &str) -> Result<i32> {
    let name = w!("jianpin.host-start-check");
    unsafe {
        let sid = CreateAppContainerProfile(name, name, name, None)?;
        let caps = SECURITY_CAPABILITIES { AppContainerSid: sid, ..Default::default() };
        let mut size = 0;
        let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
        let mut buf = vec![0usize; size.div_ceil(8)];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(buf.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), 1, None, &mut size)?;
        UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize, Some((&caps as *const SECURITY_CAPABILITIES).cast()), size_of::<SECURITY_CAPABILITIES>(), None, None)?;
        let exe: Vec<u16> = std::env::current_exe().unwrap().as_os_str().encode_wide().chain([0]).collect();
        let mut cmd: Vec<u16> = format!("host-start-check call {extra}").encode_utf16().chain([0]).collect();
        let si = STARTUPINFOEXW { StartupInfo: STARTUPINFOW { cb: size_of::<STARTUPINFOEXW>() as u32, ..Default::default() }, lpAttributeList: list };
        let mut pi = PROCESS_INFORMATION::default();
        let r = CreateProcessW(PCWSTR(exe.as_ptr()), Some(PWSTR(cmd.as_mut_ptr())), None, None, false, EXTENDED_STARTUPINFO_PRESENT, None, PCWSTR::null(), &si.StartupInfo, &mut pi);
        let code = r.map(|()| {
            WaitForSingleObject(pi.hProcess, 150_000);
            let mut code = 0;
            let _ = GetExitCodeProcess(pi.hProcess, &mut code);
            let _ = CloseHandle(pi.hThread);
            let _ = CloseHandle(pi.hProcess);
            code as i32
        });
        DeleteProcThreadAttributeList(list);
        let _ = DeleteAppContainerProfile(name);
        code
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let class = if a.iter().any(|x| x == "installed") { HOST_CLASS_INSTALLED } else { HOST_CLASS_DEV };
    let code = match a.first().map(String::as_str) {
        Some("call") => call(&class),
        Some("sandbox") => sandbox(a.get(1).map_or("", |s| s)).unwrap_or_else(|e| { eprintln!("sandbox: {e}"); e.code().0 }),
        _ => 2,
    };
    println!("exit {code:#x}");
    std::process::exit(code);
}
