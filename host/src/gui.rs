use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Vec2};
use tokio::sync::mpsc;

use crate::ble::{ConnectionState, HostCommand, HostSnapshot};
use crate::protocol::{buttons, GamepadFrame};

pub struct ZeroLagGui {
    shared: Arc<Mutex<HostSnapshot>>,
    cmd_tx: mpsc::Sender<HostCommand>,
    repaint_slot: Arc<Mutex<Option<egui::Context>>>,
}

impl ZeroLagGui {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        shared: Arc<Mutex<HostSnapshot>>,
        cmd_tx: mpsc::Sender<HostCommand>,
        repaint_slot: Arc<Mutex<Option<egui::Context>>>,
    ) -> Self {
        if let Ok(mut slot) = repaint_slot.lock() {
            *slot = Some(cc.egui_ctx.clone());
        }
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        Self {
            shared,
            cmd_tx,
            repaint_slot,
        }
    }

    fn send_cmd(&self, cmd: HostCommand) {
        let _ = self.cmd_tx.try_send(cmd);
    }
}

impl Drop for ZeroLagGui {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.repaint_slot.lock() {
            *slot = None;
        }
        let _ = self.cmd_tx.try_send(HostCommand::Shutdown);
    }
}

impl eframe::App for ZeroLagGui {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let snapshot = self
            .shared
            .lock()
            .map(|g| g.clone())
            .expect("host snapshot mutex poisoned");

        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading(
                    egui::RichText::new("ZeroLagPad Host")
                        .strong()
                        .color(Color32::from_rgb(120, 235, 175)),
                );
                ui.separator();
                ui.label(
                    egui::RichText::new(&snapshot.backend_name)
                        .color(Color32::from_rgb(175, 190, 210)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (badge_text, badge_color) = match &snapshot.state {
                        ConnectionState::Connected(name) => {
                            (format!("CONNECTED: {name}"), Color32::from_rgb(38, 170, 100))
                        }
                        ConnectionState::Connecting(name) => (
                            format!("CONNECTING: {name}"),
                            Color32::from_rgb(205, 150, 40),
                        ),
                        ConnectionState::Scanning => {
                            ("SCANNING BLE...".to_string(), Color32::from_rgb(60, 125, 210))
                        }
                        ConnectionState::Disconnected(reason) => (
                            format!("DISCONNECTED ({reason})"),
                            Color32::from_rgb(170, 80, 60),
                        ),
                        ConnectionState::Error(err) => {
                            (format!("ERROR: {err}"), Color32::from_rgb(190, 50, 50))
                        }
                    };
                    egui::Frame::default()
                        .fill(badge_color)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(badge_text).strong().color(Color32::WHITE));
                        });
                });
            });
            ui.add_space(4.0);
        });

        egui::SidePanel::left("pairing_panel")
            .resizable(true)
            .default_width(300.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Rescan").clicked() {
                        self.send_cmd(HostCommand::Rescan);
                    }
                    if matches!(
                        snapshot.state,
                        ConnectionState::Connected(_) | ConnectionState::Connecting(_)
                    ) && ui.button("Disconnect").clicked()
                    {
                        self.send_cmd(HostCommand::Disconnect);
                    }
                });

                let mut show_all = snapshot.show_all_devices;
                if ui
                    .checkbox(&mut show_all, "Show all BLE devices")
                    .changed()
                {
                    self.send_cmd(HostCommand::SetShowAll(show_all));
                }

                let mut auto_reconnect = snapshot.auto_reconnect;
                if ui
                    .checkbox(&mut auto_reconnect, "Auto-reconnect on drop")
                    .changed()
                {
                    self.send_cmd(HostCommand::SetAutoReconnect(auto_reconnect));
                }

                ui.separator();
                ui.label(
                    egui::RichText::new("Discovered Controllers")
                        .strong()
                        .size(14.0),
                );
                ui.add_space(4.0);

                egui::ScrollArea::vertical().show(ui, |ui| {
                    if snapshot.devices.is_empty() {
                        ui.label(
                            egui::RichText::new(
                                "Open ZeroLagPad on your phone and tap 'Start Controller'.",
                            )
                            .weak(),
                        );
                    }

                    for dev in &snapshot.devices {
                        let is_active = snapshot.active_id.as_ref() == Some(&dev.id);
                        egui::Frame::group(ui.style())
                            .fill(if is_active {
                                Color32::from_rgb(28, 52, 42)
                            } else {
                                Color32::from_rgb(30, 34, 42)
                            })
                            .corner_radius(CornerRadius::same(8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(egui::RichText::new(&dev.name).strong());
                                        let rssi_label = dev
                                            .rssi
                                            .map(|r| format!("{r} dBm"))
                                            .unwrap_or_else(|| "-- dBm".to_string());
                                        let svc_tag = if dev.matches_service {
                                            "ZeroLagPad"
                                        } else {
                                            "BLE"
                                        };
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} · {} · {}",
                                                dev.address, rssi_label, svc_tag
                                            ))
                                            .small()
                                            .weak(),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if !is_active && ui.button("Pair").clicked() {
                                                self.send_cmd(HostCommand::Connect(dev.id.clone()));
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(4.0);
                    }
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(warning) = &snapshot.gamepad_warning {
                egui::Frame::default()
                    .fill(Color32::from_rgb(72, 44, 14))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(225, 155, 50)))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!("⚠ {warning}"))
                                    .strong()
                                    .color(Color32::from_rgb(255, 220, 145)),
                            );
                            #[cfg(target_os = "windows")]
                            ui.hyperlink_to(
                                "Download ViGEmBus",
                                "https://github.com/nefarius/ViGEmBus/releases",
                            );
                            if ui.button("Retry Driver").clicked() {
                                self.send_cmd(HostCommand::RetryGamepad);
                            }
                        });
                    });
                ui.add_space(6.0);
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                metric_pill(
                    ui,
                    "Rate",
                    &format!("{:.0} Hz", snapshot.telemetry.packets_per_sec),
                    Color32::from_rgb(90, 210, 255),
                );
                metric_pill(
                    ui,
                    "Jitter",
                    &format!("{:.1} ms", snapshot.telemetry.jitter_ms),
                    Color32::from_rgb(130, 235, 160),
                );
                metric_pill(
                    ui,
                    "Dropped",
                    &format!("{}", snapshot.telemetry.dropped_packets),
                    if snapshot.telemetry.dropped_packets == 0 {
                        Color32::from_rgb(180, 200, 220)
                    } else {
                        Color32::from_rgb(255, 140, 100)
                    },
                );
                metric_pill(
                    ui,
                    "Packets",
                    &format!("{}", snapshot.telemetry.total_packets),
                    Color32::from_rgb(190, 195, 210),
                );
            });

            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(&snapshot.link_tuning_note)
                    .small()
                    .weak(),
            );
            ui.separator();

            draw_gamepad_visualizer(ui, &snapshot.latest_frame);
        });
    }
}

