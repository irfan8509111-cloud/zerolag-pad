use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use btleplug::api::{
    Central, CentralEvent, CharPropFlags, Manager as _, Peripheral as _, ScanFilter,
};
use btleplug::platform::{Adapter, Manager, Peripheral, PeripheralId};
use futures::stream::StreamExt;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use crate::gamepad::{create_virtual_gamepad, VirtualGamepad};
use crate::protocol::{GamepadFrame, LinkTelemetry, INPUT_CHAR_UUID, SERVICE_UUID};

const WATCHDOG_TIMEOUT: Duration = Duration::from_millis(1500);
const DEVICE_NAME_HINT: &str = "ZeroLagPad";

#[derive(Debug, Clone)]
pub struct DiscoveredDevice {
    pub id: PeripheralId,
    pub name: String,
    pub address: String,
    pub rssi: Option<i16>,
    pub matches_service: bool,
    pub last_seen: Instant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionState {
    Scanning,
    Connecting(String),
    Connected(String),
    Disconnected(String),
    Error(String),
}

#[derive(Debug, Clone)]
pub struct HostSnapshot {
    pub backend_name: String,
    pub state: ConnectionState,
    pub devices: Vec<DiscoveredDevice>,
    pub active_id: Option<PeripheralId>,
    pub latest_frame: GamepadFrame,
    pub telemetry: LinkTelemetry,
    pub show_all_devices: bool,
    pub auto_reconnect: bool,
    pub link_tuning_note: String,
    pub gamepad_warning: Option<String>,
}

impl HostSnapshot {
    pub fn new(
        backend_name: String,
        show_all_devices: bool,
        auto_reconnect: bool,
        gamepad_warning: Option<String>,
    ) -> Self {
        Self {
            backend_name,
            state: ConnectionState::Scanning,
            devices: Vec::new(),
            active_id: None,
            latest_frame: GamepadFrame::neutral(),
            telemetry: LinkTelemetry::default(),
            show_all_devices,
            auto_reconnect,
            link_tuning_note: default_tuning_note(),
            gamepad_warning,
        }
    }
}

fn default_tuning_note() -> String {
    #[cfg(target_os = "windows")]
    {
        "Win11 ThroughputOptimized BLE preset enabled automatically".to_string()
    }
    #[cfg(target_os = "linux")]
    {
        "Linux BlueZ: run `sudo ./scripts/linux_tune_ble.sh` for 7.5 ms interval".to_string()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        "OS default BLE interval".to_string()
    }
}

#[derive(Debug, Clone)]
pub enum HostCommand {
    Rescan,
    Connect(PeripheralId),
    Disconnect,
    SetShowAll(bool),
    SetAutoReconnect(bool),
    RetryGamepad,
    Shutdown,
}

#[derive(Debug, Clone)]
pub struct BleWorkerConfig {
    pub auto_connect: bool,
    pub name_filter: Option<String>,
    pub show_all_devices: bool,
    pub auto_reconnect: bool,
}

pub async fn run_ble_worker(
    mut gamepad: Box<dyn VirtualGamepad>,
    shared: Arc<Mutex<HostSnapshot>>,
    mut cmd_rx: mpsc::Receiver<HostCommand>,
    repaint_cb: Arc<dyn Fn() + Send + Sync>,
    config: BleWorkerConfig,
) -> Result<()> {
    let manager = Manager::new()
        .await
        .context("failed to initialize btleplug BLE manager")?;
    let adapters = manager
        .adapters()
        .await
        .context("failed to enumerate Bluetooth adapters")?;
    let adapter = adapters
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("no Bluetooth LE adapter found on this machine"))?;

    let mut events = adapter
        .events()
        .await
        .context("failed to subscribe to Bluetooth adapter events")?;

    adapter
        .start_scan(ScanFilter::default())
        .await
        .context("failed to start BLE scan")?;
    info!("BLE Central scanning started (ZeroLagPad service UUID {SERVICE_UUID})");

