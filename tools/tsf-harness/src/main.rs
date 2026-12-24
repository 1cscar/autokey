//! Windows lets only a registered text service ask for keys, so this program takes that one request itself (`Mgr`) and passes the keys on; documents,
//! edit sessions, compartments and focus are Windows' own. What it cannot show is Windows choosing the text service.
//!
//! Types into real RichEdit controls through the text service without registering it (docs/acceptance.md §1): loads the DLL, activates it on this
//! thread's own TSF manager with every installed input method left out, and hands it the keys as an app's message loop does. The resident host is the
//! real one, started by the DLL from its folder. Fixed test keys only.
//!
//! With `--installed` the folder is the installed product's: Windows itself loads the registered text service into this process alone (the user's
//! choice of input method stays) and gives it the keys. A 32-bit build of this program checks the 32-bit DLL. Another program's window in front
//! ends such a run as INTERRUPTED, which is no result: exit code 3, where a failure is 1.
//!
//!   tsf-harness <folder with shanjie_tip.dll, shanjie-host.exe and data> [--installed] [--shot <file.bmp>] [--soak <keys>] [--pinyin | --idle]
use std::{cell::RefCell, ffi::c_void, path::PathBuf, rc::Rc, time::{Duration, Instant}};
use windows::{
    core::*,
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::{Com::*, Diagnostics::ToolHelp::*, LibraryLoader::*, ProcessStatus::*, Threading::*},
        UI::{Input::KeyboardAndMouse::*, TextServices::*, WindowsAndMessaging::*},
    },
};

const CLSID_INSTALLED: GUID = GUID::from_u128(0xce257edd_b4af_4b81_8ece_17abb9130231);
const PROFILE_INSTALLED: GUID = GUID::from_u128(0x73d7f8c7_44c0_4ee5_93ee_97a35e169c5d);
const CLSID_DEV: GUID = GUID::from_u128(0x1b152439_ccea_4b4c_a461_574ecd8b0ee7);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        let mut m = MSG::default();
        unsafe {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            if Instant::now() >= end {
                return;
            }
            MsgWaitForMultipleObjectsEx(None, 5, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
    }
}

/// This thread's manager with `AdviseKeyEventSink` answered here; every other call goes to Windows.
#[implement(ITfThreadMgr, ITfKeystrokeMgr, ITfSource, ITfCompartmentMgr)]
struct Mgr {
    real: ITfThreadMgr,
    sink: Rc<RefCell<Option<ITfKeyEventSink>>>,
}

impl Mgr_Impl {
    fn keys(&self) -> Result<ITfKeystrokeMgr> {
        self.real.cast()
    }
}

impl ITfThreadMgr_Impl for Mgr_Impl {
    fn Activate(&self) -> Result<u32> {
        unsafe { self.real.Activate() }
    }
    fn Deactivate(&self) -> Result<()> {
        unsafe { self.real.Deactivate() }
    }
    fn CreateDocumentMgr(&self) -> Result<ITfDocumentMgr> {
        unsafe { self.real.CreateDocumentMgr() }
    }
    fn EnumDocumentMgrs(&self) -> Result<IEnumTfDocumentMgrs> {
        unsafe { self.real.EnumDocumentMgrs() }
    }
    fn GetFocus(&self) -> Result<ITfDocumentMgr> {
        unsafe { self.real.GetFocus() }
    }
    fn SetFocus(&self, d: Ref<ITfDocumentMgr>) -> Result<()> {
        unsafe { self.real.SetFocus(d.as_ref()) }
    }
    fn AssociateFocus(&self, h: HWND, d: Ref<ITfDocumentMgr>) -> Result<ITfDocumentMgr> {
        unsafe { self.real.AssociateFocus(h, d.as_ref()) }
    }
    fn IsThreadFocus(&self) -> Result<BOOL> {
        unsafe { self.real.IsThreadFocus() }
    }
    fn GetFunctionProvider(&self, c: *const GUID) -> Result<ITfFunctionProvider> {
        unsafe { self.real.GetFunctionProvider(c) }
    }
    fn EnumFunctionProviders(&self) -> Result<IEnumTfFunctionProviders> {
        unsafe { self.real.EnumFunctionProviders() }
    }
    fn GetGlobalCompartment(&self) -> Result<ITfCompartmentMgr> {
        unsafe { self.real.GetGlobalCompartment() }
    }
}

impl ITfSource_Impl for Mgr_Impl {
    fn AdviseSink(&self, iid: *const GUID, s: Ref<IUnknown>) -> Result<u32> {
        unsafe { self.real.cast::<ITfSource>()?.AdviseSink(iid, s.as_ref()) }
    }
    fn UnadviseSink(&self, c: u32) -> Result<()> {
        unsafe { self.real.cast::<ITfSource>()?.UnadviseSink(c) }
    }
}

