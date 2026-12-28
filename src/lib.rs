//! Standalone Sweepy Advisor plugin for Tokei (Plugin API v1).
//!
//! Lives in `<game_dir>\trackside_plugins\sweepy.dll` alongside `sweepy.menu.cfg`.
//! Subscribes to decrypted game msgpack via Tokei's C-ABI callbacks and renders a
//! clean declarative floating HUD inside Tokei's ImGui pass.

mod autoplay;
mod catalog;
mod client;
mod engine;
mod gemini;
mod host;
mod hud;
mod il2cpp;
mod msgpack;
mod stripper;

use std::ffi::c_void;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{DisableThreadLibraryCalls, GetModuleFileNameW};

const PLUGIN_ID: &str = "sweepy";
const DEFAULT_CFG: &str = "\
# Sweepy Advisor configuration (auto-saved)
enabled=false
show_hud=false
hud_toggle_key=End
auto_ask=true
mode=scoremaxxer
advise_skills=false
burn_clocks=false
force_race_schedule=false
coach_enabled=false
coach_backend=gemini
coach_api_key=
coach_blueprint=cm24_long_s
coach_goal_prompt=
autoplay_dry_run=false
autoplay_delay_ms=650
api_url=https://mayano.top/sweepy
api_key=
status_line=Disabled
";

static STARTED: AtomicBool = AtomicBool::new(false);

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn game_dir() -> PathBuf {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) }
        as usize;
    PathBuf::from(String::from_utf16_lossy(&buf[..n]))
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn log(msg: &str) {
    let dir = game_dir().join("trackside-logs");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("sweepy.log");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "[sweepy] {msg}");
    }
}

fn cfg_path() -> PathBuf {
    game_dir().join("trackside_plugins").join("sweepy.cfg")
}

pub fn parse_kv(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            kv_set(&mut out, k.trim(), v.trim());
        }
    }
    out
}

pub fn serialize_kv(entries: &[(String, String)]) -> String {
    let mut out = String::from("# Sweepy Advisor configuration (auto-saved)\n");
    for (k, v) in entries {
        out.push_str(&format!("{k}={v}\n"));
    }
    out
}

fn kv_get<'a>(entries: &'a [(String, String)], key: &str) -> Option<&'a str> {
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn kv_set(entries: &mut Vec<(String, String)>, key: &str, val: &str) {
    if let Some((_, v)) = entries.iter_mut().find(|(k, _)| k == key) {
        v.clear();
        v.push_str(val);
    } else {
        entries.push((key.to_string(), val.to_string()));
    }
}

fn parse_bool(val: &str, default: bool) -> bool {
    match val.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => true,
        "false" | "0" | "no" | "off" => false,
        _ => default,
    }
}

pub fn parse_vk(name: &str) -> Option<i32> {
    let s = name.trim().to_ascii_lowercase();
    match s.as_str() {
        "" | "none" | "off" => None,
        "end" => Some(0x23),
        "home" => Some(0x24),
        "insert" | "ins" => Some(0x2D),
        "delete" | "del" => Some(0x2E),
        "pageup" | "pgup" => Some(0x21),
        "pagedown" | "pgdn" => Some(0x22),
        "f1" => Some(0x70),
        "f2" => Some(0x71),
        "f3" => Some(0x72),
        "f4" => Some(0x73),
        "f5" => Some(0x74),
        "f6" => Some(0x75),
        "f7" => Some(0x76),
        "f8" => Some(0x77),
        "f9" => Some(0x78),
        "f10" => Some(0x79),
        "f11" => Some(0x7A),
        "f12" => Some(0x7B),
        other => other
            .strip_prefix("0x")
            .and_then(|hex| i32::from_str_radix(hex, 16).ok()),
    }
}

fn ensure_default_cfg(path: &Path) {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, DEFAULT_CFG);
    }
}

