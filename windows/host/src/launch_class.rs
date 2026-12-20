//! The COM class Windows starts the host by (docs/spec/windows-tip.md §5.2). A program that may not start the host itself (a packaged app
//! such as Notepad, a sandbox, an elevated program) asks for this class; the COM service then runs `shanjie-host.exe` as the signed-in
//! user. The class only answers that the host is there: it makes no object, and keys still go through the pipe and its checks.
use crate::guard;
use shanjie_win_proto::ids::IDS;
use std::ffi::c_void;
use windows::Win32::Foundation::CLASS_E_CLASSNOTAVAILABLE;
use windows::Win32::System::Com::{CoInitializeEx, CoRegisterClassObject, IClassFactory, IClassFactory_Impl, CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, REGCLS_MULTIPLEUSE};
use windows_core::{implement, Error, IUnknown, Ref, Result, BOOL, GUID};

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, _outer: Ref<'_, IUnknown>, _iid: *const GUID, object: *mut *mut c_void) -> Result<()> {
        if !object.is_null() {
            // SAFETY: checked non-null; COM passes a valid out pointer.
            unsafe { *object = std::ptr::null_mut() };
        }
        Err(Error::from_hresult(CLASS_E_CLASSNOTAVAILABLE))
    }
    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

/// Registers the class for the life of the process, on a thread of its own (the class lives as long as its COM apartment). A failure
/// changes nothing for this process: whoever asked Windows to start it gets an error it ignores, and finds the pipe.
pub fn spawn() {
    let _ = std::thread::Builder::new().name("launch-class".into()).stack_size(256 * 1024).spawn(|| {
        guard::run((), || {
            // SAFETY: COM stays initialised on this thread, which never ends once the class is registered.
            unsafe {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                    return;
                }
                let factory: IClassFactory = Factory.into();
                if CoRegisterClassObject(&GUID::from_u128(IDS.host_class), &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE).is_ok() {
                    loop {
                        std::thread::park();
                    }
                }
            }
        });
    });
}
