# tokei-sweepy (Deprecated & Archived)

> **Deprecated — Sweepy is now built into [Tokei](https://github.com/b4216/Tokei) (`v1.2.3+`).**
> This standalone plugin repository is archived and no longer maintained.
> If you are upgrading to **Tokei v1.2.3+**, **delete `trackside_plugins\sweepy.dll` and `trackside_plugins\sweepy.menu.cfg`** so the old plugin does not conflict with the built-in advisor.
>
> Credits: **[SweepTosher/umamusume-sweepy](https://github.com/SweepTosher/umamusume-sweepy)**

---

Standalone **Sweepy Brain** career advisor plugin for [Tokei](https://github.com/b4216/Tokei) (Umamusume Pretty Derby, Global), built on **Tokei Plugin API v1**.

- Opt-in by default (`enabled=false`, `show_hud=false`) — no background traffic until you turn it on.
- Subscribes to decrypted game msgpack via Tokei's SEH-guarded C-ABI callbacks (`trackside_register_response_cb` / `trackside_register_request_cb`) with no competing hooks.
- Renders a clean, flat floating HUD through Tokei's existing ImGui pass (`trackside_hud_set_json`), automatically hidden in Streamer Mode.
- Strips account identifiers (`viewer_id`, `steam_id`, `auth_key`, `session_ticket`, `device_id`, `udid`, `friend_code`, `trainer_name`, `owner_name`) before sending career state to the brain server (default: `https://mayano.top/sweepy`).

## Install

Requires **Tokei v1.1.0+** (**Tokei v1.2.0+** for Career Autoplay via Plugin API v2).

1. Copy `sweepy.dll` and `sweepy.menu.cfg` into `<game_dir>\trackside_plugins\`.
2. Start the game and open **Insert → Plugins → Local plugins → Sweepy Advisor**.
3. Set your API key (or click **Request free key**), then enable **Enable Sweepy Advisor** and **Show floating HUD**.

Career Autoplay (Grand Masters & Grand Live) always starts **OFF** on boot. Toggle it with **`F8`**, the floating HUD button, or the **Local plugins** menu. Dry-run mode and action delay are configurable in `sweepy.menu.cfg`. Parent Farmer mode includes the **Dirt G1 Circuit (24)** schedule preset (16 Turf + 8 Dirt G1s).

Settings are stored in `<game_dir>\trackside_plugins\sweepy.cfg`.

## Build

```powershell
cargo test
cargo build --release
```

Output: `target\release\sweepy.dll`.

## License

MIT
