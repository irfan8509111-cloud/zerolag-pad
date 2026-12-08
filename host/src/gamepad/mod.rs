use anyhow::Result;

use crate::protocol::GamepadFrame;

#[cfg(target_os = "linux")]
mod linux_uinput;
mod mock;
#[cfg(target_os = "windows")]
mod windows_vigem;

pub trait VirtualGamepad: Send {
    fn backend_name(&self) -> &'static str;
    fn apply_frame(&mut self, frame: &GamepadFrame) -> Result<()>;

    fn reset_neutral(&mut self) -> Result<()> {
        self.apply_frame(&GamepadFrame::neutral())
    }
}

pub fn create_virtual_gamepad(dry_run: bool) -> Result<Box<dyn VirtualGamepad>> {
    if dry_run {
        return Ok(Box::new(mock::MockGamepad::new()));
    }

    #[cfg(target_os = "windows")]
    {
        return Ok(Box::new(windows_vigem::WindowsVigemGamepad::connect()?));
    }

    #[cfg(target_os = "linux")]
    {
        return Ok(Box::new(linux_uinput::LinuxUinputGamepad::create()?));
    }

    #[allow(unreachable_code)]
    Ok(Box::new(mock::MockGamepad::new()))
}

pub fn create_virtual_gamepad_or_fallback(
    dry_run: bool,
) -> (Box<dyn VirtualGamepad>, Option<String>) {
    match create_virtual_gamepad(dry_run) {
        Ok(pad) => (pad, None),
        Err(err) => (
            Box::new(mock::MockGamepad::new()),
            Some(format!("{err:#}")),
        ),
    }
}