impl ITfCompartmentMgr_Impl for Mgr_Impl {
    fn GetCompartment(&self, g: *const GUID) -> Result<ITfCompartment> {
        unsafe { self.real.cast::<ITfCompartmentMgr>()?.GetCompartment(g) }
    }
    fn ClearCompartment(&self, tid: u32, g: *const GUID) -> Result<()> {
        unsafe { self.real.cast::<ITfCompartmentMgr>()?.ClearCompartment(tid, g) }
    }
    fn EnumCompartments(&self) -> Result<IEnumGUID> {
        unsafe { self.real.cast::<ITfCompartmentMgr>()?.EnumCompartments() }
    }
}

impl ITfKeystrokeMgr_Impl for Mgr_Impl {
    fn AdviseKeyEventSink(&self, _tid: u32, s: Ref<ITfKeyEventSink>, _fg: BOOL) -> Result<()> {
        *self.sink.borrow_mut() = s.cloned();
        Ok(())
    }
    fn UnadviseKeyEventSink(&self, _tid: u32) -> Result<()> {
        *self.sink.borrow_mut() = None;
        Ok(())
    }
    fn GetForeground(&self) -> Result<GUID> {
        Ok(CLSID_DEV)
    }
    fn TestKeyDown(&self, w: WPARAM, l: LPARAM) -> Result<BOOL> {
        unsafe { self.keys()?.TestKeyDown(w, l) }
    }
    fn TestKeyUp(&self, w: WPARAM, l: LPARAM) -> Result<BOOL> {
        unsafe { self.keys()?.TestKeyUp(w, l) }
    }
    fn KeyDown(&self, w: WPARAM, l: LPARAM) -> Result<BOOL> {
        unsafe { self.keys()?.KeyDown(w, l) }
    }
    fn KeyUp(&self, w: WPARAM, l: LPARAM) -> Result<BOOL> {
        unsafe { self.keys()?.KeyUp(w, l) }
    }
    // The Ctrl+Alt+G chord: the text service goes on without it when it is refused.
    fn GetPreservedKey(&self, _: Ref<ITfContext>, _: *const TF_PRESERVEDKEY) -> Result<GUID> {
        Err(E_NOTIMPL.into())
    }
    fn IsPreservedKey(&self, _: *const GUID, _: *const TF_PRESERVEDKEY) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn PreserveKey(&self, _: u32, _: *const GUID, _: *const TF_PRESERVEDKEY, _: &PCWSTR, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn UnpreserveKey(&self, _: *const GUID, _: *const TF_PRESERVEDKEY) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn SetPreservedKeyDescription(&self, _: *const GUID, _: &PCWSTR, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetPreservedKeyDescription(&self, _: *const GUID) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn SimulatePreservedKey(&self, _: Ref<ITfContext>, _: *const GUID) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
}

struct App {
    top: HWND,
    mgr: ITfThreadMgr,
    sink: Rc<RefCell<Option<ITfKeyEventSink>>>,
    /// The keys go through Windows' own keystroke manager (`--installed`).
    installed: Option<ITfKeystrokeMgr>,
    edits: Vec<HWND>,
    at: usize,
    module: HMODULE,
    folder: PathBuf,
    times: RefCell<Vec<f64>>,
    results: RefCell<Vec<(String, bool, String)>>,
}

impl App {
    /// One call of the text service's key sink on the document that has the focus; `false` without one.
    fn ask(&self, f: impl Fn(&ITfKeyEventSink, &ITfContext) -> Result<BOOL>) -> bool {
        let sink = self.sink.borrow().clone();
        let ctx = unsafe { self.mgr.GetFocus().and_then(|d| d.GetTop()) };
        matches!((sink, ctx), (Some(s), Ok(c)) if f(&s, &c).is_ok_and(|b| b.as_bool()))
    }
    fn edit(&self) -> HWND {
        self.edits[self.at]
    }
    fn text_of(&self, i: usize) -> String {
        let mut b = vec![0u16; 8192];
        let n = unsafe { GetWindowTextW(self.edits[i], &mut b) } as usize;
        String::from_utf16_lossy(&b[..n])
    }
    fn text(&self) -> String {
        self.text_of(self.at)
    }
    fn modifiers(&self, shift: bool, ctrl: bool) {
        let mut st = [0u8; 256];
        for (on, vks) in [(shift, [0x10usize, 0xA0]), (ctrl, [0x11, 0xA2])] {
            for vk in vks {
                st[vk] = if on { 0x80 } else { 0 };
            }
        }
        unsafe { SetKeyboardState(&st).unwrap() };
    }
    fn lparam(vk: u32, repeat: bool, up: bool) -> LPARAM {
        let scan = unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) };
        LPARAM((1 | (scan as isize) << 16) | if repeat || up { 1 << 30 } else { 0 } | if up { 1 << 31 } else { 0 })
    }
    /// One key-down as a message loop gives it; whether the text service ate it. A key it leaves goes to the control.
    fn down(&self, vk: u32, shift: bool, repeat: bool) -> bool {
        self.down_with(vk, shift, false, repeat)
    }
    fn down_with(&self, vk: u32, shift: bool, ctrl: bool, repeat: bool) -> bool {
        self.front();
        self.modifiers(shift, ctrl);
        let (w, l) = (WPARAM(vk as usize), Self::lparam(vk, repeat, false));
        let t = Instant::now();
        let eaten = match &self.installed {
            Some(k) => unsafe { k.TestKeyDown(w, l).is_ok_and(|b| b.as_bool()) && k.KeyDown(w, l).is_ok_and(|b| b.as_bool()) },
            None => self.ask(|s, c| unsafe { s.OnTestKeyDown(c, w, l) }) && self.ask(|s, c| unsafe { s.OnKeyDown(c, w, l) }),
        };
        if eaten {
            self.times.borrow_mut().push(t.elapsed().as_secs_f64() * 1e3);
        } else {
            unsafe {
                SendMessageW(self.edit(), WM_KEYDOWN, Some(w), Some(l));
                let mut st = [0u8; 256];
                let _ = GetKeyboardState(&mut st);
                let mut ch = [0u16; 4];
                if ToUnicode(vk, (l.0 >> 16) as u32 & 0xFF, Some(&st), &mut ch, 0) == 1 {
                    SendMessageW(self.edit(), WM_CHAR, Some(WPARAM(ch[0] as usize)), Some(l));
                }
            }
        }
        pump(0);
        eaten
    }
    fn up(&self, vk: u32) {
        self.modifiers(false, false);
        let (w, l) = (WPARAM(vk as usize), Self::lparam(vk, false, true));
        if let Some(k) = &self.installed {
            unsafe {
                if k.TestKeyUp(w, l).is_ok_and(|b| b.as_bool()) {
                    let _ = k.KeyUp(w, l);
                }
            }
        } else if self.ask(|s, c| unsafe { s.OnTestKeyUp(c, w, l) }) {
            self.ask(|s, c| unsafe { s.OnKeyUp(c, w, l) });
        }
        pump(0);
    }
    fn press(&self, vk: u32) -> bool {
        let e = self.down(vk, false, false);
        self.up(vk);
        e
    }
    fn vk(c: char) -> u32 {
        match c {
            'a'..='z' => c.to_ascii_uppercase() as u32,
            '0'..='9' => c as u32,
            ' ' => 0x20, '\t' => 0x09, '\n' => 0x0D, ';' => 0xBA, '/' => 0xBF, '\'' => 0xDE, '-' => 0xBD, ',' => 0xBC, '.' => 0xBE,
            _ => panic!("no key for {c:?}"),
        }
    }
    /// Types characters by their unshifted keys; `true` when every one was eaten.
    fn ty(&self, s: &str) -> bool {
        s.chars().fold(true, |a, c| self.press(Self::vk(c)) && a)
    }
    fn clear(&self) {
        for _ in 0..4 {
            if !self.press(0x1B) {
                break;
            }
        }
        unsafe {
            let _ = SetWindowTextW(self.edit(), w!(""));
        }
        pump(5);
    }
    /// The candidate window of the DLL on this thread, when shown.
    fn window(&self) -> Option<RECT> {
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
            let out = unsafe { &mut *(l.0 as *mut (HMODULE, Option<RECT>)) };
            let mut r = RECT::default();
            unsafe {
                if IsWindowVisible(h).as_bool() && class_module(h) == out.0 .0 as usize && GetWindowRect(h, &mut r).is_ok() && r.right - r.left > 40 {
                    out.1 = Some(r);
                }
            }
            TRUE
        }
        let mut out = (self.module, None);
        unsafe {
            let _ = EnumThreadWindows(GetCurrentThreadId(), Some(each), LPARAM(&raw mut out as isize));
        }
        out.1
    }
    fn focus(&mut self, i: usize) {
        self.at = i;
        unsafe {
            let _ = SetFocus(Some(self.edits[i]));
        }
        pump(30);
    }
    /// The installed text service gets no key while another window is in front, so nothing that is seen then says anything about it. A window of
    /// autokey's in front is no interruption: it must never be there, and the check that is running fails.
    fn front(&self) {
        if self.installed.is_none() {
            return;
        }
        if let Some(who) = blocked(self.top) {
            println!("INTERRUPTED {who} is in front");
            let r = self.results.borrow();
            let bad = r.iter().filter(|x| !x.1).count();
            println!("HARNESS-DONE checks={} failed={bad} interrupted=1", r.len());
            std::process::exit(if bad > 0 { 1 } else { 3 });
        }
    }
    fn check(&self, name: &str, ok: bool, got: impl std::fmt::Debug) {
        if !ok {
            self.front();
        }
        println!("{} {name}  {got:?}", if ok { "ok  " } else { "FAIL" });
        self.results.borrow_mut().push((name.into(), ok, format!("{got:?}")));
    }
    /// The resident host of this folder: never another program of the same name.
    fn host(&self) -> Option<(u32, HANDLE)> {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
            let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snap, &mut p).is_ok();
            let mut found = None;
            while more && found.is_none() {
                if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_VM_READ, false, p.th32ProcessID) {
                    let (mut b, mut n) = ([0u16; 1024], 1024u32);
                    let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
                    let path = String::from_utf16_lossy(&b[..if ok { n as usize } else { 0 }]);
                    if path.eq_ignore_ascii_case(self.folder.join("shanjie-host.exe").to_str().unwrap()) {
                        found = Some((p.th32ProcessID, h));
                    } else {
                        let _ = CloseHandle(h);
                    }
                }
                more = Process32NextW(snap, &mut p).is_ok();
            }
            let _ = CloseHandle(snap);
            found
        }
    }
    /// Types until the host answers; the time that took.
    /// Until the A key gives `want`: the host is there, and a layout changed just before the run has taken effect.
    fn wait_ready(&self, want: &str, secs: u64) -> Option<Duration> {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) {
            if self.press(0x41) && self.text() == want {
                self.clear();
                return Some(t.elapsed());
            }
            self.clear();
            pump(200);
        }
        None
    }
}

