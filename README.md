<div align="center">

# ZeroLagPad

**Turn your Android phone into a low-latency Bluetooth LE PC game controller — no Wi-Fi jitter, no cables, no telemetry.**

[![License: MIT](https://img.shields.io/badge/License-MIT-2ea44f.svg)](LICENSE)
[![Release v0.1.0](https://img.shields.io/badge/Release-v0.1.0-3c7dd2.svg)](https://github.com/irfan8509111-cloud/zerolag-pad/releases/tag/v0.1.0)
[![Android 6.0+](https://img.shields.io/badge/Mobile-Android%206.0%2B-3ddc84.svg)](https://github.com/irfan8509111-cloud/zerolag-pad/releases/tag/v0.1.0)
[![Windows 10/11](https://img.shields.io/badge/Host-Windows%2010%2F11-0078d4.svg)](https://github.com/irfan8509111-cloud/zerolag-pad/releases/tag/v0.1.0)
[![Linux x86_64](https://img.shields.io/badge/Host-Linux%20uinput-fcc624.svg)](https://github.com/irfan8509111-cloud/zerolag-pad/releases/tag/v0.1.0)

</div>

---

![ZeroLagPad Demo](docs/demo.gif)

> **Recording placeholder (`docs/demo.gif` not added yet):** Record a 10–15 second clip showing: **(1)** tapping **`START BLE`** on Android and clicking **`Pair`** in **ZeroLagPad Host**, **(2)** simultaneous dual-thumbstick aim + trigger pull while the host telemetry shows `Rate`/`Jitter` and live controller preview animation, and **(3)** real-time character/camera movement inside a PC game. Save it as [`docs/demo.gif`](docs/demo.gif) and this embed will display automatically.

---

## Quick Start & Download

Grab the latest prebuilt binaries from [**ZeroLagPad Release v0.1.0**](https://github.com/irfan8509111-cloud/zerolag-pad/releases/tag/v0.1.0) ([latest release page](https://github.com/irfan8509111-cloud/zerolag-pad/releases/latest)):
- **Android Mobile App:** `app-release.apk`
- **Windows Host:** `zerolag-host.exe`
- **Linux Host (`x86_64`):** `zerolag-host-linux-x86_64.tar.gz`

### 3-Step Setup

1. **Set up the virtual gamepad driver on your PC:**
   - **Windows 10 / 11:** Install [**ViGEmBus (`1.22.0+`)**](https://github.com/nefarius/ViGEmBus/releases) so Windows can create a virtual XInput controller, then launch `zerolag-host.exe`. *(Note: release builds are currently unsigned — Windows SmartScreen lets you click **More info → Run anyway**; Windows 11 Smart App Control blocks unsigned binaries unless turned off.)*
   - **Linux:** Extract the bundle and run the one-time `/dev/uinput` + BlueZ tuning helper:
     ```bash
     mkdir -p ~/zerolag-host
     tar -xzf ~/Downloads/zerolag-host-linux-x86_64.tar.gz -C ~/zerolag-host
     cd ~/zerolag-host
     chmod +x zerolag-host linux_tune_ble.sh
     sudo ./linux_tune_ble.sh
     sg uinput -c ./zerolag-host
     ```
     *(After logging out and back in once, you can launch `./zerolag-host` directly. Re-run `sudo ~/zerolag-host/linux_tune_ble.sh` after a reboot to re-apply the `7.5–10 ms` BlueZ BLE interval tuning.)*
2. **Install the controller on your Android phone:**
   - Install `app-release.apk` (requires Android 6.0+ with Bluetooth LE).
   - Enable Bluetooth, open **ZeroLagPad**, grant Bluetooth permissions, and tap **`START BLE`**.
3. **Pair and play:**
   - In **ZeroLagPad Host** on your PC, click **`Pair`** next to your phone (`ZeroLagPad`), launch your game, and play.


---

## Linux: One-Command Launcher (Build from Source)

If you built ZeroLagPad from this repository, create a small launcher so you can start it from any terminal without navigating to the `host/` folder.

First, build the host once:

```bash
cd ~/zerolag-pad/host
cargo build --release
```

Create the launcher:

```bash
mkdir -p ~/.local/bin

cat > ~/.local/bin/zerolag <<'EOF'
#!/usr/bin/env bash
cd "$HOME/zerolag-pad/host" || exit 1
exec ./target/release/zerolag-host "$@"
EOF

chmod +x ~/.local/bin/zerolag
```

Make sure `~/.local/bin` is on your `PATH`. For Fish shell, run:

```fish
fish_add_path ~/.local/bin
```

Now launch ZeroLagPad from any terminal with:

```bash
zerolag
```

Rebuild after updating the source with `cargo build --release`. This launcher assumes the repository is cloned to `~/zerolag-pad` and the release executable is named `zerolag-host`.


---

## Architecture

Multi-touch input flows from the Flutter UI over a zero-copy platform channel into Kotlin's coalescing BLE GATT server, across a single 16-byte BLE notification packet, and straight into the OS virtual controller backend inside the Rust desktop host:

```mermaid
flowchart LR
    Touch["Multi-Touch Screen (Flutter Listener widgets)"] --> Frame["GamepadStateBuffer (16-byte little-endian frame)"]
    Frame --> Codec["BasicMessageChannel + BinaryCodec (com.zerolag.pad/frames)"]
    Codec --> Gatt["Kotlin BleGamepadServer (onNotificationSent coalescing)"]
    Gatt -->|"BLE GATT Notify (7a500002, 16B <= 20B ATT MTU)"| Ble["Rust btleplug Central (host/src/ble.rs + 1500ms watchdog)"]
    Ble --> Decode["GamepadFrame::decode (host/src/protocol.rs)"]
    Decode --> Gui["eframe / egui Live Preview & Telemetry (host/src/gui.rs)"]
    Decode --> Win["Windows: WindowsVigemGamepad (ViGEmBus XInput)"]
    Decode --> Lin["Linux: LinuxUinputGamepad (/dev/uinput)"]
```

*(Note: ZeroLagPad connects exclusively over **Bluetooth Low Energy** using multi-touch on-screen controls — there is no Wi-Fi, USB cable, or gyroscope transport.)*

---

## Key Features

- **Single-PDU 16-byte BLE protocol ([PROTOCOL.md](PROTOCOL.md)):** Every button mask, dual analog stick (`i16`), and dual analog trigger (`u8`) fits in a fixed 16-byte little-endian frame inside the baseline 20-byte ATT payload — zero JSON overhead and zero L2CAP packet fragmentation.
- **Zero gesture-arena delay (`mobile/lib/`):** Uses raw multi-pointer `Listener` tracking instead of `GestureDetector` for simultaneous thumbstick aim, trigger sweeps (`LT`/`RT`), bumpers (`LB`/`RB`), D-Pad, `ABXY`, `L3`/`R3`, and `BACK`/`GUIDE`/`START`, with configurable deadzone, stick response curve, floating stick origin, and haptic taps.
- **Zero queue bloat + fail-safe watchdog:** Kotlin `BleGamepadServer` overwrites a single in-flight slot on `onNotificationSent` so stale frames are never queued; a `250 ms` keepalive and a `1500 ms` host watchdog automatically reset the pad to neutral on RF drops or app backgrounding.
- **OS-level BLE latency tuning:** Requests `ThroughputOptimized` BLE connection parameters on Windows 11, tunes BlueZ debugfs (`conn_min_interval = 6` / `7.5 ms`, `conn_max_interval = 8` / `10 ms`, `conn_latency = 0`) on Linux, and connects `org.bluez.Bearer.LE1` cleanly even if your phone is already paired for Classic Bluetooth audio.
- **Standard XInput compatibility:** Exposes a virtual XInput controller via ViGEmBus on Windows (with an in-app ViGEmBus install/retry banner and statically linked VC runtime via `+crt-static`) and a standard HID-mapped `/dev/uinput` gamepad (`ZeroLagPad Virtual Gamepad`) on Linux.
- **Supported platforms:** **Android 6.0+ (API 23+)** mobile controller → **Windows 10/11** and **Linux (`x86_64`)** desktop hosts.

---

## Interface Previews

| Android Controller (`mobile/`) | Linux Host (`host/` + `uinput`) | Windows 11 Host (`host/` + `ViGEmBus`) |
| :---: | :---: | :---: |
| ![ZeroLagPad Mobile Controller UI Preview](docs/screenshots/mobile-controller.png) | ![ZeroLagPad Host Linux UI Preview](docs/screenshots/desktop-host-linux.png) | ![ZeroLagPad Host Windows UI Preview](docs/screenshots/desktop-host-windows.png) |

---

<details>
<summary><strong>Developer Guide: Project Layout, Building from Source & Protocol Verification</strong></summary>

### Repository Layout
- `mobile/` — Flutter Android app (`lib/main.dart`, `lib/protocol/gamepad_frame.dart`, `lib/ble/native_ble_bridge.dart`, `lib/widgets/*`, `test/*`) and Kotlin BLE GATT Peripheral service (`android/app/src/main/kotlin/com/zerolag/zerolag_pad/{MainActivity.kt,BleGamepadServer.kt}`).
- `host/` — Rust desktop host (`src/main.rs`, `src/protocol.rs`, `src/ble.rs`, `src/gui.rs`, `src/gamepad/{mod.rs,windows_vigem.rs,linux_uinput.rs,mock.rs}`).
- `scripts/` — `linux_tune_ble.sh` (uinput udev permissions + BlueZ interval helper) and `verify_protocol.py` (protocol test vectors).
- `.github/workflows/build.yml` — Automated CI workflow building `app-release.apk`, `zerolag-host-linux-x86_64.tar.gz`, and `zerolag-host.exe`.

### Build Desktop Host (`host/`)

**Linux:**
```bash
sudo ./scripts/linux_tune_ble.sh
cd host
cargo test
cargo run --release
# Headless CLI mode (auto-connect without GUI):
cargo run --release -- --cli --auto
```

**Windows (MSVC static CRT configured in `host/.cargo/config.toml`):**
```powershell
cd host
cargo test
cargo run --release
# Headless CLI mode:
cargo run --release -- --cli --auto
```

*(Useful flags in `zerolag-host`: `--cli`, `--auto`, `--name <SUBSTR>`, `--show-all`, `--no-reconnect`, `--dry-run`.)*

### Build Android App (`mobile/`)

```bash
cd mobile
flutter create --org com.zerolag --project-name zerolag_pad --platforms=android .
flutter pub get
flutter test
flutter build apk --release
```

*(On Android, `flutter create` preserves `lib/`, `test/`, `AndroidManifest.xml`, `MainActivity.kt`, and `BleGamepadServer.kt`; configure `minSdk = 23` and `compileSdk = 35` in `android/app/build.gradle` or `build.gradle.kts`.)*

### Verify Binary Protocol Test Vectors

```bash
python3 scripts/verify_protocol.py
```

</details>

---

## License & Privacy

- **License ([LICENSE](LICENSE)):** MIT License — provided `"AS IS"`, without warranty.
- **Privacy ([PRIVACY.md](PRIVACY.md)):** All controller inputs stay local over peer-to-peer Bluetooth LE with zero data collection.
- **Compatibility Note:** ZeroLagPad is an independent open-source utility and is not affiliated with any hardware, OS, or game publisher. Competitive online games using kernel anti-cheat may restrict virtual controller drivers.
