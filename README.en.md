<p align="center">
  <img src="app/src-tauri/icons/128x128.png" width="80" alt="">
</p>
<h1 align="center">PusyaVPN</h1>
<p align="center">
  <a href="README.md">Русский</a> · <strong>English</strong>
</p>
<p align="center">
  <a href="#windows">Windows</a> · <a href="#android">Android</a> · <a href="#linux">Linux</a> · <a href="#help">Help</a>
</p>

PusyaVPN connects your computer or phone to a VPN using an FPTN access key. The key includes your available servers, so you can connect without entering server addresses.

## Get started

1. Open the [PusyaVPN Telegram bot](https://t.me/MyPayAmnezia_bot) and select **Мой ключ** (My key). Copy the entire key, including the `fptn:` or `fptnb:` prefix.
2. Choose your platform below. For your first connection, leave automatic server selection enabled.

| Platform | Installer | Version |
| --- | --- | --- |
| [Windows 10 and 11 · x64](#windows) | `PusyaVPN_1.1.1_x64-setup.exe` | 1.1.1 |
| [Android 8.0 or later](#android) | `PusyaVPN_Android_1.0.0.1-test.apk` | 1.0.0.1 · test build |
| [Ryoku and Arch Linux · x86_64](#linux) | `pusyavpn-1.1.1-5-x86_64.pkg.tar.zst` | 1.1.1-5 |

No installers have been published on the [Releases page](https://github.com/Velial6660/PusyaVPN/releases) yet. Ask the project owner for the file listed above. **Code → Download ZIP** downloads the source code. To build it yourself, see the [build guide](BUILD.md).

<details>
<summary>Verify a download with SHA-256</summary>

In the download folder, run `Get-FileHash .\PusyaVPN_1.1.1_x64-setup.exe -Algorithm SHA256` in PowerShell or `sha256sum ./pusyavpn-1.1.1-5-x86_64.pkg.tar.zst` on Linux. For the APK, substitute its filename. Compare the result with the matching line below. If the values differ, check the version with the owner before installing.

```text
b3a9bbb5f844c3a599bf5fad7536d6bc86b2dff94036665b7867cab05876fdda  PusyaVPN_1.1.1_x64-setup.exe
af84562dc4af4f14535aa6271e297e4d13e35783ed995d8187736c0bf706ae3f  PusyaVPN_Android_1.0.0.1-test.apk
d9006e40eb1901425ef03626116f91ddd7c930e92eb2486f43b382cbdb647af4  pusyavpn-1.1.1-5-x86_64.pkg.tar.zst
```

</details>

> [!IMPORTANT]
> Your key grants access to your VPN. Keep it and your personal link private, including in screenshots. Use the access key for the first connection. You can link your personal page later.

<a id="windows"></a>
## Windows

1. Run the `.exe` installer and follow the prompts. Check where the file came from before approving administrator access. The client needs permission to create a network adapter and configure routes.
2. Open **PusyaVPN** from the Start menu. On the access key screen, select **Paste → Connect**.
3. Wait for **VPN connected**. Select **Disconnect** to end the connection.

Closing the window hides it in the system tray. To exit completely, right-click the PusyaVPN icon near the clock and select **Quit**. Check the hidden icons if you don't see it.

<a id="android"></a>
## Android

This debug build is for testing and may appear as **PusyaVPN debug**. The APK supports ARM64, ARMv7 and x86_64.

1. Open the APK from Downloads. If Android asks for permission to install from this source, grant it only to the app you used to open the trusted APK. You can turn the permission off again after installation.
2. Copy your key from the bot. In PusyaVPN, select **Tap to paste your key** or the paste icon, then tap **Add key**.
3. On the home screen, choose a server and tap the connection button. Approve the Android VPN connection request.
4. Once connected, you'll see the server name and connection time. Tap the same button to disconnect.

**To replace a key**, go to **Settings → Update token** and paste the current key. If another VPN is running on your phone, disconnect it first.

<a id="linux"></a>
## Linux

The package targets Ryoku and Arch Linux x86_64. It includes the desktop client, the FPTN core and the system helper.

1. Open a terminal in the folder containing the downloaded package and install it.

   ```bash
   sudo pacman -U ./pusyavpn-1.1.1-5-x86_64.pkg.tar.zst
   ```

2. Open **PusyaVPN** from your application menu or run `pusyavpn` as your regular user.
3. Select **Paste → Connect**. Approve the polkit prompt to start the VPN core. Leave **Kill Switch** off for your first connection.
4. Wait for **VPN connected**. **Disconnect** ends the connection. Closing the window hides it in the tray. Choose **Quit** in the tray menu to exit.

On Hyprland, drag the window edge to resize it. If the window size resets, check whether the client created `~/.config/PusyaVPN/window.json`. See the [build guide](BUILD.md#linux) for Linux and experimental AppImage builds.

## Desktop controls

| Task | Steps |
| --- | --- |
| Switch servers | Disconnect, open **Servers**, choose a location or **Auto**, then reconnect. |
| Add another key | Go to **Settings → Add another key**. To switch profiles, disconnect and choose **Active key**. |
| Update your key automatically | Under **Settings → Key updates**, paste the full personal link from the bot, including everything after `#`. Select **Link page**. The updated key takes effect the next time you connect. |
| Connect at login | Enable both launch at login and **Connect on launch** in Settings. |
| Update the app | Disconnect, choose **Quit** in the tray and install the new version over the current one. On Linux, replace the filename in the install command with the new package name. |

<a id="help"></a>
## Troubleshooting

**The key won't paste or isn't recognized.** Copy just the key from **Мой ключ** in the bot. On Android the input reads the clipboard directly, so tapping it may not open the keyboard.

**Can't connect.** Check your internet connection with the VPN off, then try another server. On desktop, select **Home → Check connection**. Linux requires an unlocked Secret Service keyring to save keys and a running polkit agent to show permission prompts.

**Internet access is blocked after disconnecting.** If Kill Switch is blocking traffic, select **Restore internet**. This stops the VPN and allows direct traffic. The experimental Linux Kill Switch affects the whole computer, including split tunneling exclusions. If you can't open the Linux interface, stop the client and run `sudo /usr/lib/pusyavpn/helper release`.

**Need help?** Contact the [PusyaVPN bot](https://t.me/MyPayAmnezia_bot). Include your OS, client version, steps to reproduce the issue and the error message. Remove personal data before sharing a report.

---

[Русский](README.md) · [Build from source](BUILD.md) · [FPTN core license](ports/linux/LICENSE)