fn apply_cfg_from_disk(path: &Path) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let kv = parse_kv(&text);
    let prev = engine::get_config();

    let enabled = kv_get(&kv, "enabled")
        .map(|v| parse_bool(v, prev.enabled))
        .unwrap_or(prev.enabled);
    let show_hud = kv_get(&kv, "show_hud")
        .map(|v| parse_bool(v, prev.show_hud))
        .unwrap_or(prev.show_hud);
    let hud_toggle_key = kv_get(&kv, "hud_toggle_key")
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| prev.hud_toggle_key.clone());
    let auto_ask = kv_get(&kv, "auto_ask")
        .map(|v| parse_bool(v, prev.auto_ask))
        .unwrap_or(prev.auto_ask);
    let advise_skills = kv_get(&kv, "advise_skills")
        .map(|v| parse_bool(v, prev.advise_skills))
        .unwrap_or(prev.advise_skills);
    let burn_clocks = kv_get(&kv, "burn_clocks")
        .map(|v| parse_bool(v, prev.burn_clocks))
        .unwrap_or(prev.burn_clocks);
    let force_schedule_in_scoremaxxer = kv_get(&kv, "force_race_schedule")
        .map(|v| parse_bool(v, prev.force_schedule_in_scoremaxxer))
        .unwrap_or(prev.force_schedule_in_scoremaxxer);
    let coach_enabled = kv_get(&kv, "coach_enabled")
        .map(|v| parse_bool(v, prev.strategy_coach.enabled))
        .unwrap_or(prev.strategy_coach.enabled);
    let coach_backend = kv_get(&kv, "coach_backend")
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| matches!(v.as_str(), "gemini" | "agy" | "rules"))
        .unwrap_or_else(|| prev.strategy_coach.backend.clone());
    let coach_api_key = kv_get(&kv, "coach_api_key")
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|| prev.strategy_coach.api_key.clone());
    let coach_blueprint = kv_get(&kv, "coach_blueprint")
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| prev.strategy_coach.blueprint.preset_slug.clone());
    let coach_goal_prompt = kv_get(&kv, "coach_goal_prompt")
        .map(|v| v.trim().to_string())
        .unwrap_or_default();
    let autoplay_dry_run = kv_get(&kv, "autoplay_dry_run")
        .map(|v| parse_bool(v, prev.autoplay_dry_run))
        .unwrap_or(prev.autoplay_dry_run);
    let autoplay_delay_ms = kv_get(&kv, "autoplay_delay_ms")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(prev.autoplay_delay_ms)
        .clamp(250, 3000);
    let mode = kv_get(&kv, "mode")
        .map(|v| {
            if v.eq_ignore_ascii_case("parent_farmer") {
                "parent_farmer".to_string()
            } else {
                "scoremaxxer".to_string()
            }
        })
        .unwrap_or_else(|| prev.mode.clone());
    let api_url = kv_get(&kv, "api_url")
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| prev.api_url.clone());
    let api_key = kv_get(&kv, "api_key")
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|| prev.api_key.clone());

    let mode_changed = mode != prev.mode;
    let recheck = (enabled && !prev.enabled) || api_url != prev.api_url || api_key != prev.api_key;
    engine::update_config(
        |c| {
            c.enabled = enabled;
            c.show_hud = show_hud;
            c.hud_toggle_key = hud_toggle_key;
            c.auto_ask = auto_ask;
            c.advise_skills = advise_skills;
            c.burn_clocks = burn_clocks;
            c.force_schedule_in_scoremaxxer = force_schedule_in_scoremaxxer;
            c.strategy_coach.enabled = coach_enabled;
            c.strategy_coach.backend = coach_backend;
            c.strategy_coach.api_key = coach_api_key;
            if !coach_goal_prompt.is_empty() {
                if coach_goal_prompt != c.strategy_coach.blueprint.goal_prompt {
                    gemini::apply_goal_prompt(&mut c.strategy_coach.blueprint, &coach_goal_prompt);
                }
            } else if coach_blueprint != c.strategy_coach.blueprint.preset_slug {
                c.strategy_coach.blueprint = gemini::blueprint_preset(&coach_blueprint);
            }
            c.autoplay_dry_run = autoplay_dry_run;
            c.autoplay_delay_ms = autoplay_delay_ms;
            c.mode = mode;
            c.api_url = api_url;
            c.api_key = api_key;
        },
        mode_changed,
        recheck,
    );
}