fn metric_pill(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
    egui::Frame::default()
        .fill(Color32::from_rgb(28, 32, 40))
        .stroke(Stroke::new(1.0, Color32::from_rgb(52, 58, 72)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(label).small().weak());
                ui.label(egui::RichText::new(value).strong().size(16.0).color(accent));
            });
        });
}

fn draw_gamepad_visualizer(ui: &mut egui::Ui, frame: &GamepadFrame) {
    let available = ui.available_size();
    let size = Vec2::new(available.x.max(460.0), available.y.clamp(280.0, 420.0));
    let (resp, painter) = ui.allocate_painter(size, egui::Sense::hover());
    let rect = resp.rect;
    let cx = rect.center().x;
    let cy = rect.center().y + 10.0;

    // Controller body shell
    let body_rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(430.0, 240.0));
    painter.rect_filled(body_rect, CornerRadius::same(32), Color32::from_rgb(24, 28, 36));
    painter.rect_stroke(
        body_rect,
        CornerRadius::same(32),
        Stroke::new(1.5, Color32::from_rgb(65, 74, 92)),
        StrokeKind::Inside,
    );

    // Triggers & Bumpers
    draw_trigger_bar(
        &painter,
        Pos2::new(cx - 150.0, cy - 138.0),
        "LT",
        frame.left_trigger,
    );
    draw_trigger_bar(
        &painter,
        Pos2::new(cx + 150.0, cy - 138.0),
        "RT",
        frame.right_trigger,
    );
    draw_shoulder_pill(
        &painter,
        Pos2::new(cx - 150.0, cy - 112.0),
        "LB",
        frame.has_button(buttons::LB),
    );
    draw_shoulder_pill(
        &painter,
        Pos2::new(cx + 150.0, cy - 112.0),
        "RB",
        frame.has_button(buttons::RB),
    );

    // Sticks
    draw_stick(
        &painter,
        Pos2::new(cx - 132.0, cy - 34.0),
        "L",
        frame.left_x,
        frame.left_y,
        frame.has_button(buttons::LTHUMB),
    );
    draw_stick(
        &painter,
        Pos2::new(cx + 68.0, cy + 44.0),
        "R",
        frame.right_x,
        frame.right_y,
        frame.has_button(buttons::RTHUMB),
    );

    // D-Pad
    let dpad_center = Pos2::new(cx - 68.0, cy + 44.0);
    draw_dpad(&painter, dpad_center, frame);

    // Menu buttons
    draw_small_btn(
        &painter,
        Pos2::new(cx - 38.0, cy - 36.0),
        "BACK",
        frame.has_button(buttons::BACK),
    );
    draw_small_btn(
        &painter,
        Pos2::new(cx, cy - 52.0),
        "GUIDE",
        frame.has_button(buttons::GUIDE),
    );
    draw_small_btn(
        &painter,
        Pos2::new(cx + 38.0, cy - 36.0),
        "START",
        frame.has_button(buttons::START),
    );

    // Face buttons (ABXY)
    let abxy_center = Pos2::new(cx + 132.0, cy - 34.0);
    draw_face_btn(
        &painter,
        abxy_center + Vec2::new(0.0, 28.0),
        "A",
        Color32::from_rgb(70, 210, 110),
        frame.has_button(buttons::A),
    );
    draw_face_btn(
        &painter,
        abxy_center + Vec2::new(28.0, 0.0),
        "B",
        Color32::from_rgb(235, 80, 85),
        frame.has_button(buttons::B),
    );
    draw_face_btn(
        &painter,
        abxy_center + Vec2::new(-28.0, 0.0),
        "X",
        Color32::from_rgb(75, 160, 245),
        frame.has_button(buttons::X),
    );
    draw_face_btn(
        &painter,
        abxy_center + Vec2::new(0.0, -28.0),
        "Y",
        Color32::from_rgb(245, 200, 70),
        frame.has_button(buttons::Y),
    );
}

