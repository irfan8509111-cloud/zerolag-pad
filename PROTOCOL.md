# ZeroLagPad BLE Protocol (v1)

ZeroLagPad minimizes Bluetooth end-to-end input latency by keeping every controller snapshot in a **fixed 16-byte little-endian binary frame** transmitted over unacknowledged BLE GATT Notifications (`Notify`, `confirm = false`). Because 16 bytes fits inside the baseline 20-byte ATT payload (default MTU 23 − 3 ATT bytes), frames never fragment across L2CAP packets even on adapters that restrict MTU negotiation.

## GATT Service & Characteristics

| Role | UUID | Properties | Purpose |
| :--- | :--- | :--- | :--- |
| Primary Service | `7a500001-b5a3-4f9e-9c12-6e8a4c2d0001` | — | ZeroLagPad Gamepad Service (advertised by Mobile) |
| Input Stream | `7a500002-b5a3-4f9e-9c12-6e8a4c2d0001` | `NOTIFY` (+ CCCD `0x2902`) | 16-byte controller state packets pushed from Mobile -> Laptop |
| Link Control | `7a500003-b5a3-4f9e-9c12-6e8a4c2d0001` | `READ \| WRITE \| WRITE_WITHOUT_RESPONSE` | Optional ping/tuning handshake & capability info |

## 16-Byte Input Frame Layout (`GamepadFrame`)

All multi-byte integers are **little-endian**.

| Byte Offset | Size | Field | Type | Description |
| :--- | :--- | :--- | :--- | :--- |
| `0` | 1 | `version_flags` | `u8` | Bits `0..=3`: version (`0x1`). Bit `4` (`0x10`): keepalive/heartbeat. Bit `5` (`0x20`): explicit neutral reset. |
| `1` | 1 | `seq` | `u8` | Wrapping frame sequence number (`0..=255`) incremented per sent report. |
| `2..4` | 2 | `buttons` | `u16` | XInput-compatible button bitmask (see table below). |
| `4` | 1 | `left_trigger` | `u8` | Left analog trigger (`0` = released, `255` = full pull). |
| `5` | 1 | `right_trigger` | `u8` | Right analog trigger (`0` = released, `255` = full pull). |
| `6..8` | 2 | `left_x` | `i16` | Left thumbstick X (`-32768` = full left, `0` = center, `32767` = full right). |
| `8..10` | 2 | `left_y` | `i16` | Left thumbstick Y (`-32768` = full down, `0` = center, `32767` = full up — XInput convention). |
| `10..12` | 2 | `right_x` | `i16` | Right thumbstick X (`-32768` = full left, `32767` = full right). |
| `12..14` | 2 | `right_y` | `i16` | Right thumbstick Y (`-32768` = full down, `32767` = full up — XInput convention). |
| `14..16` | 2 | `client_ts_ms` | `u16` | Mobile monotonic millisecond counter `mod 65536` for jitter/inter-arrival telemetry. |

### Button Bitmask (`buttons: u16`)

Matches standard Xbox 360 / XInput `wButtons` bit positions:

| Bit | Mask | Button |
| :--- | :--- | :--- |
| `0` | `0x0001` | D-Pad Up |
| `1` | `0x0002` | D-Pad Down |
| `2` | `0x0004` | D-Pad Left |
| `3` | `0x0008` | D-Pad Right |
| `4` | `0x0010` | Start / Menu |
| `5` | `0x0020` | Back / View |
| `6` | `0x0040` | Left Thumb Click (L3) |
| `7` | `0x0080` | Right Thumb Click (R3) |
| `8` | `0x0100` | Left Bumper (LB) |
| `9` | `0x0200` | Right Bumper (RB) |
| `10` | `0x0400` | Guide / Home |
| `11` | `0x0800` | Reserved (`0`) |
| `12` | `0x1000` | A (South) |
| `13` | `0x2000` | B (East) |
| `14` | `0x4000` | X (West) |
| `15` | `0x8000` | Y (North) |

## Low-Latency Transport Rules

1. **Latest-State Coalescing (Zero Queueing):** Neither the Flutter layer nor the native BLE peripheral stack queues stale controller states. If the radio/HCI stack is busy transmitting a frame (`inFlight == true` on Android, or `updateValue(...) == false` on iOS), newer touches overwrite a single 16-byte slot and flush immediately when `onNotificationSent` / `peripheralManagerIsReady(toUpdateSubscribers:)` fires.
2. **Central Connection Interval Tuning:**
   - **Windows 11:** Host requests `BluetoothLEPreferredConnectionParameters::ThroughputOptimized`.
   - **Linux (BlueZ):** `scripts/linux_tune_ble.sh` sets `conn_min_interval = 6` (`7.5 ms`), `conn_max_interval = 8` (`10 ms`), `conn_latency = 0` via `/sys/kernel/debug/bluetooth/hci0/`.
   - **iOS:** Calls `peripheralManager.setDesiredConnectionLatency(.low, for: central)` as soon as the laptop subscribes.
3. **Neutral Fail-Safe:** Disconnecting or backgrounding emits/applies an all-zero neutral gamepad state so sticks or triggers never stay stuck in-game.