fn sync_cfg_field(path: &Path, updates: &[(&str, &str)]) -> Option<SystemTime> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| DEFAULT_CFG.to_string());
    let mut kv = parse_kv(&text);
    let mut changed = false;
    for &(k, v) in updates {
        if kv_get(&kv, k) != Some(v) {
            kv_set(&mut kv, k, v);
            changed = true;
        }
    }
    if changed {
        let _ = std::fs::write(path, serialize_kv(&kv));
    }
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn status_summary(snap: &engine::UiSnapshot, cfg: &engine::SweepyConfig) -> String {
    if !cfg.enabled {
        return "Disabled".into();
    }
    match snap.brain_status.as_str() {
        "ready" => "Ready".into(),
        "working" => "Working".into(),
        "no_key" => "API key required".into(),
        "error" => {
            if snap.brain_detail.is_empty() {
                "Error".into()
            } else {
                format!("Error: {}", hud::clean_ascii(&snap.brain_detail))
            }
        }
        other => other.to_string(),
    }
}

unsafe extern "C" fn on_response(data: *const u8, len: usize, _ud: *mut c_void) {
    if data.is_null() || len == 0 {
        return;
    }
    let slice = std::slice::from_raw_parts(data, len);
    engine::note_response(slice);
}

unsafe extern "C" fn on_request(data: *const u8, len: usize, _ud: *mut c_void) {
    if data.is_null() || len == 0 {
        return;
    }
    let slice = std::slice::from_raw_parts(data, len);
    engine::note_request(slice);
}

unsafe extern "C" fn on_main_thread(_ud: *mut c_void) {
    autoplay::pump();
}

unsafe extern "C" fn on_button_update(btn: *mut c_void, _ud: *mut c_void) {
    autoplay::on_button_update(btn);
}

unsafe extern "C" fn on_action(ptr: *const u8, len: usize, _ud: *mut c_void) {
    if ptr.is_null() || len == 0 {
        return;
    }
    let Ok(action) = std::str::from_utf8(std::slice::from_raw_parts(ptr, len)) else {
        return;
    };
    let path = cfg_path();
    match action {
        "reask" => engine::reask_now(),
        "reset" => engine::reset_session(),
        "request_free_key" => engine::request_free_key(),
        "toggle_hud" => {
            let next = !engine::get_config().show_hud;
            engine::update_config(|c| c.show_hud = next, false, false);
            let _ = sync_cfg_field(&path, &[("show_hud", if next { "true" } else { "false" })]);
        }
        "toggle_autoplay" => {
            if host::has_v2() {
                autoplay::toggle("UI");
            } else {
                log("autoplay requires Tokei Plugin API v2");
            }
        }
        "toggle_mode" => {
            let next = if engine::get_config().mode == "parent_farmer" {
                "scoremaxxer"
            } else {
                "parent_farmer"
            };
            engine::update_config(|c| c.mode = next.into(), true, false);
            let _ = sync_cfg_field(&path, &[("mode", next)]);
        }
        "toggle_skills" => {
            let next = !engine::get_config().advise_skills;
            engine::update_config(|c| c.advise_skills = next, false, false);
            let _ = sync_cfg_field(&path, &[("advise_skills", if next { "true" } else { "false" })]);
            engine::reask_now();
        }
        "toggle_clocks" => {
            let next = !engine::get_config().burn_clocks;
            engine::update_config(|c| c.burn_clocks = next, false, false);
            let _ = sync_cfg_field(&path, &[("burn_clocks", if next { "true" } else { "false" })]);
        }
        _ => log(&format!("unknown action: {action}")),
    }
}

