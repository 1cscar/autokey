//! Screen readers (docs/spec/windows-tip.md §3.15): the candidate window never takes the focus, so a reader hears nothing of it. While one is running,
//! each shown list raises a UI Automation notification with the item Space would send. Without one, nothing is loaded and no text leaves the window:
//! the flag is the system's own (`SPI_GETSCREENREADER`, which Narrator, NVDA and JAWS set), because other programs listen to UI Automation too.
//! The DLL is loaded by name from System32 and never linked, so no app gets another import.
use windows::core::{implement, s, w, Interface, Result, BOOL, BSTR, HRESULT};
use windows::Win32::Foundation::{E_NOTIMPL, HWND};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    IRawElementProviderSimple, IRawElementProviderSimple_Impl, NotificationKind, NotificationKind_Other, NotificationProcessing, NotificationProcessing_MostRecent, ProviderOptions,
    ProviderOptions_ServerSideProvider, UIA_PATTERN_ID, UIA_PROPERTY_ID,
};
use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETSCREENREADER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};

type HostProvider = unsafe extern "system" fn(HWND, *mut *mut core::ffi::c_void) -> HRESULT;
type Raise = unsafe extern "system" fn(*mut core::ffi::c_void, NotificationKind, NotificationProcessing, *const u16, *const u16) -> HRESULT;

/// The candidate window as UI Automation knows it: what its window handle gives.
#[implement(IRawElementProviderSimple)]
struct Provider {
    host: IRawElementProviderSimple,
}

impl IRawElementProviderSimple_Impl for Provider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<windows::core::IUnknown> {
        Err(E_NOTIMPL.into())
    }
    fn GetPropertyValue(&self, _: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(VARIANT::default())
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        Ok(self.host.clone())
    }
}

fn reader_running() -> bool {
    let mut on = BOOL(0);
    // SAFETY: `on` is the BOOL this query writes.
    unsafe { SystemParametersInfoW(SPI_GETSCREENREADER, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.is_ok() && on.as_bool()
}

/// The functions; `None` before Windows 10 1709.
fn api() -> Option<(HostProvider, Raise)> {
    static API: std::sync::OnceLock<Option<(HostProvider, Raise)>> = std::sync::OnceLock::new();
    *API.get_or_init(|| {
        // SAFETY: a system DLL from System32, kept for the life of the process; both exports have these signatures (uiautomationcoreapi.h).
        unsafe {
            let m = LoadLibraryExW(w!("uiautomationcore.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let host = GetProcAddress(m, s!("UiaHostProviderFromHwnd"))?;
            let raise = GetProcAddress(m, s!("UiaRaiseNotificationEvent"))?;
            Some((std::mem::transmute::<unsafe extern "system" fn() -> isize, HostProvider>(host), std::mem::transmute::<unsafe extern "system" fn() -> isize, Raise>(raise)))
        }
    })
}

fn raise(hwnd: HWND, text: &[u16]) -> Option<()> {
    let (host, raise) = api()?;
    let (text, id) = (BSTR::from_wide(text), BSTR::from("autokeyCandidate"));
    // SAFETY: `hwnd` is a window of this thread; the provider and both strings live until the call returns.
    unsafe {
        let mut p = std::ptr::null_mut();
        host(hwnd, &mut p).ok().ok()?;
        let provider: IRawElementProviderSimple = Provider { host: IRawElementProviderSimple::from_raw(p) }.into();
        raise(provider.as_raw(), NotificationKind_Other, NotificationProcessing_MostRecent, text.as_ptr(), id.as_ptr()).ok().ok()
    }
}

/// After the list was shown in `hwnd`: `item` is the highlighted item, else the first.
pub(crate) fn candidate(hwnd: HWND, item: Option<&Vec<u16>>) {
    if let Some(t) = item.filter(|t| !t.is_empty() && reader_running()) {
        let _ = raise(hwnd, t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::UI::Accessibility::{
        CUIAutomation8, IUIAutomation5, IUIAutomationElement, IUIAutomationNotificationEventHandler, IUIAutomationNotificationEventHandler_Impl, TreeScope_Element,
    };
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, DispatchMessageW, PeekMessageW, MSG, PM_REMOVE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE};

    #[implement(IUIAutomationNotificationEventHandler)]
    struct Heard(Arc<Mutex<Vec<String>>>);
    impl IUIAutomationNotificationEventHandler_Impl for Heard_Impl {
        fn HandleNotificationEvent(&self, _: windows::core::Ref<IUIAutomationElement>, _: NotificationKind, _: NotificationProcessing, text: &BSTR, _: &BSTR) -> Result<()> {
            self.0.lock().unwrap().push(text.to_string());
            Ok(())
        }
    }

    /// In a process of its own: UI Automation keeps windows and hooks of its own, and other tests here count this process's.
    #[test]
    fn a_client_hears_the_candidate() {
        let o = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "narrate::tests::child_client_hears", "--ignored", "--nocapture"]).output().unwrap();
        let out = String::from_utf8_lossy(&o.stdout);
        let ok = o.status.success() && out.contains("1 passed");
        if !ok {
            println!("{out}{}", String::from_utf8_lossy(&o.stderr)); // another test here silences the panic message (`guard`)
        }
        assert!(ok);
    }

    /// A UI Automation client, as a screen reader is one, hears the item.
    #[test]
    #[ignore = "run by a_client_hears_the_candidate"]
    fn child_client_hears() {
        let heard = Arc::new(Mutex::new(Vec::new()));
        // SAFETY: a window of this thread, 1 x 1 and never activated; the client runs on its own thread and ends before the window goes.
        unsafe {
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Static"), None, WS_POPUP | WS_VISIBLE, 0, 0, 1, 1, None, None, None, None).unwrap();
            let (raw, log) = (hwnd.0 as usize, heard.clone());
            let (ready, is_ready) = std::sync::mpsc::channel();
            let (stop, stopped) = std::sync::mpsc::channel::<()>();
            let client = std::thread::spawn(move || {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
                let uia: IUIAutomation5 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
                let el = uia.ElementFromHandle(HWND(raw as *mut _)).unwrap();
                let h: IUIAutomationNotificationEventHandler = Heard(log).into();
                uia.AddNotificationEventHandler(&el, TreeScope_Element, None, &h).unwrap();
                ready.send(()).unwrap();
                let _ = stopped.recv();
                let _ = uia.RemoveNotificationEventHandler(&el, &h);
            });
            let (start, mut raised) = (Instant::now(), false);
            while start.elapsed() < Duration::from_secs(15) && heard.lock().unwrap().is_empty() {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                if !raised && is_ready.try_recv().is_ok() {
                    raised = true;
                    raise(hwnd, &"明天".encode_utf16().collect::<Vec<_>>()).expect("the notification is raised");
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            stop.send(()).unwrap();
            while !client.is_finished() {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
            }
            client.join().unwrap();
            let _ = DestroyWindow(hwnd);
        }
        // Raised once; a client in the raising process is sometimes told twice.
        let heard = heard.lock().unwrap();
        assert!(!heard.is_empty() && heard.iter().all(|t| t == "明天"), "{heard:?}");
    }
}