#[cfg(target_pointer_width = "64")]
fn class_module(h: HWND) -> usize {
    unsafe { GetClassLongPtrW(h, GCLP_HMODULE) }
}
#[cfg(target_pointer_width = "32")]
fn class_module(h: HWND) -> usize {
    unsafe { GetClassLongW(h, GCLP_HMODULE) as usize }
}

fn han(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

fn shot(h: HWND, path: &str) {
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).unwrap();
        let (w, hh) = (r.right - r.left, r.bottom - r.top);
        let (sdc, dc) = (GetDC(None), CreateCompatibleDC(None));
        let bmp = CreateCompatibleBitmap(sdc, w, hh);
        SelectObject(dc, bmp.into());
        BitBlt(dc, 0, 0, w, hh, Some(sdc), r.left, r.top, SRCCOPY).unwrap();
        let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: hh, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = vec![0u8; (w * hh * 4) as usize];
        GetDIBits(dc, bmp, 0, hh as u32, Some(px.as_mut_ptr().cast()), &mut i, DIB_RGB_COLORS);
        let mut out = b"BM".to_vec();
        for v in [54 + px.len() as u32, 0, 54, 40, w as u32, hh as u32, 1 | 32 << 16, 0, px.len() as u32, 0, 0, 0, 0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend(px);
        std::fs::write(path, out).unwrap();
    }
}

