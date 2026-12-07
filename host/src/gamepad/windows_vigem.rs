use anyhow::{Context, Result};
use vigem_rust::{Client, Ready, TargetHandle, X360Button, X360Report, Xbox360};

use crate::gamepad::VirtualGamepad;
use crate::protocol::GamepadFrame;

pub struct WindowsVigemGamepad {
    _client: Client,
    pad: TargetHandle<Xbox360, Ready>,
}

impl WindowsVigemGamepad {
    pub fn connect() -> Result<Self> {
        let client = Client::connect().context(
            "failed to connect to ViGEmBus driver — install ViGEmBus (1.22+) and retry",
        )?;
        let pad = client
            .new_x360_target()
            .plug()
            .context("failed to plug virtual Xbox 360 controller into ViGEmBus")?
            .wait_for_ready()
            .context("virtual Xbox 360 controller did not become ready")?;

        Ok(Self {
            _client: client,
            pad,
        })
    }
}

impl VirtualGamepad for WindowsVigemGamepad {
    fn backend_name(&self) -> &'static str {
        "Windows ViGEmBus (Xbox 360 XInput)"
    }

    #[inline]
    fn apply_frame(&mut self, frame: &GamepadFrame) -> Result<()> {
        let report = X360Report {
            buttons: X360Button::from_bits_truncate(frame.buttons),
            left_trigger: frame.left_trigger,
            right_trigger: frame.right_trigger,
            thumb_lx: frame.left_x,
            thumb_ly: frame.left_y,
            thumb_rx: frame.right_x,
            thumb_ry: frame.right_y,
        };
        self.pad
            .update(&report)
            .context("failed to push X360Report to ViGEmBus")
    }
}

impl Drop for WindowsVigemGamepad {
    fn drop(&mut self) {
        let _ = self.reset_neutral();
    }
}
