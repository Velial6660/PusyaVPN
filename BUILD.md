# Building PusyaVPN

[Русский](README.md) · [English](README.en.md)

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
- [Android](ports/android/) includes a vendored copy of FPTN.

## Windows

```powershell
# 1. VPN core (the first run takes a while, because Conan builds boost and friends)
powershell -ExecutionPolicy Bypass -File core\build-core.ps1

# 2. App and installer
cd app
npm ci
npx tauri build
# result: app\src-tauri\target\release\bundle\nsis\PusyaVPN_1.1.1_x64-setup.exe
```

The Windows script assumes the following layout in `D:\dev`:

| Path | Tool |
| --- | --- |
| `BuildTools` | MSVC |
| `rust` | Rust |
| `pyenv` | conan, cmake |
| `nasm` | NASM |
| `conan` | Conan cache |

### Windows data

`%APPDATA%\PusyaVPN\` holds:

- `settings.json`, with the key encrypted by DPAPI;
- `pusyavpn.log`;
- `logs\` (the core's logs).

## Linux

See the [Linux guide in Russian](LINUX.md) for installation and recovery. The desktop client uses Rust, GTK 3, WebKitGTK 4.1 and Ayatana AppIndicator. Building the core requires a C++17 compiler, CMake, Conan 2, Python 3.10+ and libunistring. Install Node.js, pkg-config and the packaging tools for your target. Run one command from the repository root as a regular user.

| Target | Command | Additional tools |
| --- | --- | --- |
| Arch Linux x86_64 | `./build-linux.sh arch` | makepkg |
| AppImage (experimental) | `./build-linux.sh appimage` | npm, Tauri bundling tools |
| Both | `./build-linux.sh all` | All of the above |

Output goes to `dist/`. For a fully populated local cache, use `PUSYAVPN_OFFLINE=1 ./build-linux.sh arch`. The AppImage requires a separate privileged backend installation. See [LINUX.md](LINUX.md#appimage) before testing.

## Android

Follow the [Android build notes](ports/android/README.md) for JDK 17, the SDK, NDK and Conan profiles. The FPTN source is already under `ports/android/app/src/main/cpp/libs/fptn/`.

```sh
cd ports/android
./gradlew :app:assembleFossDebug
```

Look in `app/build/outputs/apk/foss/debug/` under the Android project. Debug builds have a separate application ID. Keep signing credentials and any local Google services configuration out of Git.
