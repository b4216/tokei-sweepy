//! Dynamic bindings to Tokei Plugin API v1 (exported by `trackside.dll`).

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

pub type PacketCallback = unsafe extern "C" fn(data: *const u8, len: usize, user_data: *mut c_void);
pub type ActionCallback =
    unsafe extern "C" fn(action_ptr: *const u8, action_len: usize, user_data: *mut c_void);

type VersionFn = unsafe extern "C" fn() -> u32;
type RegPacketFn = unsafe extern "C" fn(cb: PacketCallback, user_data: *mut c_void) -> u64;
type UnregPacketFn = unsafe extern "C" fn(id: u64) -> bool;
type HudSetFn = unsafe extern "C" fn(*const u8, usize, *const u8, usize) -> bool;
type HudClearFn = unsafe extern "C" fn(*const u8, usize) -> bool;
type RegActionFn = unsafe extern "C" fn(*const u8, usize, ActionCallback, *mut c_void) -> bool;
type UnregActionFn = unsafe extern "C" fn(*const u8, usize) -> bool;

#[derive(Clone, Copy)]
pub struct HostApi {
    reg_resp: RegPacketFn,
    unreg_resp: UnregPacketFn,
    reg_req: RegPacketFn,
    unreg_req: UnregPacketFn,
    hud_set: HudSetFn,
    hud_clear: HudClearFn,
    reg_action: RegActionFn,
    unreg_action: UnregActionFn,
}

unsafe fn resolve<T: Copy>(module: *mut c_void, name: &[u8]) -> Option<T> {
    let addr = GetProcAddress(module, name.as_ptr())?;
    Some(std::mem::transmute_copy(&addr))
}

impl HostApi {
    /// Try to resolve all Tokei Plugin API v1 exports from the loaded `trackside.dll`.
    pub fn try_connect() -> Option<Self> {
        let wide: Vec<u16> = "trackside.dll\0".encode_utf16().collect();
        unsafe {
            let module = GetModuleHandleW(wide.as_ptr());
            if module.is_null() {
                return None;
            }
            let ver: VersionFn = resolve(module, b"trackside_plugin_api_version\0")?;
            if ver() < 1 {
                return None;
            }
            Some(Self {
                reg_resp: resolve(module, b"trackside_register_response_cb\0")?,
                unreg_resp: resolve(module, b"trackside_unregister_response_cb\0")?,
                reg_req: resolve(module, b"trackside_register_request_cb\0")?,
                unreg_req: resolve(module, b"trackside_unregister_request_cb\0")?,
                hud_set: resolve(module, b"trackside_hud_set_json\0")?,
                hud_clear: resolve(module, b"trackside_hud_clear\0")?,
                reg_action: resolve(module, b"trackside_register_action_cb\0")?,
                unreg_action: resolve(module, b"trackside_unregister_action_cb\0")?,
            })
        }
    }

    /// Poll until `trackside.dll` is loaded and exports API v1 (or timeout expires).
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
}