    let mut discovered: HashMap<PeripheralId, (Peripheral, DiscoveredDevice)> = HashMap::new();
    let mut show_all = config.show_all_devices;
    let mut auto_reconnect = config.auto_reconnect;
    let mut pending_target: Option<PeripheralId> = None;
    let mut user_disconnected = false;
    let mut auto_connect_pending = config.auto_connect;

    let mut refresh_tick = tokio::time::interval(Duration::from_millis(600));
    refresh_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        if let Some(target_id) = pending_target.clone() {
            if let Some((peripheral, dev_info)) = discovered.get(&target_id).cloned() {
                let _ = adapter.stop_scan().await;
                let res = stream_peripheral(
                    &peripheral,
                    &dev_info,
                    &mut gamepad,
                    &shared,
                    &mut cmd_rx,
                    &repaint_cb,
                    &mut auto_reconnect,
                    &mut user_disconnected,
                    &mut show_all,
                )
                .await;
                let _ = gamepad.reset_neutral();

                let mut should_reconnect = auto_reconnect && !user_disconnected;
                match res {
                    Ok(StreamOutcome::Shutdown) => {
                        let _ = adapter.stop_scan().await;
                        break;
                    }
                    Ok(StreamOutcome::Ended) => {
                        update_snapshot(&shared, &repaint_cb, |s| {
                            s.state = ConnectionState::Scanning;
                            s.active_id = None;
                            s.latest_frame = GamepadFrame::neutral();
                        });
                    }
                    Err(err) => {
                        let msg = format!("{err:#}");
                        // Don't loop auto-reconnect if initial characteristic discovery failed on a non-ZeroLagPad device.
                        if msg.contains("not found on") {
                            should_reconnect = false;
                        }
                        warn!("connection closed: {msg}");
                        update_snapshot(&shared, &repaint_cb, |s| {
                            s.state = ConnectionState::Disconnected(msg);
                            s.active_id = None;
                            s.latest_frame = GamepadFrame::neutral();
                        });
                    }
                }

                let _ = adapter.start_scan(ScanFilter::default()).await;
                if !should_reconnect {
                    pending_target = None;
                } else {
                    // Brief backoff before auto-reconnecting, honoring Shutdown/Disconnect immediately.
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_millis(800)) => {}
                        maybe_cmd = cmd_rx.recv() => {
                            match maybe_cmd {
                                Some(HostCommand::Shutdown) | None => {
                                    let _ = adapter.stop_scan().await;
                                    break;
                                }
                                Some(HostCommand::Disconnect) => {
                                    user_disconnected = true;
                                    pending_target = None;
                                }
                                Some(HostCommand::Connect(new_id)) => {
                                    user_disconnected = false;
                                    pending_target = Some(new_id);
                                }
                                _ => {}
                            }
                        }
                    }
                }
                continue;
            }
        }

        tokio::select! {
            maybe_cmd = cmd_rx.recv() => {
                match maybe_cmd {
                    Some(HostCommand::Shutdown) | None => {
                        let _ = gamepad.reset_neutral();
                        let _ = adapter.stop_scan().await;
                        break;
                    }
                    Some(HostCommand::Rescan) => {
                        discovered.clear();
                        let _ = adapter.stop_scan().await;
                        if let Err(err) = adapter.start_scan(ScanFilter::default()).await {
                            update_snapshot(&shared, &repaint_cb, |s| {
                                s.state = ConnectionState::Error(format!("Rescan failed: {err}"));
                            });
                        } else {
                            update_snapshot(&shared, &repaint_cb, |s| {
                                s.state = ConnectionState::Scanning;
                                s.devices.clear();
                            });
                        }
                    }
                    Some(HostCommand::SetShowAll(val)) => {
                        show_all = val;
                        sync_device_list(&discovered, show_all, &shared, &repaint_cb);
                    }
                    Some(HostCommand::SetAutoReconnect(val)) => {
                        auto_reconnect = val;
                        update_snapshot(&shared, &repaint_cb, |s| s.auto_reconnect = val);
                    }
                    Some(HostCommand::RetryGamepad) => {
                        retry_gamepad_backend(&mut gamepad, &shared, &repaint_cb);
                    }
                    Some(HostCommand::Disconnect) => {
                        user_disconnected = true;
                        pending_target = None;
                        let _ = gamepad.reset_neutral();
                        update_snapshot(&shared, &repaint_cb, |s| {
                            s.state = ConnectionState::Scanning;
                            s.active_id = None;
                        });
                    }
                    Some(HostCommand::Connect(id)) => {
                        user_disconnected = false;
                        pending_target = Some(id);
                    }
                }
            }
            maybe_evt = events.next() => {
                if let Some(CentralEvent::DeviceDiscovered(id) | CentralEvent::DeviceUpdated(id)) = maybe_evt {
                    if let Some(entry) = inspect_peripheral(&adapter, &id).await {
                        let auto_match = auto_connect_pending
                            && matches_auto_target(&entry.1, config.name_filter.as_deref());
                        discovered.insert(id.clone(), entry);
                        sync_device_list(&discovered, show_all, &shared, &repaint_cb);
                        if auto_match {
                            auto_connect_pending = false;
                            user_disconnected = false;
                            pending_target = Some(id);
                        }
                    }
                }
            }
            _ = refresh_tick.tick() => {
                if let Ok(peripherals) = adapter.peripherals().await {
                    for p in peripherals {
                        let id = p.id();
                        if let Some(entry) = inspect_peripheral_obj(&p).await {
                            let auto_match = auto_connect_pending
                                && matches_auto_target(&entry.1, config.name_filter.as_deref());
                            discovered.insert(id.clone(), entry);
                            if auto_match {
                                auto_connect_pending = false;
                                user_disconnected = false;
                                pending_target = Some(id);
                            }
                        }
                    }
                    sync_device_list(&discovered, show_all, &shared, &repaint_cb);
                }
            }
        }
    }

    Ok(())
}

