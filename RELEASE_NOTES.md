## ZeroLagPad — Low-Latency Bluetooth Game Controller

Pair your phone over **Bluetooth Low Energy** and play AAA PC games on **Linux** and **Windows** as a virtual **Microsoft Xbox 360 Controller**.

### Downloads
- **`app-release.apk`** — Android mobile controller app (Android 6.0+, Bluetooth LE required)
- **`zerolag-pad-ios-unsigned.ipa`** — iOS / iPadOS unsigned app bundle (sideload onto iPhone/iPad via [Sideloadly](https://sideloadly.io/) or [AltStore](https://altstore.io/) with a free Apple ID)
- **`zerolag-host-linux-x86_64.tar.gz`** — Linux host binary + `linux_tune_ble.sh` setup script
- **`zerolag-host.exe`** — Windows host app (statically linked CRT; pair with [ViGEmBus 1.22+](https://github.com/nefarius/ViGEmBus/releases))

---

### UI Previews

| Mobile Controller | Linux Host (`uinput`) | Windows 11 Host (`ViGEmBus`) |
| :---: | :---: | :---: |
| ![Mobile Controller](https://raw.githubusercontent.com/irfan8509111-cloud/zerolag-pad/main/docs/screenshots/mobile-controller.png) | ![Linux Host](https://raw.githubusercontent.com/irfan8509111-cloud/zerolag-pad/main/docs/screenshots/desktop-host-linux.png) | ![Windows Host](https://raw.githubusercontent.com/irfan8509111-cloud/zerolag-pad/main/docs/screenshots/desktop-host-windows.png) |

---

### Highlights in This Release
- **16-Byte Single-PDU BLE Protocol:** Compact little-endian state frame over unacknowledged GATT Notify with latest-state coalescing on mobile and zero channel hops on the laptop input path.
- **Linux Dual-Mode BLE Support:** Connects `org.bluez.Bearer.LE1` cleanly even when your phone is already paired/connected to your laptop for Classic Bluetooth audio.
- **Resilient Windows Startup:** Opens the GUI cleanly even before ViGEmBus is installed (with an in-app **`Download ViGEmBus`** link + **`Retry Driver`** button), statically links the VC runtime (`+crt-static`), and displays native `MessageBoxW` dialogs on unexpected graphics errors.

### Quick Setup
- **Android:** Install `app-release.apk`, grant Bluetooth permissions, and tap **`START BLE`**.
- **iOS (iPhone / iPad):** Sideload `zerolag-pad-ios-unsigned.ipa` with Sideloadly or AltStore (enable *Developer Mode* on iOS 16+), allow Bluetooth access, and tap **`START BLE`**.
- **Linux:** Extract `zerolag-host-linux-x86_64.tar.gz`, run `sudo ./linux_tune_ble.sh` once, then launch `sg uinput -c ./zerolag-host` (or `./zerolag-host` after re-login).
- **Windows:** Install **ViGEmBus** (`1.22+`) and run `zerolag-host.exe` *(note: binaries are currently unsigned — Windows SmartScreen lets you choose "Run anyway", while Windows 11 Smart App Control blocks unsigned apps unless turned off)*.
