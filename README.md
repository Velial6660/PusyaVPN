# PusyaVPN

[Linux](LINUX.md) · [Android](ports/android/) · [Desktop](app/)

Android uses a vendored FPTN tree. Supply any required google-services.json and signing credentials locally.

# PusyaVPN for Windows

A desktop client for Windows 10/11 built on the FPTN VPN core (MIT).

## Structure

- `app/` is the Tauri app.
  - `app/src/` is the interface (HTML/CSS/JS, RU/EN).
  - `app/src-tauri/src/` is the logic:
    - `token.rs` parses `fptn:` / `fptnb:` keys.
    - `vpn.rs` starts the core and reconnects when the connection drops.
    - `firewall.rs` is the kill switch, built on Windows Firewall.
    - `sys.rs` holds DPAPI, traffic counters, autostart and ping.
    - `tray.rs` is the tray icon.
- `core/` holds the FPTN core build.
  - `fptn-pusya.patch` lets the app stop the core cleanly over stdin and adds `PUSYA:*` status lines.
  - `build-core.ps1` builds `fptn-client-cli.exe` and copies it, with `wintun.dll`, into `app/src-tauri/resources/core`.
- `mockup/` is the approved mockup.

## Build

```powershell
# 1. VPN core (the first run takes a while, because Conan builds boost and friends)
powershell -ExecutionPolicy Bypass -File core\build-core.ps1

# 2. App and installer
cd app
npm install
npx tauri build
# result: app\src-tauri\target\release\bundle\nsis\PusyaVPN_1.0.0_x64-setup.exe
```

Tools live in `D:\dev`:

| Path | Tool |
| --- | --- |
| `BuildTools` | MSVC |
| `rust` | Rust |
| `pyenv` | conan, cmake |
| `nasm` | NASM |
| `conan` | Conan cache |

## Where the app keeps data

`%APPDATA%\PusyaVPN\` holds:

- `settings.json`, with the key encrypted by DPAPI;
- `pusyavpn.log`;
- `logs\` (the core's logs).