fn matches_auto_target(dev: &DiscoveredDevice, filter: Option<&str>) -> bool {
    if let Some(substr) = filter {
        return dev.name.to_lowercase().contains(&substr.to_lowercase())
            || dev.address.eq_ignore_ascii_case(substr);
    }
    dev.matches_service
}

async fn inspect_peripheral(
    adapter: &Adapter,
    id: &PeripheralId,
) -> Option<(Peripheral, DiscoveredDevice)> {
    let p = adapter.peripheral(id).await.ok()?;
    inspect_peripheral_obj(&p).await
}

async fn inspect_peripheral_obj(p: &Peripheral) -> Option<(Peripheral, DiscoveredDevice)> {
    let props = p.properties().await.ok().flatten()?;
    let name = props
        .local_name
        .clone()
        .unwrap_or_else(|| "Unnamed BLE Device".to_string());
    let matches_service =
        props.services.contains(&SERVICE_UUID) || name.contains(DEVICE_NAME_HINT);
    let info = DiscoveredDevice {
        id: p.id(),
        name,
        address: props.address.to_string(),
        rssi: props.rssi,
        matches_service,
        last_seen: Instant::now(),
    };
    Some((p.clone(), info))
}

fn sync_device_list(
    discovered: &HashMap<PeripheralId, (Peripheral, DiscoveredDevice)>,
    show_all: bool,
    shared: &Arc<Mutex<HostSnapshot>>,
    repaint_cb: &Arc<dyn Fn() + Send + Sync>,
) {
    let mut list: Vec<DiscoveredDevice> = discovered
        .values()
        .map(|(_, info)| info.clone())
        .filter(|info| show_all || info.matches_service)
        .collect();

    list.sort_by(|a, b| {
        b.matches_service
            .cmp(&a.matches_service)
            .then_with(|| b.rssi.unwrap_or(-127).cmp(&a.rssi.unwrap_or(-127)))
            .then_with(|| a.name.cmp(&b.name))
    });

    update_snapshot(shared, repaint_cb, |s| {
        s.show_all_devices = show_all;
        s.devices = list;
    });
}

enum StreamOutcome {
    Ended,
    Shutdown,
}

