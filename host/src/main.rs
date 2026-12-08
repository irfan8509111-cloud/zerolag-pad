mod ble;
mod gamepad;
mod gui;
mod protocol;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use tokio::sync::mpsc;
use tracing::{error, info};

use crate::ble::{run_ble_worker, BleWorkerConfig, ConnectionState, HostCommand, HostSnapshot};
use crate::gamepad::{create_virtual_gamepad, create_virtual_gamepad_or_fallback};
use crate::gui::ZeroLagGui;

#[derive(Debug, Parser)]
#[command(
    name = "zerolag-host",
    about = "ZeroLagPad low-latency BLE mobile-to-PC virtual XInput-compatible gamepad host"
)]
struct Args {
    /// Run headless without GUI (ideal for terminal / game launcher shortcuts).
    #[arg(long)]
    cli: bool,

    /// Automatically connect to the first matching ZeroLagPad peripheral.
    #[arg(long)]
    auto: bool,

    /// Match a specific device name substring or MAC address when using --auto.
    #[arg(long)]
    name: Option<String>,

    /// Show all BLE peripherals instead of filtering by ZeroLagPad service/name.
    #[arg(long)]
    show_all: bool,

    /// Disable automatic reconnect after unexpected BLE disconnection.
    #[arg(long)]
    no_reconnect: bool,

    /// Do not open ViGEmBus or /dev/uinput; stream packets to telemetry only.
    #[arg(long)]
    dry_run: bool,
}

fn main() {
    if let Err(err) = run() {
        let msg = format!("{err:#}");
        eprintln!("ZeroLagPad Host error: {msg}");
        #[cfg(target_os = "windows")]
        show_windows_error_box(&msg);
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();
    let (gamepad, gamepad_warning) = if args.cli {
        (create_virtual_gamepad(args.dry_run)?, None)
    } else {
        create_virtual_gamepad_or_fallback(args.dry_run)
    };
    let backend_name = gamepad.backend_name().to_string();
    info!("Initialized virtual gamepad backend: {backend_name}");
    if let Some(warn_msg) = &gamepad_warning {
        tracing::warn!("Virtual gamepad unavailable, running preview mode: {warn_msg}");
    }

    let auto_reconnect = !args.no_reconnect;
    let shared = Arc::new(Mutex::new(HostSnapshot::new(
        backend_name,
        args.show_all,
        auto_reconnect,
        gamepad_warning,
    )));
    let (cmd_tx, cmd_rx) = mpsc::channel::<HostCommand>(32);

    let repaint_slot: Arc<Mutex<Option<eframe::egui::Context>>> = Arc::new(Mutex::new(None));
    let repaint_slot_clone = repaint_slot.clone();
    let repaint_cb: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        if let Ok(guard) = repaint_slot_clone.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    });

    let ble_config = BleWorkerConfig {
        auto_connect: args.auto || args.cli,
        name_filter: args.name,
        show_all_devices: args.show_all,
        auto_reconnect,
    };

    let shared_worker = shared.clone();
    std::thread::Builder::new()
        .name("zerolag-ble-worker".to_string())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("failed to build Tokio runtime");
            rt.block_on(async move {
                if let Err(err) =
                    run_ble_worker(gamepad, shared_worker.clone(), cmd_rx, repaint_cb, ble_config)
                        .await
                {
                    error!("BLE worker terminated: {err:#}");
                    if let Ok(mut guard) = shared_worker.lock() {
                        guard.state = ConnectionState::Error(format!("{err:#}"));
                    }
                }
            });
        })?;

    if args.cli {
        run_headless_loop(&shared, &cmd_tx);
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([840.0, 520.0])
            .with_min_inner_size([680.0, 440.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ZeroLagPad Host",
        options,
        Box::new(move |cc| {
            Ok(Box::new(ZeroLagGui::new(
                cc,
                shared,
                cmd_tx,
                repaint_slot,
            )))
        }),
    )
    .map_err(|err| anyhow::anyhow!("eframe exited with error: {err}"))
}

#[cfg(target_os = "windows")]
fn show_windows_error_box(msg: &str) {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

    let title: Vec<u16> = "ZeroLagPad Host Error\0".encode_utf16().collect();
    let body: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        MessageBoxW(
            None,
            PCWSTR::from_raw(body.as_ptr()),
            PCWSTR::from_raw(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn run_headless_loop(shared: &Arc<Mutex<HostSnapshot>>, _cmd_tx: &mpsc::Sender<HostCommand>) {
    println!("ZeroLagPad headless mode active. Press Ctrl+C to exit.");
    loop {
        std::thread::sleep(Duration::from_secs(1));
        if let Ok(snap) = shared.lock() {
            println!(
                "[{:?}] rate={:.0}Hz jitter={:.1}ms dropped={} total={}",
                snap.state,
                snap.telemetry.packets_per_sec,
                snap.telemetry.jitter_ms,
                snap.telemetry.dropped_packets,
                snap.telemetry.total_packets
            );
        }
    }
}
