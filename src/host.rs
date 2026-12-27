//! Dynamic bindings to Tokei Plugin API v1/v2 (exported by `trackside.dll`).

use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

pub type PacketCallback = unsafe extern "C" fn(data: *const u8, len: usize, user_data: *mut c_void);
pub type ActionCallback =
    unsafe extern "C" fn(action_ptr: *const u8, action_len: usize, user_data: *mut c_void);
pub type MainThreadCallback = unsafe extern "C" fn(user_data: *mut c_void);
pub type ButtonUpdateCallback = unsafe extern "C" fn(btn: *mut c_void, user_data: *mut c_void);

type VersionFn = unsafe extern "C" fn() -> u32;
type RegPacketFn = unsafe extern "C" fn(cb: PacketCallback, user_data: *mut c_void) -> u64;
type UnregPacketFn = unsafe extern "C" fn(id: u64) -> bool;
type HudSetFn = unsafe extern "C" fn(*const u8, usize, *const u8, usize) -> bool;
type HudClearFn = unsafe extern "C" fn(*const u8, usize) -> bool;
type RegActionFn = unsafe extern "C" fn(*const u8, usize, ActionCallback, *mut c_void) -> bool;
type UnregActionFn = unsafe extern "C" fn(*const u8, usize) -> bool;

type RegMainFn = unsafe extern "C" fn(cb: MainThreadCallback, user_data: *mut c_void) -> u64;
type UnregMainFn = unsafe extern "C" fn(id: u64) -> bool;
type RegBtnFn = unsafe extern "C" fn(cb: ButtonUpdateCallback, user_data: *mut c_void) -> u64;
type UnregBtnFn = unsafe extern "C" fn(id: u64) -> bool;
type UiClickFn = unsafe extern "C" fn(*mut c_void) -> bool;
type MakePedFn = unsafe extern "C" fn() -> *mut c_void;
type UiBusyGetFn = unsafe extern "C" fn() -> bool;
type UiBusySetFn = unsafe extern "C" fn(bool);
type BoolFn = unsafe extern "C" fn() -> bool;

#[derive(Clone, Copy)]
pub struct HostApi {
    pub version: u32,
    reg_resp: RegPacketFn,
    unreg_resp: UnregPacketFn,
    reg_req: RegPacketFn,
    unreg_req: UnregPacketFn,
    hud_set: HudSetFn,
    hud_clear: HudClearFn,
    reg_action: RegActionFn,
    unreg_action: UnregActionFn,
    // Optional v2 exports
    reg_main: Option<RegMainFn>,
    unreg_main: Option<UnregMainFn>,
    reg_btn: Option<RegBtnFn>,
    unreg_btn: Option<UnregBtnFn>,
    ui_click: Option<UiClickFn>,
    make_ped: Option<MakePedFn>,
    ui_is_busy: Option<UiBusyGetFn>,
    ui_set_busy: Option<UiBusySetFn>,
    is_streamer: Option<BoolFn>,
    in_overlay: Option<BoolFn>,
}

static HOST: OnceLock<HostApi> = OnceLock::new();

unsafe fn resolve<T: Copy>(module: *mut c_void, name: &[u8]) -> Option<T> {
    let addr = GetProcAddress(module, name.as_ptr())?;
    Some(std::mem::transmute_copy(&addr))
}

impl HostApi {
    /// Try to resolve Tokei Plugin API v1/v2 exports from the loaded `trackside.dll`.
    pub fn try_connect() -> Option<Self> {
        let wide: Vec<u16> = "trackside.dll\0".encode_utf16().collect();
        unsafe {
            let module = GetModuleHandleW(wide.as_ptr());
            if module.is_null() {
                return None;
            }
            let ver_fn: VersionFn = resolve(module, b"trackside_plugin_api_version\0")?;
            let version = ver_fn();
            if version < 1 {
                return None;
            }
            let api = Self {
                version,
                reg_resp: resolve(module, b"trackside_register_response_cb\0")?,
                unreg_resp: resolve(module, b"trackside_unregister_response_cb\0")?,
                reg_req: resolve(module, b"trackside_register_request_cb\0")?,
                unreg_req: resolve(module, b"trackside_unregister_request_cb\0")?,
                hud_set: resolve(module, b"trackside_hud_set_json\0")?,
                hud_clear: resolve(module, b"trackside_hud_clear\0")?,
                reg_action: resolve(module, b"trackside_register_action_cb\0")?,
                unreg_action: resolve(module, b"trackside_unregister_action_cb\0")?,
                reg_main: resolve(module, b"trackside_register_main_thread_cb\0"),
                unreg_main: resolve(module, b"trackside_unregister_main_thread_cb\0"),
                reg_btn: resolve(module, b"trackside_register_button_update_cb\0"),
                unreg_btn: resolve(module, b"trackside_unregister_button_update_cb\0"),
                ui_click: resolve(module, b"trackside_ui_click\0"),
                make_ped: resolve(module, b"trackside_ui_make_pointer_event\0"),
                ui_is_busy: resolve(module, b"trackside_ui_is_busy\0"),
                ui_set_busy: resolve(module, b"trackside_ui_set_busy\0"),
                is_streamer: resolve(module, b"trackside_is_streamer_mode\0"),
                in_overlay: resolve(module, b"trackside_in_overlay\0"),
            };
            let _ = HOST.set(api);
            Some(api)
        }
    }

