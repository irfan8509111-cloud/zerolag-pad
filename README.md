# ZeroLagPad

Low-latency Bluetooth LE mobile-to-PC virtual Xbox 360 controller suite for AAA games:

- **Mobile Controller (`mobile/`)**: Flutter app (**Android & iOS**) with raw multi-touch `Listener` controls (no gesture-arena delay), zero-copy `BinaryCodec` platform bridge, and native Kotlin/Swift BLE GATT Peripheral stacks using latest-state coalescing.
- **Desktop Host (`host/`)**: Rust pairing app & virtual gamepad bridge (**Windows & Linux**) using `btleplug`, `eframe`/`egui` + `--cli` mode, Windows 11 `ThroughputOptimized` BLE tuning + **ViGEmBus** (`vigem-rust`) on Windows, and direct kernel **`/dev/uinput`** Xbox 360 emulation + BlueZ tuning on Linux.

> **Download Prebuilt Binaries:** Grab `app-release.apk` (Android), `zerolag-pad-ios-unsigned.ipa` (iOS sideload), `zerolag-host-linux-x86_64.tar.gz` (Linux), and `zerolag-host.exe` (Windows) from the [**Latest Release**](https://github.com/irfan8509111-cloud/zerolag-pad/releases/latest).

---

## UI Previews

*(Rendered previews of the mobile controller and Linux/Windows desktop host interfaces.)*

### Mobile Controller (Android & iOS)
![ZeroLagPad Mobile Controller UI Preview](docs/screenshots/mobile-controller.png)

### Desktop Host — Linux (`uinput` Xbox 360)
![ZeroLagPad Host Linux UI Preview](docs/screenshots/desktop-host-linux.png)

### Desktop Host — Windows 11 (`ViGEmBus` XInput)
![ZeroLagPad Host Windows UI Preview](docs/screenshots/desktop-host-windows.png)

---

## Why It's Fast

- **16-byte binary frames over unacknowledged GATT Notify:** Fits inside the baseline 20-byte ATT payload with zero JSON overhead and zero L2CAP packet fragmentation ([PROTOCOL.md](PROTOCOL.md)).
- **No gesture disambiguation delay:** Mobile uses raw multi-pointer `Listener` tracking instead of `GestureDetector`, supporting simultaneous thumbstick aim, trigger sweeps, and ABXY thumb-rolling.
- **Zero bufferbloat:** Only the freshest 16-byte input snapshot is kept when the BLE radio stack is mid-transmit (`onNotificationSent` coalescing on Android, `peripheralManagerIsReady` coalescing on iOS).
- **Native virtual Xbox 360 hardware:** AAA games see a standard **Microsoft Xbox 360 Controller** (`0x045e:0x028e` on Linux `uinput`, XInput via ViGEmBus on Windows).

---

## Quick Start (Prebuilt Releases)

### 1. Android Phone
1. Download **`app-release.apk`** from [**Releases**](https://github.com/irfan8509111-cloud/zerolag-pad/releases/latest) and install it on your Android device.
2. Turn on Bluetooth, open **ZeroLagPad**, grant Bluetooth permissions, and tap **`START BLE`**.

### 2. iPhone / iPad (iOS)
1. Download **`zerolag-pad-ios-unsigned.ipa`** from [**Releases**](https://github.com/irfan8509111-cloud/zerolag-pad/releases/latest).
2. Because Apple requires apps to be signed with an Apple ID before installing on a physical device, sideload `zerolag-pad-ios-unsigned.ipa` onto your iPhone/iPad using [**Sideloadly**](https://sideloadly.io/) or [**AltStore**](https://altstore.io/) (works from Windows or macOS with a free Apple ID; on iOS 16+, enable *Settings → Privacy & Security → Developer Mode*).
3. Open **ZeroLagPad**, grant Bluetooth access, and tap **`START BLE`** (the app advertises as `ZeroLagPad` and automatically requests low connection latency when your laptop connects).

### 3. Linux Laptop
1. Download **`zerolag-host-linux-x86_64.tar.gz`**, extract it, and run the one-time setup helper (enables `/dev/uinput` permissions and tunes BlueZ `hci0` to 7.5–10 ms intervals):
   ```bash
   mkdir -p ~/zerolag-host
   tar -xzf ~/Downloads/zerolag-host-linux-x86_64.tar.gz -C ~/zerolag-host
   cd ~/zerolag-host
   chmod +x zerolag-host linux_tune_ble.sh
   sudo ./linux_tune_ble.sh
   ```
2. Launch `zerolag-host` (use `sg uinput -c ./zerolag-host` in the current session, or `./zerolag-host` directly after logging out and back in):
   ```bash
   sg uinput -c ./zerolag-host
   ```
3. Click **`Pair`** next to your phone in **ZeroLagPad Host** (works even if your phone is already connected for Classic Bluetooth audio via `Bearer.LE1`).

*(Tip: `/dev/uinput` permissions persist across reboots; re-run `sudo ~/zerolag-host/linux_tune_ble.sh` after a reboot to re-apply the 7.5 ms BlueZ interval tuning.)*

### 4. Windows Laptop
1. Install the [**ViGEmBus**](https://github.com/nefarius/ViGEmBus/releases) driver (`1.22.0` or newer) so Windows can create virtual Xbox 360 XInput devices.
2. Download and run **`zerolag-host.exe`**.
   - **Unsigned binary note:** Release builds are not Authenticode-signed. Windows **SmartScreen** lets you click *More info → Run anyway*; if Windows 11 **Smart App Control** is enabled, it blocks unsigned executables unless turned off in *Windows Security → App & browser control → Smart App Control settings* (or signed in CI via SignPath / Trusted Signing).
3. Tap **`START BLE`** on your phone and click **`Pair`** inside **ZeroLagPad Host**.

---

## Building from Source

### Laptop Host (`host/`)

**Linux:**
```bash
sudo ./scripts/linux_tune_ble.sh
cd host
cargo test
cargo run --release
# Headless auto-connect CLI mode:
cargo run --release -- --cli --auto
```

**Windows:**
```powershell
cd host
cargo test
cargo run --release
# Headless CLI mode:
cargo run --release -- --cli --auto
```

### Mobile App (`mobile/`)
```bash
cd mobile
flutter create --org com.zerolag --project-name zerolag_pad .
flutter pub get
flutter test
flutter build apk --release
```
*(Note: `flutter create .` preserves existing `lib/`, `test/`, `AndroidManifest.xml`, `MainActivity.kt`, `BleGamepadServer.kt`, `Info.plist`, and `AppDelegate.swift`, while generating the Gradle/Xcode runner scaffolding.)*

On **Android**, ensure `minSdk = 23` (Android 6.0+) and `compileSdk = 35` in `android/app/build.gradle` (or `build.gradle.kts`). On **iOS**, target iOS 13.0+ and test on physical hardware (the iOS Simulator does not emulate Bluetooth LE).

### Automated CI Builds
Every push to `main` or tag `v*` triggers [`.github/workflows/build.yml`](.github/workflows/build.yml) to test the protocol, build `app-release.apk`, `zerolag-pad-ios-unsigned.ipa`, `zerolag-host` (Linux), and `zerolag-host.exe` (Windows), and attach them to GitHub Actions / Releases.

### Protocol Verification
```bash
python3 scripts/verify_protocol.py
```