#[allow(clippy::too_many_arguments)]
async fn stream_peripheral(
    peripheral: &Peripheral,
    info: &DiscoveredDevice,
    gamepad: &mut Box<dyn VirtualGamepad>,
    shared: &Arc<Mutex<HostSnapshot>>,
    cmd_rx: &mut mpsc::Receiver<HostCommand>,
    repaint_cb: &Arc<dyn Fn() + Send + Sync>,
    auto_reconnect: &mut bool,
    user_disconnected: &mut bool,
    show_all: &mut bool,
) -> Result<StreamOutcome> {
    info!("Connecting to {} ({})", info.name, info.address);
    update_snapshot(shared, repaint_cb, |s| {
        s.state = ConnectionState::Connecting(info.name.clone());
        s.active_id = Some(info.id.clone());
        s.telemetry = LinkTelemetry::default();
    });

    connect_le_bearer(peripheral, info).await?;

    let tuning_note = request_low_latency_link(&info.address).await;
    let input_char = discover_input_characteristic(peripheral, &info.name).await?;

    // Acquire notification stream BEFORE subscribing so no initial packets are dropped.
    let mut notif_stream = peripheral
        .notifications()
        .await
        .context("failed to open notification stream")?;
    peripheral
        .subscribe(&input_char)
        .await
        .context("failed to subscribe to input notifications")?;

    info!("Streaming input from {} ({})", info.name, tuning_note);
    update_snapshot(shared, repaint_cb, |s| {
        s.state = ConnectionState::Connected(info.name.clone());
        s.link_tuning_note = tuning_note.clone();
    });

    let mut watchdog = tokio::time::interval(Duration::from_millis(250));
    watchdog.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_rx = Instant::now();
    let mut watchdog_neutralized = false;

    loop {
        tokio::select! {
            maybe_notif = notif_stream.next() => {
                match maybe_notif {
                    Some(notif) => {
                        if notif.uuid != INPUT_CHAR_UUID {
                            continue;
                        }
                        match GamepadFrame::decode(&notif.value) {
                            Ok(frame) => {
                                let now = Instant::now();
                                last_rx = now;
                                watchdog_neutralized = false;

                                if let Err(err) = gamepad.apply_frame(&frame) {
                                    warn!("virtual gamepad apply_frame error: {err:#}");
                                }

                                update_snapshot(shared, repaint_cb, |s| {
                                    s.latest_frame = frame;
                                    s.telemetry.record(&frame, now);
                                });
                            }
                            Err(err) => {
                                debug!("ignored malformed frame ({} bytes): {err}", notif.value.len());
                            }
                        }
                    }
                    None => {
                        info!("BLE notification stream ended for {}", info.name);
                        break;
                    }
                }
            }
            _ = watchdog.tick() => {
                if !watchdog_neutralized && last_rx.elapsed() > WATCHDOG_TIMEOUT {
                    warn!("no packets for >1.5s from {} — neutralizing virtual controller", info.name);
                    let _ = gamepad.reset_neutral();
                    watchdog_neutralized = true;
                    update_snapshot(shared, repaint_cb, |s| {
                        s.latest_frame = GamepadFrame::neutral();
                    });
                }
            }
            maybe_cmd = cmd_rx.recv() => {
                match maybe_cmd {
                    Some(HostCommand::Disconnect) => {
                        *user_disconnected = true;
                        let _ = peripheral.unsubscribe(&input_char).await;
                        disconnect_le_bearer(peripheral, &info.address).await;
                        break;
                    }
                    Some(HostCommand::Shutdown) | None => {
                        *user_disconnected = true;
                        let _ = peripheral.unsubscribe(&input_char).await;
                        disconnect_le_bearer(peripheral, &info.address).await;
                        return Ok(StreamOutcome::Shutdown);
                    }
                    Some(HostCommand::SetAutoReconnect(val)) => {
                        *auto_reconnect = val;
                        update_snapshot(shared, repaint_cb, |s| s.auto_reconnect = val);
                    }
                    Some(HostCommand::SetShowAll(val)) => {
                        *show_all = val;
                        update_snapshot(shared, repaint_cb, |s| s.show_all_devices = val);
                    }
                    Some(HostCommand::RetryGamepad) => {
                        retry_gamepad_backend(gamepad, shared, repaint_cb);
                    }
                    Some(HostCommand::Connect(_)) | Some(HostCommand::Rescan) => {
                        // Ignore while streaming; disconnect first to switch device.
                    }
                }
            }
        }
    }

    let _ = gamepad.reset_neutral();
    disconnect_le_bearer(peripheral, &info.address).await;
    Ok(StreamOutcome::Ended)
}