    pub fn wait_connect(timeout: Duration) -> Option<Self> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(api) = Self::try_connect() {
                return Some(api);
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    pub fn register_response_cb(&self, cb: PacketCallback) -> u64 {
        unsafe { (self.reg_resp)(cb, std::ptr::null_mut()) }
    }

    #[allow(dead_code)]
    pub fn unregister_response_cb(&self, id: u64) -> bool {
        unsafe { (self.unreg_resp)(id) }
    }

    pub fn register_request_cb(&self, cb: PacketCallback) -> u64 {
        unsafe { (self.reg_req)(cb, std::ptr::null_mut()) }
    }

    #[allow(dead_code)]
    pub fn unregister_request_cb(&self, id: u64) -> bool {
        unsafe { (self.unreg_req)(id) }
    }

    pub fn hud_set_json(&self, id: &str, json: &str) -> bool {
        unsafe { (self.hud_set)(id.as_ptr(), id.len(), json.as_ptr(), json.len()) }
    }

    pub fn hud_clear(&self, id: &str) -> bool {
        unsafe { (self.hud_clear)(id.as_ptr(), id.len()) }
    }

    pub fn register_action_cb(&self, id: &str, cb: ActionCallback) -> bool {
        unsafe { (self.reg_action)(id.as_ptr(), id.len(), cb, std::ptr::null_mut()) }
    }

    #[allow(dead_code)]
    pub fn unregister_action_cb(&self, id: &str) -> bool {
        unsafe { (self.unreg_action)(id.as_ptr(), id.len()) }
    }

    pub fn register_main_thread_cb(&self, cb: MainThreadCallback) -> u64 {
        match self.reg_main {
            Some(f) => unsafe { f(cb, std::ptr::null_mut()) },
            None => 0,
        }
    }

    #[allow(dead_code)]
    pub fn unregister_main_thread_cb(&self, id: u64) -> bool {
        match self.unreg_main {
            Some(f) => unsafe { f(id) },
            None => false,
        }
    }

    pub fn register_button_update_cb(&self, cb: ButtonUpdateCallback) -> u64 {
        match self.reg_btn {
            Some(f) => unsafe { f(cb, std::ptr::null_mut()) },
            None => 0,
        }
    }

    #[allow(dead_code)]
    pub fn unregister_button_update_cb(&self, id: u64) -> bool {
        match self.unreg_btn {
            Some(f) => unsafe { f(id) },
            None => false,
        }
    }
}

pub fn has_v2() -> bool {
    HOST.get().map(|h| h.reg_main.is_some() && h.ui_click.is_some()).unwrap_or(false)
}

pub fn ui_click(btn: *mut c_void) -> bool {
    match HOST.get().and_then(|h| h.ui_click) {
        Some(f) => unsafe { f(btn) },
        None => false,
    }
}

pub fn make_pointer_event() -> *mut c_void {
    match HOST.get().and_then(|h| h.make_ped) {
        Some(f) => unsafe { f() },
        None => std::ptr::null_mut(),
    }
}

pub fn ui_is_busy() -> bool {
    match HOST.get().and_then(|h| h.ui_is_busy) {
        Some(f) => unsafe { f() },
        None => false,
    }
}

pub fn ui_set_busy(busy: bool) {
    if let Some(f) = HOST.get().and_then(|h| h.ui_set_busy) {
        unsafe { f(busy) };
    }
}

pub fn is_streamer_mode() -> bool {
    match HOST.get().and_then(|h| h.is_streamer) {
        Some(f) => unsafe { f() },
        None => false,
    }
}

pub fn in_overlay() -> bool {
    match HOST.get().and_then(|h| h.in_overlay) {
        Some(f) => unsafe { f() },
        None => false,
    }
}
