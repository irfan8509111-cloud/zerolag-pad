# ZeroLagPad

Low-latency Bluetooth virtual Xbox 360 controller suite:
- **`mobile/`**: Flutter app (**Android & iOS**) with raw multi-touch `Listener` controls (no gesture-arena delay), zero-copy `BinaryCodec` platform bridge, and native Kotlin/Swift BLE GATT Peripheral stacks using latest-state coalescing.
- **`host/`**: Rust desktop pairing app & controller bridge (**Windows & Linux**) using `btleplug`, `eframe`/`egui` + CLI mode, Windows 11 `ThroughputOptimized` BLE tuning + **ViGEmBus** (`vigem-rust`) on Windows, and direct kernel **`/dev/uinput`** Xbox 360 emulation + BlueZ tuning on Linux.

## Why It's Fast

- **16-byte binary frames over unacknowledged GATT Notify:** Fits in a single link-layer ATT PDU (<= 20 bytes) with zero JSON/protobuf overhead.
- **No gesture disambiguation delay:** Mobile uses `Listener` with multi-pointer IDs instead of `GestureDetector`.
- **Zero bufferbloat:** Only the newest controller state is ever kept if the BLE stack is mid-transmit.
- **Native virtual Xbox 360 hardware:** AAA games see a standard **Microsoft Xbox 360 Controller** (XInput on Windows via ViGEmBus, SDL2/Proton-compatible `0x045e:0x028e` `uinput` gamepad on Linux).

---

## Laptop Host Setup (`host/`)

### 1. Linux Prerequisites
Ensure `uinput` and `dbus`/`bluez` are available, then run the setup/tuning script:

```bash
sudo ./scripts/linux_tune_ble.sh
```

What that script does:
- Loads `uinput` (`modprobe uinput`) and installs `/etc/udev/rules.d/99-zerolag-uinput.rules` so your user can open `/dev/uinput` without `sudo`.
- Tunes BlueZ BLE connection intervals on `hci0` (`conn_min_interval = 6` -> **7.5 ms**, `conn_max_interval = 8` -> **10 ms**, `conn_latency = 0`) for minimal radio latency.

Build & run on Linux:
```bash
cd host
cargo run --release
# Or headless auto-connect CLI mode:
cargo run --release -- --cli --auto
```

### 2. Windows Prerequisites
1. Install the **ViGEmBus** kernel driver (`1.22.0` or latest) so Windows can spawn virtual Xbox 360 XInput devices.
2. Pair/connect is handled directly from the app over BLE; on **Windows 11 (Build 22000+)** the host automatically requests `ThroughputOptimized` BLE connection parameters.

Build & run on Windows:
```powershell
cd host
cargo run --release
# Or headless CLI mode:
cargo run --release -- --cli --auto
```

---

## Mobile App Setup (`mobile/`)

The `mobile/` folder contains all Flutter Dart code (`lib/`), tests (`test/`), and the native BLE Peripheral implementations for **Android** (`android/`) and **iOS** (`ios/`).

### Easiest Way: Download APK + Linux/Windows Binaries from GitHub Actions

Push this repository to GitHub on branch `main` (or tag `v0.1.0`):
- Every push to `main` triggers [build.yml](.github/workflows/build.yml), which builds and uploads downloadable artifacts in your repo's **Actions** tab:
  - `zerolag-pad-android-apk` (`app-release.apk` for Android)
  - `zerolag-host-linux-x86_64` (`zerolag-host` binary + `linux_tune_ble.sh`)
  - `zerolag-host-windows-x86_64` (`zerolag-host.exe` for Windows)
- Pushing a version tag (e.g. `git tag v0.1.0 && git push origin v0.1.0`) also publishes them under **Releases**.

### Local Mobile Build

If Flutter platform build tooling files (Gradle wrapper / Xcode project boilerplate) aren't generated yet on your dev machine:
```bash
cd mobile
flutter create --org com.zerolag --project-name zerolag_pad .
flutter pub get
flutter test
flutter build apk --release
```
*(Note: `flutter create .` preserves existing `lib/`, `test/`, `AndroidManifest.xml`, `MainActivity.kt`, `BleGamepadServer.kt`, `Info.plist`, `AppDelegate.swift`, and `BleGamepadPeripheral.swift`, while generating the Gradle/Xcode runner scaffolding for your exact local Flutter SDK version.)*

On **Android**, ensure `minSdk = 23` (Android 6.0+) and `compileSdk = 35` (Android 14/15) in `android/app/build.gradle` (or `build.gradle.kts`) so `BLUETOOTH_ADVERTISE` / `BLUETOOTH_CONNECT` runtime permissions and API 33+ `notifyCharacteristicChanged` compile cleanly. On **iOS**, target iOS 13.0+ and run on a physical iPhone/iPad (the iOS Simulator does not emulate Bluetooth LE hardware).

---

## Protocol Verification

Run the included cross-language test vector verifier:
```bash
python3 scripts/verify_protocol.py
```