fn percentiles(name: &str, v: &[f64]) {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    if let Some(max) = v.last() {
        println!("time {name}: keys={} p50={:.2} p95={:.2} p99={:.2} max={max:.2} ms", v.len(), v[v.len() / 2], v[v.len() * 95 / 100], v[v.len() * 99 / 100]);
    }
}

/// The program and window class in front (never the title) when it is neither `top` nor a window of this program or of autokey.
fn blocked(top: HWND) -> Option<String> {
    unsafe {
        let mut h = GetForegroundWindow();
        if h.is_invalid() {
            pump(50); // none for a moment while the front changes
            h = GetForegroundWindow();
        }
        if h == top {
            return None;
        }
        if h.is_invalid() {
            return Some("no window (the screen is locked, or Windows asks for permission)".into());
        }
        let (mut pid, mut c) = (0, [0u16; 200]);
        GetWindowThreadProcessId(h, Some(&mut pid));
        let n = GetClassNameW(h, &mut c) as usize;
        let class = String::from_utf16_lossy(&c[..n]);
        if pid == GetCurrentProcessId() || class.starts_with("Shanjie") {
            return None;
        }
        let mut name = String::from("?");
        if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let (mut b, mut n) = ([0u16; 1024], 1024u32);
            if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok() {
                name = String::from_utf16_lossy(&b[..n as usize]).rsplit('\\').next().unwrap_or("?").into();
            }
            let _ = CloseHandle(p);
        }
        Some(format!("{name} ({class})"))
    }
}