fn draw_trigger_bar(painter: &egui::Painter, center: Pos2, label: &str, value: u8) {
    let rect = Rect::from_center_size(center, Vec2::new(84.0, 14.0));
    painter.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(38, 42, 52));
    let frac = f32::from(value) / 255.0;
    if frac > 0.0 {
        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width() * frac, rect.height()));
        painter.rect_filled(
            fill_rect,
            CornerRadius::same(4),
            Color32::from_rgb(90, 210, 255),
        );
    }
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        format!("{label} {value}"),
        egui::FontId::proportional(10.0),
        Color32::WHITE,
    );
}

fn draw_shoulder_pill(painter: &egui::Painter, center: Pos2, label: &str, active: bool) {
    let rect = Rect::from_center_size(center, Vec2::new(84.0, 20.0));
    let fill = if active {
        Color32::from_rgb(80, 195, 140)
    } else {
        Color32::from_rgb(42, 46, 58)
    };
    painter.rect_filled(rect, CornerRadius::same(6), fill);
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        Color32::WHITE,
    );
}

fn draw_stick(
    painter: &egui::Painter,
    center: Pos2,
    label: &str,
    x: i16,
    y: i16,
    pressed: bool,
) {
    let radius = 34.0;
    painter.circle_filled(center, radius, Color32::from_rgb(18, 21, 28));
    painter.circle_stroke(center, radius, Stroke::new(1.5, Color32::from_rgb(65, 74, 92)));

    let nx = f32::from(x) / 32767.0;
    let ny = -f32::from(y) / 32767.0;
    let knob = center + Vec2::new(nx * 20.0, ny * 20.0);
    let fill = if pressed {
        Color32::from_rgb(100, 220, 165)
    } else {
        Color32::from_rgb(70, 80, 98)
    };
    painter.circle_filled(knob, 15.0, fill);
    painter.text(
        knob,
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        Color32::WHITE,
    );
}

fn draw_dpad(painter: &egui::Painter, center: Pos2, frame: &GamepadFrame) {
    let dirs = [
        (Vec2::new(0.0, -22.0), buttons::DPAD_UP),
        (Vec2::new(0.0, 22.0), buttons::DPAD_DOWN),
        (Vec2::new(-22.0, 0.0), buttons::DPAD_LEFT),
        (Vec2::new(22.0, 0.0), buttons::DPAD_RIGHT),
    ];
    for (offset, mask) in dirs {
        let r = Rect::from_center_size(center + offset, Vec2::new(20.0, 20.0));
        let fill = if frame.has_button(mask) {
            Color32::from_rgb(95, 205, 255)
        } else {
            Color32::from_rgb(45, 50, 62)
        };
        painter.rect_filled(r, CornerRadius::same(4), fill);
    }
}

fn draw_small_btn(painter: &egui::Painter, center: Pos2, label: &str, active: bool) {
    let rect = Rect::from_center_size(center, Vec2::new(36.0, 18.0));
    let fill = if active {
        Color32::from_rgb(95, 210, 155)
    } else {
        Color32::from_rgb(45, 50, 62)
    };
    painter.rect_filled(rect, CornerRadius::same(6), fill);
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(9.0),
        Color32::WHITE,
    );
}

fn draw_face_btn(
    painter: &egui::Painter,
    center: Pos2,
    label: &str,
    accent: Color32,
    active: bool,
) {
    let fill = if active {
        accent
    } else {
        Color32::from_rgb(40, 44, 54)
    };
    painter.circle_filled(center, 14.0, fill);
    painter.circle_stroke(center, 14.0, Stroke::new(1.5, accent));
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(12.0),
        Color32::WHITE,
    );
}
