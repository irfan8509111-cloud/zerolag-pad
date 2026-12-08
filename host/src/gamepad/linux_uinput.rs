use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io;
use std::mem::{size_of, zeroed};
use std::os::fd::AsRawFd;

use anyhow::{Context, Result};

use crate::gamepad::VirtualGamepad;
use crate::protocol::{buttons, GamepadFrame};

const UINPUT_MAX_NAME_SIZE: usize = 80;

// Linux <linux/input-event-codes.h> constants
const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;
const SYN_REPORT: u16 = 0x00;
const BUS_USB: u16 = 0x03;

const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_Z: u16 = 0x02;
const ABS_RX: u16 = 0x03;
const ABS_RY: u16 = 0x04;
const ABS_RZ: u16 = 0x05;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;

// Standard Linux gamepad / XInput-compatible button codes
const BTN_A: u16 = 0x130; // BTN_SOUTH
const BTN_B: u16 = 0x131; // BTN_EAST
const BTN_X: u16 = 0x133; // BTN_NORTH
const BTN_Y: u16 = 0x134; // BTN_WEST
const BTN_TL: u16 = 0x136;
const BTN_TR: u16 = 0x137;
const BTN_SELECT: u16 = 0x13a;
const BTN_START: u16 = 0x13b;
const BTN_MODE: u16 = 0x13c;
const BTN_THUMBL: u16 = 0x13d;
const BTN_THUMBR: u16 = 0x13e;

const BUTTON_MAP: &[(u16, u16)] = &[
    (buttons::A, BTN_A),
    (buttons::B, BTN_B),
    (buttons::X, BTN_X),
    (buttons::Y, BTN_Y),
    (buttons::LB, BTN_TL),
    (buttons::RB, BTN_TR),
    (buttons::BACK, BTN_SELECT),
    (buttons::START, BTN_START),
    (buttons::GUIDE, BTN_MODE),
    (buttons::LTHUMB, BTN_THUMBL),
    (buttons::RTHUMB, BTN_THUMBR),
];

// Linux <asm-generic/ioctl.h> request encoding
const fn ioc(dir: u32, ty: u8, nr: u8, size: usize) -> u32 {
    (dir << 30) | ((size as u32) << 16) | ((ty as u32) << 8) | (nr as u32)
}
const fn io(ty: u8, nr: u8) -> u32 {
    ioc(0, ty, nr, 0)
}
const fn iow<T>(ty: u8, nr: u8) -> u32 {
    ioc(1, ty, nr, size_of::<T>())
}

const UI_DEV_CREATE: u32 = io(b'U', 1);
const UI_DEV_DESTROY: u32 = io(b'U', 2);
const UI_DEV_SETUP: u32 = iow::<UinputSetup>(b'U', 3);
const UI_ABS_SETUP: u32 = iow::<UinputAbsSetup>(b'U', 4);
const UI_SET_EVBIT: u32 = iow::<libc::c_int>(b'U', 100);
const UI_SET_KEYBIT: u32 = iow::<libc::c_int>(b'U', 101);
const UI_SET_ABSBIT: u32 = iow::<libc::c_int>(b'U', 103);