/// Brings the window to the front, which Windows may refuse a program started from behind another window; the installed text service gets no key there.
unsafe fn take_front(top: HWND) -> bool {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    for _ in 0..20 {
        let front = GetForegroundWindow();
        if front == top {
            return true;
        }
        let (me, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(front, None));
        let _ = AttachThreadInput(me, other, true);
        let _ = SetForegroundWindow(top);
        let _ = AttachThreadInput(me, other, false);
        pump(300);
    }
    GetForegroundWindow() == top
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let folder = PathBuf::from(args.first().expect("a folder"));
    unsafe {
        let _ = SetProcessDpiAwarenessContextSafe();
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        LoadLibraryW(w!("msftedit.dll"))?;
        let mgr: ITfThreadMgr = CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER)?;
        let mut tid = 0;
        let installed = args.iter().any(|a| a == "--installed");
        mgr.cast::<ITfThreadMgrEx>()?.ActivateEx(&mut tid, if installed { 0 } else { TF_TMAE_NOACTIVATETIP }).inspect_err(|e| eprintln!("thread manager: {e}"))?;
        let hi: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hi, lpszClassName: w!("autokeyHarness"), hbrBackground: HBRUSH(6 as _), ..Default::default() });
        let top = CreateWindowExW(WS_EX_TOPMOST, w!("autokeyHarness"), w!("autokey 測試（會自動關閉）"), WS_OVERLAPPEDWINDOW, 120, 120, 900, 560, None, None, Some(hi), None)?;
        let mut edits = Vec::new();
        for (y, h, style) in [(10, 60, 0x0004 | 0x0040), (80, 60, 0x0004 | 0x0040), (150, 40, 0x0020 | 0x0080)] {
            let e = CreateWindowExW(WS_EX_CLIENTEDGE, w!("RICHEDIT50W"), w!(""), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style), 10, y, 860, h, Some(top), None, Some(hi), None)?;
            SendMessageW(e, WM_USER + 204, Some(WPARAM(0x10000)), Some(LPARAM(0x10000))); // EM_SETEDITSTYLE, SES_USECTF
            edits.push(e);
        }
        let _ = ShowWindow(top, SW_SHOWNOACTIVATE);
        let sink = Rc::new(RefCell::new(None));
        let (module, tip) = if installed {
            if !take_front(top) {
                println!("INTERRUPTED {} is in front and does not give way", blocked(top).unwrap_or_else(|| "a window of autokey".into()));
                println!("HARNESS-DONE checks=0 failed=0 interrupted=1");
                std::process::exit(3);
            }
            let _ = SetFocus(Some(edits[0]));
            pump(50);
            let profiles: ITfInputProcessorProfileMgr = CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
            let flags = TF_IPPMF_FORPROCESS | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE;
            profiles
                .ActivateProfile(TF_PROFILETYPE_INPUTPROCESSOR, 0x0404, &CLSID_INSTALLED, &PROFILE_INSTALLED, HKL::default(), flags)
                .inspect_err(|e| eprintln!("activate the installed profile: {e}"))?;
            pump(300);
            let name = if size_of::<usize>() == 8 { w!("shanjie_tip.dll") } else { w!("shanjie_tip32.dll") };
            let m = GetModuleHandleW(name).inspect_err(|_| eprintln!("Windows did not load the text service"))?;
            let (mut b, n) = ([0u16; 1024], 0);
            let n = n + GetModuleFileNameW(Some(m), &mut b) as usize;
            println!("Windows loaded {}", String::from_utf16_lossy(&b[..n]));
            (m, None)
        } else {
            let module = LoadLibraryW(PCWSTR(wide(folder.join("shanjie_tip.dll").to_str().unwrap()).as_ptr()))?;
            type Get = unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;
            let get: Get = std::mem::transmute(GetProcAddress(module, s!("DllGetClassObject")).expect("DllGetClassObject"));
            let mut f: *mut c_void = std::ptr::null_mut();
            get(&CLSID_DEV, &IClassFactory::IID, &mut f).ok()?;
            let tip: ITfTextInputProcessorEx = IClassFactory::from_raw(f).CreateInstance(None).inspect_err(|e| eprintln!("class factory: {e}"))?;
            let ours: ITfThreadMgr = Mgr { real: mgr.clone(), sink: sink.clone() }.into();
            tip.ActivateEx(&ours, tid, 0).inspect_err(|e| eprintln!("text service: {e}"))?;
            (module, Some(tip))
        };
        let mut app = App { top, mgr: mgr.clone(), sink, installed: if installed { Some(mgr.cast()?) } else { None }, edits, at: 0, module, folder, times: RefCell::default(), results: RefCell::default() };
        app.focus(0);
        println!("focus document: {}", mgr.GetFocus().is_ok());
        let ready = app.wait_ready(if args.iter().any(|a| a == "--pinyin") { "a" } else { "ㄇ" }, 60);
        println!("host answered after {ready:?}");
        if ready.is_some() {
            if args.iter().any(|a| a == "--idle") {
                idle(&mut app);
            } else if args.iter().any(|a| a == "--pinyin") {
                pinyin(&mut app);
            } else {
            run(&mut app, top, opt("--shot"), opt("--soak").and_then(|n| n.parse().ok()).unwrap_or(2000));
            }
        } else {
            app.check("the host starts and answers", false, app.text());
        }
        if let Some(tip) = &tip {
            let _ = tip.Deactivate();
        }
        pump(50);
        // The installed product's host stays, as it was found: apps that were open before have nothing else to start it at once.
        if let Some((_, h)) = app.host().filter(|_| !installed) {
            let _ = TerminateProcess(h, 0);
        }
        let r = app.results.borrow();
        let bad = r.iter().filter(|x| !x.1).count();
        println!("HARNESS-DONE checks={} failed={bad} interrupted=0", r.len());
        std::process::exit(i32::from(bad > 0));
    }
}