async fn connect_le_bearer(peripheral: &Peripheral, info: &DiscoveredDevice) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        // Dual-mode phones (e.g. Samsung connected over Classic audio) report Device1.Connected == true
        // even when BLE Bearer.LE1 is disconnected. Explicitly connect the LE bearer via BlueZ D-Bus.
        let addr = info.address.clone();
        let le_ok = tokio::task::spawn_blocking(move || linux_dbus_connect_le(&addr))
            .await
            .unwrap_or(false);
        if le_ok {
            return Ok(());
        }
    }

    if !peripheral.is_connected().await.unwrap_or(false) {
        peripheral
            .connect()
            .await
            .with_context(|| format!("failed to connect to {}", info.name))?;
    }
    Ok(())
}

async fn disconnect_le_bearer(peripheral: &Peripheral, address: &str) {
    #[cfg(target_os = "linux")]
    {
        let addr = address.to_string();
        let le_disconnected =
            tokio::task::spawn_blocking(move || linux_dbus_disconnect_le(&addr))
                .await
                .unwrap_or(false);
        if le_disconnected {
            return;
        }
    }
    let _ = address;
    if peripheral.is_connected().await.unwrap_or(false) {
        let _ = peripheral.disconnect().await;
    }
}

async fn discover_input_characteristic(
    peripheral: &Peripheral,
    device_name: &str,
) -> Result<btleplug::api::Characteristic> {
    for attempt in 0..10 {
        if let Err(err) = peripheral.discover_services().await {
            if attempt == 9 {
                return Err(err).context("GATT service discovery failed");
            }
        } else if let Some(ch) = peripheral.characteristics().into_iter().find(|c| {
            c.uuid == INPUT_CHAR_UUID
                && (c.properties.contains(CharPropFlags::NOTIFY)
                    || c.properties.contains(CharPropFlags::INDICATE))
        }) {
            return Ok(ch);
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    Err(anyhow!(
        "ZeroLagPad input characteristic {INPUT_CHAR_UUID} not found on {device_name}"
    ))
}

#[cfg(target_os = "linux")]
fn linux_bluez_device_paths(addr: &str) -> Vec<String> {
    let dev_suffix = format!("dev_{}", addr.trim().replace(':', "_").to_uppercase());
    let mut paths = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/class/bluetooth") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("hci") && !name.contains(':') {
                paths.push(format!("/org/bluez/{name}/{dev_suffix}"));
            }
        }
    }
    if paths.is_empty() {
        paths.push(format!("/org/bluez/hci0/{dev_suffix}"));
    }
    paths
}