#[repr(C)]
#[derive(Copy, Clone)]
struct InputId {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct InputAbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct UinputSetup {
    id: InputId,
    name: [u8; UINPUT_MAX_NAME_SIZE],
    ff_effects_max: u32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct UinputAbsSetup {
    code: u16,
    absinfo: InputAbsInfo,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct KernelInputEvent {
    time: libc::timeval,
    type_: u16,
    code: u16,
    value: i32,
}

fn ioctl_int(fd: i32, req: u32, val: i32) -> io::Result<()> {
    let rc = unsafe { libc::ioctl(fd, req as libc::Ioctl, val as libc::c_int) };
    if rc < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn ioctl_ptr<T>(fd: i32, req: u32, ptr: *const T) -> io::Result<()> {
    let rc = unsafe { libc::ioctl(fd, req as libc::Ioctl, ptr) };
    if rc < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn ioctl_none(fd: i32, req: u32) -> io::Result<()> {
    let rc = unsafe { libc::ioctl(fd, req as libc::Ioctl) };
    if rc < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[inline]
fn invert_y_axis(y_xinput: i16) -> i32 {
    (-(i32::from(y_xinput))).clamp(-32768, 32767)
}

#[inline]
fn hat_axis(neg: bool, pos: bool) -> i32 {
    match (neg, pos) {
        (true, false) => -1,
        (false, true) => 1,
        _ => 0,
    }
}

pub struct LinuxUinputGamepad {
    file: File,
    prev: GamepadFrame,
    has_emitted: bool,
}

impl LinuxUinputGamepad {
    pub fn create() -> Result<Self> {
        let file = OpenOptions::new()
            .write(true)
            .open("/dev/uinput")
            .context("failed to open /dev/uinput — run `sudo ./scripts/linux_tune_ble.sh` first")?;
        let fd = file.as_raw_fd();

        ioctl_int(fd, UI_SET_EVBIT, i32::from(EV_SYN))?;
        ioctl_int(fd, UI_SET_EVBIT, i32::from(EV_KEY))?;
        ioctl_int(fd, UI_SET_EVBIT, i32::from(EV_ABS))?;

        for &(_, key_code) in BUTTON_MAP {
            ioctl_int(fd, UI_SET_KEYBIT, i32::from(key_code))?;
        }

        let stick_info = InputAbsInfo {
            value: 0,
            minimum: -32768,
            maximum: 32767,
            fuzz: 16,
            flat: 128,
            resolution: 0,
        };
        let trigger_info = InputAbsInfo {
            value: 0,
            minimum: 0,
            maximum: 255,
            fuzz: 0,
            flat: 0,
            resolution: 0,
        };
        let hat_info = InputAbsInfo {
            value: 0,
            minimum: -1,
            maximum: 1,
            fuzz: 0,
            flat: 0,
            resolution: 0,
        };

        let axes = [
            (ABS_X, stick_info),
            (ABS_Y, stick_info),
            (ABS_Z, trigger_info),
            (ABS_RX, stick_info),
            (ABS_RY, stick_info),
            (ABS_RZ, trigger_info),
            (ABS_HAT0X, hat_info),
            (ABS_HAT0Y, hat_info),
        ];

        for (code, absinfo) in axes {
            ioctl_int(fd, UI_SET_ABSBIT, i32::from(code))?;
            let abs_setup = UinputAbsSetup { code, absinfo };
            ioctl_ptr(fd, UI_ABS_SETUP, &abs_setup)?;
        }

        let mut name_buf = [0u8; UINPUT_MAX_NAME_SIZE];
        let dev_name = CString::new("ZeroLagPad Virtual Gamepad").expect("static device name");
        let name_bytes = dev_name.as_bytes_with_nul();
        name_buf[..name_bytes.len()].copy_from_slice(name_bytes);

        let setup = UinputSetup {
            // Standard USB gamepad descriptor IDs for out-of-the-box SDL2/Proton mapping compatibility.
            id: InputId {
                bustype: BUS_USB,
                vendor: 0x045e,
                product: 0x028e,
                version: 0x0110,
            },
            name: name_buf,
            ff_effects_max: 0,
        };

        ioctl_ptr(fd, UI_DEV_SETUP, &setup)?;
        ioctl_none(fd, UI_DEV_CREATE).context("UI_DEV_CREATE failed")?;

        Ok(Self {
            file,
            prev: GamepadFrame::neutral(),
            has_emitted: false,
        })
    }

    fn write_events(&mut self, events: &[KernelInputEvent]) -> Result<()> {
        if events.is_empty() {
            return Ok(());
        }
        let byte_len = std::mem::size_of_val(events);
        let bytes = unsafe { std::slice::from_raw_parts(events.as_ptr().cast::<u8>(), byte_len) };
        let written = unsafe {
            libc::write(
                self.file.as_raw_fd(),
                bytes.as_ptr().cast::<libc::c_void>(),
                bytes.len(),
            )
        };
        if written < 0 {
            return Err(io::Error::last_os_error()).context("write to /dev/uinput failed");
        }
        Ok(())
    }
}

impl VirtualGamepad for LinuxUinputGamepad {
    fn backend_name(&self) -> &'static str {
        "Linux Kernel uinput (XInput-compatible)"
    }

    #[inline]
    fn apply_frame(&mut self, frame: &GamepadFrame) -> Result<()> {
        let mut events = [unsafe { zeroed::<KernelInputEvent>() }; 20];
        let mut count = 0usize;

        let push = |events: &mut [KernelInputEvent; 20],
                    count: &mut usize,
                    type_: u16,
                    code: u16,
                    value: i32| {
            events[*count] = KernelInputEvent {
                time: libc::timeval {
                    tv_sec: 0,
                    tv_usec: 0,
                },
                type_,
                code,
                value,
            };
            *count += 1;
        };

        let force = !self.has_emitted;

        if force || frame.buttons != self.prev.buttons {
            for &(mask, key_code) in BUTTON_MAP {
                let now_down = (frame.buttons & mask) != 0;
                let prev_down = (self.prev.buttons & mask) != 0;
                if force || now_down != prev_down {
                    push(&mut events, &mut count, EV_KEY, key_code, i32::from(now_down));
                }
            }

            let now_hat_x = hat_axis(
                (frame.buttons & buttons::DPAD_LEFT) != 0,
                (frame.buttons & buttons::DPAD_RIGHT) != 0,
            );
            let prev_hat_x = hat_axis(
                (self.prev.buttons & buttons::DPAD_LEFT) != 0,
                (self.prev.buttons & buttons::DPAD_RIGHT) != 0,
            );
            if force || now_hat_x != prev_hat_x {
                push(&mut events, &mut count, EV_ABS, ABS_HAT0X, now_hat_x);
            }

            let now_hat_y = hat_axis(
                (frame.buttons & buttons::DPAD_UP) != 0,
                (frame.buttons & buttons::DPAD_DOWN) != 0,
            );
            let prev_hat_y = hat_axis(
                (self.prev.buttons & buttons::DPAD_UP) != 0,
                (self.prev.buttons & buttons::DPAD_DOWN) != 0,
            );
            if force || now_hat_y != prev_hat_y {
                push(&mut events, &mut count, EV_ABS, ABS_HAT0Y, now_hat_y);
            }
        }

        if force || frame.left_x != self.prev.left_x {
            push(&mut events, &mut count, EV_ABS, ABS_X, i32::from(frame.left_x));
        }
        if force || frame.left_y != self.prev.left_y {
            push(
                &mut events,
                &mut count,
                EV_ABS,
                ABS_Y,
                invert_y_axis(frame.left_y),
            );
        }
        if force || frame.right_x != self.prev.right_x {
            push(&mut events, &mut count, EV_ABS, ABS_RX, i32::from(frame.right_x));
        }
        if force || frame.right_y != self.prev.right_y {
            push(
                &mut events,
                &mut count,
                EV_ABS,
                ABS_RY,
                invert_y_axis(frame.right_y),
            );
        }
        if force || frame.left_trigger != self.prev.left_trigger {
            push(
                &mut events,
                &mut count,
                EV_ABS,
                ABS_Z,
                i32::from(frame.left_trigger),
            );
        }
        if force || frame.right_trigger != self.prev.right_trigger {
            push(
                &mut events,
                &mut count,
                EV_ABS,
                ABS_RZ,
                i32::from(frame.right_trigger),
            );
        }

        if count > 0 {
            push(&mut events, &mut count, EV_SYN, SYN_REPORT, 0);
            self.write_events(&events[..count])?;
            self.prev = *frame;
            self.has_emitted = true;
        }
        Ok(())
    }
}

impl Drop for LinuxUinputGamepad {
    fn drop(&mut self) {
        let _ = self.reset_neutral();
        let _ = ioctl_none(self.file.as_raw_fd(), UI_DEV_DESTROY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_abi_sizes_and_ioctls_match_linux_headers() {
        assert_eq!(size_of::<UinputSetup>(), 92);
        assert_eq!(size_of::<UinputAbsSetup>(), 28);
        assert_eq!(size_of::<InputAbsInfo>(), 24);
        assert_eq!(UI_DEV_CREATE, 0x5501);
        assert_eq!(UI_DEV_DESTROY, 0x5502);
        assert_eq!(UI_DEV_SETUP, 0x405c5503);
        assert_eq!(UI_ABS_SETUP, 0x401c5504);
        assert_eq!(UI_SET_EVBIT, 0x40045564);
        assert_eq!(UI_SET_KEYBIT, 0x40045565);
        assert_eq!(UI_SET_ABSBIT, 0x40045567);
    }
}