#[allow(non_snake_case)]
unsafe fn SetProcessDpiAwarenessContextSafe() -> Option<()> {
    type F = unsafe extern "system" fn(isize) -> BOOL;
    unsafe {
        let f: F = std::mem::transmute(GetProcAddress(GetModuleHandleW(w!("user32.dll")).ok()?, s!("SetProcessDpiAwarenessContext"))?);
        let _ = f(-4);
    }
    Some(())
}

/// docs/spec/mobile-scheme.md §11, in a document in English mode.
fn english(app: &mut App) {
    let t = |s: &str| {
        app.clear();
        app.ty(s);
        app.text()
    };
    let a = (t("tomor"), app.window().is_some());
    app.press(0x20);
    app.check("English: a word has candidates, and Space sends it unchanged with a space", a.0 == "tomor" && a.1 && app.text() == "tomor " && app.window().is_none(), (a, app.text()));
    app.check("English: Tab then Space sends the second", t("tomor\t ") == "tomorrow ", app.text());
    app.check("English: a digit keeps the word in and a full stop follows it", t("tomor\t2.") == "tomorrow.", app.text());
    app.check("English: words one after another", t("thank y\t ") == "thank you ", app.text());
    app.clear();
    app.down(0x48, true, false);
    app.up(0x48);
    app.ty("i ");
    app.check("English: Shift gives a capital", app.text() == "Hi ", app.text());
    app.clear();
    let idle: Vec<u32> = [0x09, 0x0D, 0x08, 0x25, 0x27, 0x1B, 0x20, 0x31, 0xBE].into_iter().filter(|&k| app.down(k, false, false)).collect();
    app.check("English: with no word open the app gets every other key", idle.is_empty(), idle);
    app.clear();
    app.focus(2);
    app.clear();
    app.ty("ab1");
    app.check("English: a password field gets its keys, no window", app.window().is_none() && app.text() == "ab1", app.text());
    app.clear();
    app.focus(0);
    app.clear();
}