#[cfg(target_os = "linux")]
fn linux_dbus_connect_le(addr: &str) -> bool {
    for obj_path in linux_bluez_device_paths(addr) {
        if let Ok(out) = std::process::Command::new("gdbus")
            .args([
                "call",
                "--system",
                "--dest",
                "org.bluez",
                "--object-path",
                &obj_path,
                "--method",
                "org.bluez.Bearer.LE1.Connect",
            ])
            .output()
        {
            let err_txt = String::from_utf8_lossy(&out.stderr);
            if out.status.success() || err_txt.contains("AlreadyConnected") {
                info!("BLE bearer ready via org.bluez.Bearer.LE1 on {obj_path}");
                return true;
            }
        }

        for profile_uuid in [
            "7a500001-b5a3-4f9e-9c12-6e8a4c2d0001",
            "00001801-0000-1000-8000-00805f9b34fb",
        ] {
            if let Ok(out) = std::process::Command::new("gdbus")
                .args([
                    "call",
                    "--system",
                    "--dest",
                    "org.bluez",
                    "--object-path",
                    &obj_path,
                    "--method",
                    "org.bluez.Device1.ConnectProfile",
                    profile_uuid,
                ])
                .output()
            {
                if out.status.success() {
                    info!("Connected BLE profile {profile_uuid} via Device1.ConnectProfile on {obj_path}");
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn linux_dbus_disconnect_le(addr: &str) -> bool {
    for obj_path in linux_bluez_device_paths(addr) {
        if let Ok(out) = std::process::Command::new("gdbus")
            .args([
                "call",
                "--system",
                "--dest",
                "org.bluez",
                "--object-path",
                &obj_path,
                "--method",
                "org.bluez.Bearer.LE1.Disconnect",
            ])
            .output()
        {
            if out.status.success() {
                return true;
            }
        }
    }
    false
}

async fn request_low_latency_link(address: &str) -> String {
    #[cfg(target_os = "windows")]
    {
        let addr_str = address.to_string();
        let res = tokio::task::spawn_blocking(move || tune_windows_ble(&addr_str)).await;
        match res {
            Ok(Ok(msg)) => msg,
            Ok(Err(err)) => format!("Windows default interval (Win11 tuning skipped: {err})"),
            Err(err) => format!("Windows BLE tuning join error: {err}"),
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = address;
        "Linux BlueZ Central (run `sudo ./scripts/linux_tune_ble.sh` for 7.5 ms)".to_string()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = address;
        "Platform default BLE link interval".to_string()
    }
}

#[cfg(target_os = "windows")]
fn tune_windows_ble(addr_str: &str) -> Result<String> {
    use windows::core::Interface;
    use windows::Devices::Bluetooth::{
        BluetoothLEDevice, BluetoothLEPreferredConnectionParameters,
    };
    use windows::Foundation::{AsyncStatus, IAsyncInfo};

    let hex = addr_str.replace(':', "");
    let addr_u64 = u64::from_str_radix(&hex, 16)
        .with_context(|| format!("invalid BDAddr string '{addr_str}'"))?;

    let op = BluetoothLEDevice::FromBluetoothAddressAsync(addr_u64)
        .context("FromBluetoothAddressAsync failed")?;
    let info: IAsyncInfo = op.cast().context("IAsyncInfo cast failed")?;

    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match info.Status()? {
            AsyncStatus::Started => {
                if Instant::now() >= deadline {
                    anyhow::bail!("FromBluetoothAddressAsync timed out");
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            AsyncStatus::Completed => break,
            status => anyhow::bail!("FromBluetoothAddressAsync ended with status {:?}", status),
        }
    }

    let device = op
        .GetResults()
        .context("FromBluetoothAddressAsync.GetResults() failed")?;

    let params = BluetoothLEPreferredConnectionParameters::ThroughputOptimized()
        .context("ThroughputOptimized requires Windows 11 Build 22000+")?;
    let result = device
        .RequestPreferredConnectionParameters(&params)
        .context("RequestPreferredConnectionParameters failed")?;

    Ok(format!(
        "Windows 11 ThroughputOptimized requested (status: {:?})",
        result.Status()
    ))
}

fn retry_gamepad_backend(
    gamepad: &mut Box<dyn VirtualGamepad>,
    shared: &Arc<Mutex<HostSnapshot>>,
    repaint_cb: &Arc<dyn Fn() + Send + Sync>,
) {
    match create_virtual_gamepad(false) {
        Ok(new_pad) => {
            let backend = new_pad.backend_name().to_string();
            *gamepad = new_pad;
            info!("Activated virtual gamepad backend: {backend}");
            update_snapshot(shared, repaint_cb, |s| {
                s.backend_name = backend;
                s.gamepad_warning = None;
            });
        }
        Err(err) => {
            let msg = format!("{err:#}");
            warn!("Virtual gamepad retry failed: {msg}");
            update_snapshot(shared, repaint_cb, |s| {
                s.gamepad_warning = Some(msg);
            });
        }
    }
}

fn update_snapshot<F>(
    shared: &Arc<Mutex<HostSnapshot>>,
    repaint_cb: &Arc<dyn Fn() + Send + Sync>,
    f: F,
) where
    F: FnOnce(&mut HostSnapshot),
{
    if let Ok(mut guard) = shared.lock() {
        f(&mut guard);
    }
    repaint_cb();
}
