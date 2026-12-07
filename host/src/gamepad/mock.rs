use anyhow::Result;

use crate::gamepad::VirtualGamepad;
use crate::protocol::GamepadFrame;

pub struct MockGamepad {
    last_frame: GamepadFrame,
}

impl MockGamepad {
    pub fn new() -> Self {
        Self {
            last_frame: GamepadFrame::neutral(),
        }
    }
}

impl VirtualGamepad for MockGamepad {
    fn backend_name(&self) -> &'static str {
        "Dry-Run Telemetry Sink (No OS Virtual Device)"
    }

    fn apply_frame(&mut self, frame: &GamepadFrame) -> Result<()> {
        self.last_frame = *frame;
        Ok(())
    }
}