/// The first keys after a pause long enough for the host to give its memory back (`IDLE_TRIM_AFTER_SECS`, looked at every 30 s).
fn idle(app: &mut App) {
    for round in 0..3 {
        app.ty("jaaw ");
        app.clear();
        let mem = |app: &App| app.host().map(|(_, h)| unsafe {
            let mut c = PROCESS_MEMORY_COUNTERS::default();
            let _ = K32GetProcessMemoryInfo(h, &mut c, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
            let _ = CloseHandle(h);
            c.WorkingSetSize / (1 << 20)
        });
        let before = mem(app);
        pump(100_000);
        let after = mem(app);
        app.times.borrow_mut().clear();
        app.ty("jaaw ");
        let t: Vec<String> = app.times.borrow().iter().map(|x| format!("{x:.1}")).collect();
        app.check("after a pause the first key is answered in 50 ms", app.times.borrow().first().is_some_and(|&x| x <= 50.0), (round, before, after, t.join(" ")));
        app.clear();
    }
}

/// docs/spec/mobile-scheme.md §10, with `Layout` 3 set for the host that was started.
fn pinyin(app: &mut App) {
    let t = |s: &str| {
        app.clear();
        app.ty(s);
        app.text()
    };
    let a = (t("mingtian"), app.window().is_some());
    app.press(0x20);
    app.check("Pinyin: Space sends the preselected word", a.0 == "mingtian" && a.1 && app.text() == "明天", (a, app.text()));
    let b = t("mt\t ");
    app.check("Pinyin: initials, Tab and Space", han(&b) && b.chars().count() >= 2 || b.ends_with('t'), &b);
    app.check("Pinyin: a digit after Tab picks", t("nihao\t1") == "你好", app.text());
    app.check("Pinyin: a mark follows the word", t("nihao,") == "你好，", app.text());
    app.check("Pinyin: Enter sends the letters", t("nihao\n") == "nihao" && app.window().is_none(), app.text());
    app.times.borrow_mut().clear();
    for s in ["womenmingtianqukandianying ", "nihaoma ", "jintiantianqihenhao ", "zgr ", "xiexie "] {
        for _ in 0..6 {
            t(s);
        }
    }
    let times = app.times.borrow().clone();
    percentiles("pinyin", &times);
}

fn run(app: &mut App, top: HWND, picture: Option<String>, soak: usize) {
    let t = |s: &str| {
        app.clear();
        let e = app.ty(s);
        (e, app.text())
    };
    let (_, a01) = t("aw ");
    app.check("A01 initials and Space send one word, no space after it", han(&a01) && a01.chars().count() >= 2, &a01);
    let (_, a02) = t("aw\t ");
    app.check("A02 Tab then Space sends another word", han(&a02) && a02 != a01, &a02);
    let (_, a03) = t("a ");
    app.check("A03 one initial and Space sends", han(&a03), &a03);
    let (_, a04) = t("a8'");
    let w = app.window().is_some();
    app.press(0x20);
    app.check("A04 the first-tone key ends the syllable and Space sends what was shown", han(&a04) && w && app.text() == a04, (&a04, app.text()));
    app.check("A05 full Zhuyin", t("au/6wu0' ").1 == "明天", app.text());
    let (_, p) = t("jaaw");
    app.press(0x20);
    let s = app.text();
    app.check("A08 a sentence over four initials", p == "ㄨㄇㄇㄊ" && han(&s) && s.chars().count() == 4, (p, s));
    t("aw");
    app.down(0xBC, true, false);
    app.up(0xBC);
    let m = app.text();
    app.check("A10 a mark sends the word, then itself", m.strip_suffix('，').is_some_and(|w| han(w) && w.chars().count() == 2), &m);
    let marks: Vec<(u32, bool, char)> = vec![(0xBC, false, '，'), (0xBE, false, '。'), (0xBA, false, '；'), (0xDE, false, '、'), (0xBF, true, '？'), (0x31, true, '！')];
    let wrong: Vec<String> = marks
        .into_iter()
        .filter_map(|(vk, shift, mark)| {
            t("aw");
            app.down_with(vk, shift, true, false);
            app.up(vk);
            let m = app.text();
            (!m.strip_suffix(mark).is_some_and(|w| han(w) && w.chars().count() == 2)).then_some(m)
        })
        .collect();
    app.check("the Ctrl marks of Microsoft Bopomofo, which Mac-style key programs send", wrong.is_empty(), wrong);
    t("aw");
    let eaten = app.down(0xE7, false, false); // a character another program puts in: this harness types none, only what comes before it shows
    let m = app.text();
    app.check("a character put in by a program comes after the word, not inside it", !eaten && han(&m) && m.chars().count() == 2 && app.window().is_none(), (eaten, m));
    t("aw");
    app.down(0x20, false, false);
    for _ in 0..15 {
        app.down(0x20, false, true);
    }
    app.up(0x20);
    let held = app.text();
    app.press(0x20);
    app.check("A12 a held Space sends once; the next press is a space", han(&held) && held.chars().count() == 2 && app.text() == format!("{held} "), (held, app.text()));
    t("aw\t");
    let before = app.window();
    app.press(0x28);
    pump(20);
    let grid = app.window();
    app.press(0x1B);
    app.press(0x1B);
    app.check("A14 A15 the grid opens on the same side, Esc goes back and the symbols stay", matches!((before, grid), (Some(a), Some(b)) if b.bottom - b.top > a.bottom - a.top && a.left == b.left && a.top == b.top) && app.text() == "ㄇㄊ", (before, grid, app.text()));
    t("aw\t3");
    app.check("a digit picks and sends", han(&app.text()), app.text());
    t("aw");
    app.press(0x08);
    app.check("Backspace takes one symbol", app.text() == "ㄇ", app.text());
    t("aw\n");
    app.check("Enter sends the symbols", app.text() == "ㄇㄊ" && app.window().is_none(), app.text());
    app.clear();
    let idle: Vec<u32> = [0x09, 0x0D, 0x08, 0x25, 0x27, 0x26, 0x28, 0x1B, 0x20].into_iter().filter(|&k| app.down(k, false, false)).collect();
    app.check("with nothing composed the app gets Tab, Enter, Backspace, arrows, Esc and Space", idle.is_empty(), idle);
    app.clear();
    app.down(0x10, true, false);
    app.up(0x10);
    english(app);
    let t = |s: &str| {
        app.clear();
        app.ty(s);
        app.text()
    };
    app.ty("ab");
    app.down(0x10, true, false);
    app.up(0x10);
    let en = app.text();
    app.ty("aw");
    app.check("A20 Shift alone switches to English and back, and the open word stays", en == "ab" && app.text().contains('ㄇ'), (en, app.text()));
    if let Some(path) = &picture {
        app.clear();
        app.press(0x10);
        app.ty("tomor\t");
        pump(200);
        shot(top, &format!("{path}.english.bmp"));
        app.press(0x10);
        app.clear();
    }
    if let Some(path) = picture {
        t("jaaw\t");
        app.press(0x28);
        unsafe {
            let _ = UpdateWindow(top);
        }
        pump(200);
        shot(top, &path);
    }
    let r = {
        t("aw");
        pump(20);
        let (mut tl, mut er) = (app.window(), RECT::default());
        unsafe {
            let _ = GetWindowRect(app.edit(), &mut er);
        }
        tl.take().map(|w| (w, er))
    };
    app.check("A30 the window is under the line, near its start", r.is_some_and(|(w, e)| w.top > e.top && w.top < e.bottom && (w.left - e.left).abs() < 60), r);
    app.focus(1);
    let (first, second, w) = (app.text_of(0), app.text_of(1), app.window());
    app.check("A24 leaving for another field: the text is there at most once, no window", first.chars().count() <= 2 && second.is_empty() && w.is_none(), (first, second, w));
    app.check("the other field takes input", { app.clear(); app.ty("aw "); han(&app.text()) && app.text().chars().count() == 2 }, app.text());
    app.focus(2);
    app.clear();
    app.ty("aw");
    pump(50);
    app.check("A22 a password field shows no window", app.window().is_none(), app.window());
    app.clear();
    app.focus(0);
    app.clear();
    app.ty("aw");
    let killed = app.host().map(|(pid, h)| unsafe {
        let _ = TerminateProcess(h, 1);
        WaitForSingleObject(h, 5000);
        let _ = CloseHandle(h);
        pid
    });
    app.ty("aw ");
    let after = app.text();
    let back = app.wait_ready("ㄇ", 60);
    let again = { app.clear(); app.ty("aw "); app.text() };
    app.check("A29 the host dies while typing: the app lives and input comes back", killed.is_some() && back.is_some() && han(&again) && again.chars().count() == 2, (killed, after, back, again));
    app.clear();
    // The keys people type, then timed alone.
    app.times.borrow_mut().clear();
    for _ in 0..4 {
        for s in ["aw ", "jaaw ", "au/6wu0' ", "ji3a8'", " ", "rup wu0 ", "aw\t\t ", "2k7j;6 ", "g4z83 "] {
            app.ty(s);
        }
        app.clear();
    }
    percentiles("typing", &app.times.borrow());
    let mem = |app: &App| app.host().map(|(_, h)| unsafe {
        let mut c = PROCESS_MEMORY_COUNTERS::default();
        let _ = K32GetProcessMemoryInfo(h, &mut c, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
        let _ = CloseHandle(h);
        c.PagefileUsage / (1 << 20)
    });
    let m0 = mem(app);
    app.times.borrow_mut().clear();
    let keys: Vec<u32> = "1qaz2wsxedcrfv5tgbyhnujm8ik9ol0p346 ".chars().map(App::vk).chain([0x09, 0x08, 0x1B, 0x25, 0x27, 0x26, 0x28, 0x0D, 0xBC, 0xDE]).collect();
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    for i in 0..soak {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        app.down(keys[(x >> 9) as usize % keys.len()], x % 17 == 0, false);
        if i % 200 == 199 {
            app.clear();
        }
    }
    percentiles("random keys", &app.times.borrow());
    app.clear();
    app.ty("aw ");
    app.check("after the random keys the input still works", han(&app.text()) && m0.is_some(), (app.text(), m0, mem(app)));
}