fn worker() {
    let path = cfg_path();
    ensure_default_cfg(&path);
    apply_cfg_from_disk(&path);
    engine::init();

    let Some(api) = host::HostApi::wait_connect(Duration::from_secs(60)) else {
        log("trackside.dll Plugin API v1 not found; exiting worker");
        return;
    };
    let _rid = api.register_response_cb(on_response);
    let _qid = api.register_request_cb(on_request);
    let _ = api.register_action_cb(PLUGIN_ID, on_action);
    if host::has_v2() {
        let _mid = api.register_main_thread_cb(on_main_thread);
        let _bid = api.register_button_update_cb(on_button_update);
        log(&format!("connected to Tokei Plugin API v{} (autoplay ready)", api.version));
    } else {
        log(&format!("connected to Tokei Plugin API v{} (autoplay unavailable)", api.version));
    }

    let mut last_mtime = file_mtime(&path);
    let mut last_hud_json = String::new();
    let mut last_status = String::new();
    let mut last_api_key = engine::get_config().api_key;
    let mut hud_visible = false;
    let mut hud_key_was_down = false;
    let mut tick: u8 = 0;

    loop {
        let mut force_sync = false;
        let cfg_now = engine::get_config();
        if cfg_now.enabled {
            if let Some(vk) = parse_vk(&cfg_now.hud_toggle_key) {
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
                let down = unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 };
                if down && !hud_key_was_down {
                    let next = !cfg_now.show_hud;
                    engine::update_config(|c| c.show_hud = next, false, false);
                    last_mtime =
                        sync_cfg_field(&path, &[("show_hud", if next { "true" } else { "false" })]);
                    log(&format!(
                        "HUD toggled {} via {}",
                        if next { "ON" } else { "OFF" },
                        cfg_now.hud_toggle_key
                    ));
                    force_sync = true;
                }
                hud_key_was_down = down;
            } else {
                hud_key_was_down = false;
            }
        } else {
            hud_key_was_down = false;
        }

        if force_sync || tick == 0 {
            let mt = file_mtime(&path);
            if mt != last_mtime {
                last_mtime = mt;
                apply_cfg_from_disk(&path);
                last_api_key = engine::get_config().api_key;
            }

            let cfg = engine::get_config();
            let snap = engine::get_ui_snapshot();

            // Sync back API key (e.g. from "Request free key") and status_line to sweepy.cfg.
            let status = status_summary(&snap, &cfg);
            let mut updates: Vec<(&str, &str)> = Vec::new();
            if status != last_status {
                updates.push(("status_line", &status));
            }
            if cfg.api_key != last_api_key {
                updates.push(("api_key", &cfg.api_key));
            }
            if !updates.is_empty() {
                last_mtime = sync_cfg_field(&path, &updates);
                last_status = status;
                last_api_key = cfg.api_key.clone();
            }

            // Push declarative HUD JSON only when visibility or content changes.
            let want_hud = cfg.enabled && cfg.show_hud;
            if want_hud {
                let json = hud::build_hud_json(&snap, &cfg);
                if json != last_hud_json {
                    api.hud_set_json(PLUGIN_ID, &json);
                    last_hud_json = json;
                }
                hud_visible = true;
            } else if hud_visible {
                api.hud_clear(PLUGIN_ID);
                last_hud_json.clear();
                hud_visible = false;
            }
        }

        tick = (tick + 1) % 5;
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[no_mangle]
pub unsafe extern "system" fn DllMain(
    hinst: HMODULE,
    reason: u32,
    _reserved: *mut c_void,
) -> i32 {
    const DLL_PROCESS_ATTACH: u32 = 1;
    if reason == DLL_PROCESS_ATTACH {
        DisableThreadLibraryCalls(hinst);
        if !STARTED.swap(true, Ordering::SeqCst) {
            let _ = std::thread::Builder::new()
                .name("sweepy-worker".into())
                .spawn(worker);
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cfg_roundtrip_preserves_unknown_keys_and_defaults_opt_in() {
        let mut kv = parse_kv(DEFAULT_CFG);
        assert!(!parse_bool(kv_get(&kv, "enabled").unwrap(), true));
        assert!(!parse_bool(kv_get(&kv, "show_hud").unwrap(), true));
        assert_eq!(kv_get(&kv, "hud_toggle_key"), Some("End"));
        kv_set(&mut kv, "custom_key", "keep_me");
        kv_set(&mut kv, "enabled", "true");
        let back = parse_kv(&serialize_kv(&kv));
        assert_eq!(kv_get(&back, "enabled"), Some("true"));
        assert_eq!(kv_get(&back, "custom_key"), Some("keep_me"));
    }

    #[test]
    fn parse_vk_handles_named_and_hex_keys() {
        assert_eq!(parse_vk("End"), Some(0x23));
        assert_eq!(parse_vk("home"), Some(0x24));
        assert_eq!(parse_vk("F9"), Some(0x78));
        assert_eq!(parse_vk("None"), None);
        assert_eq!(parse_vk("0x23"), Some(0x23));
    }
}
