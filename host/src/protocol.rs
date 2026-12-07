use std::time::Instant;
use thiserror::Error;
use uuid::Uuid;

pub const SERVICE_UUID: Uuid = Uuid::from_u128(0x7a500001_b5a3_4f9e_9c12_6e8a4c2d0001);
pub const INPUT_CHAR_UUID: Uuid = Uuid::from_u128(0x7a500002_b5a3_4f9e_9c12_6e8a4c2d0001);
pub const CONTROL_CHAR_UUID: Uuid = Uuid::from_u128(0x7a500003_b5a3_4f9e_9c12_6e8a4c2d0001);

pub const PROTOCOL_VERSION: u8 = 0x01;
pub const FLAG_KEEPALIVE: u8 = 0x10;
pub const FLAG_NEUTRAL_RESET: u8 = 0x20;
pub const FRAME_SIZE: usize = 16;

pub mod buttons {
    pub const DPAD_UP: u16 = 0x0001;
    pub const DPAD_DOWN: u16 = 0x0002;
    pub const DPAD_LEFT: u16 = 0x0004;
    pub const DPAD_RIGHT: u16 = 0x0008;
    pub const START: u16 = 0x0010;
    pub const BACK: u16 = 0x0020;
    pub const LTHUMB: u16 = 0x0040;
    pub const RTHUMB: u16 = 0x0080;
    pub const LB: u16 = 0x0100;
    pub const RB: u16 = 0x0200;
    pub const GUIDE: u16 = 0x0400;
    pub const A: u16 = 0x1000;
    pub const B: u16 = 0x2000;
    pub const X: u16 = 0x4000;
    pub const Y: u16 = 0x8000;
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DecodeError {
    #[error("invalid frame length: expected {FRAME_SIZE} bytes, got {0}")]
    InvalidLength(usize),
    #[error("unsupported protocol version: {0}")]
    UnsupportedVersion(u8),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GamepadFrame {
    pub version_flags: u8,
    pub seq: u8,
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub left_x: i16,
    pub left_y: i16,
    pub right_x: i16,
    pub right_y: i16,
    pub client_ts_ms: u16,
}

impl GamepadFrame {
    pub const fn neutral() -> Self {
        Self {
            version_flags: PROTOCOL_VERSION | FLAG_NEUTRAL_RESET,
            seq: 0,
            buttons: 0,
            left_trigger: 0,
            right_trigger: 0,
            left_x: 0,
            left_y: 0,
            right_x: 0,
            right_y: 0,
            client_ts_ms: 0,
        }
    }

    #[inline]
    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        if bytes.len() != FRAME_SIZE {
            return Err(DecodeError::InvalidLength(bytes.len()));
        }
        let version_flags = bytes[0];
        let version = version_flags & 0x0F;
        if version != PROTOCOL_VERSION {
            return Err(DecodeError::UnsupportedVersion(version));
        }

        Ok(Self {
            version_flags,
            seq: bytes[1],
            buttons: u16::from_le_bytes([bytes[2], bytes[3]]),
            left_trigger: bytes[4],
            right_trigger: bytes[5],
            left_x: i16::from_le_bytes([bytes[6], bytes[7]]),
            left_y: i16::from_le_bytes([bytes[8], bytes[9]]),
            right_x: i16::from_le_bytes([bytes[10], bytes[11]]),
            right_y: i16::from_le_bytes([bytes[12], bytes[13]]),
            client_ts_ms: u16::from_le_bytes([bytes[14], bytes[15]]),
        })
    }

    #[inline]
    pub fn encode(&self) -> [u8; FRAME_SIZE] {
        let mut out = [0u8; FRAME_SIZE];
        out[0] = self.version_flags;
        out[1] = self.seq;
        out[2..4].copy_from_slice(&self.buttons.to_le_bytes());
        out[4] = self.left_trigger;
        out[5] = self.right_trigger;
        out[6..8].copy_from_slice(&self.left_x.to_le_bytes());
        out[8..10].copy_from_slice(&self.left_y.to_le_bytes());
        out[10..12].copy_from_slice(&self.right_x.to_le_bytes());
        out[12..14].copy_from_slice(&self.right_y.to_le_bytes());
        out[14..16].copy_from_slice(&self.client_ts_ms.to_le_bytes());
        out
    }

    #[inline]
    pub const fn is_keepalive(&self) -> bool {
        (self.version_flags & FLAG_KEEPALIVE) != 0
    }

    #[inline]
    pub const fn is_neutral_reset(&self) -> bool {
        (self.version_flags & FLAG_NEUTRAL_RESET) != 0
    }

    #[inline]
    pub const fn has_button(&self, mask: u16) -> bool {
        (self.buttons & mask) != 0
    }
}

#[derive(Debug, Clone)]
pub struct LinkTelemetry {
    pub total_packets: u64,
    pub dropped_packets: u64,
    pub packets_per_sec: f32,
    pub jitter_ms: f32,
    pub last_packet_at: Option<Instant>,
    last_seq: Option<u8>,
    last_client_ts: Option<u16>,
    last_arrival: Option<Instant>,
    window_start: Instant,
    window_packets: u32,
}

impl Default for LinkTelemetry {
    fn default() -> Self {
        Self {
            total_packets: 0,
            dropped_packets: 0,
            packets_per_sec: 0.0,
            jitter_ms: 0.0,
            last_packet_at: None,
            last_seq: None,
            last_client_ts: None,
            last_arrival: None,
            window_start: Instant::now(),
            window_packets: 0,
        }
    }
}

impl LinkTelemetry {
    pub fn record(&mut self, frame: &GamepadFrame, now: Instant) {
        self.total_packets += 1;
        self.window_packets += 1;

        if let Some(prev_seq) = self.last_seq {
            let gap = frame.seq.wrapping_sub(prev_seq);
            if gap > 1 && gap < 128 {
                self.dropped_packets += u64::from(gap - 1);
            }
        }
        self.last_seq = Some(frame.seq);

        if let (Some(prev_ts), Some(prev_arr)) = (self.last_client_ts, self.last_arrival) {
            let client_dt = frame.client_ts_ms.wrapping_sub(prev_ts) as f32;
            let host_dt = now.duration_since(prev_arr).as_secs_f32() * 1000.0;
            // Ignore long idle gaps (> 500ms) when estimating active streaming jitter.
            if client_dt > 0.0 && client_dt < 500.0 && host_dt < 500.0 {
                let delta = (host_dt - client_dt).abs();
                self.jitter_ms = if self.jitter_ms == 0.0 {
                    delta
                } else {
                    self.jitter_ms * 0.875 + delta * 0.125
                };
            }
        }

        self.last_client_ts = Some(frame.client_ts_ms);
        self.last_arrival = Some(now);
        self.last_packet_at = Some(now);

        let elapsed = now.duration_since(self.window_start).as_secs_f32();
        if elapsed >= 0.5 {
            self.packets_per_sec = self.window_packets as f32 / elapsed;
            self.window_packets = 0;
            self.window_start = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_neutral_vector() {
        let raw = [
            0x21, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00,
        ];
        let frame = GamepadFrame::decode(&raw).unwrap();
        assert_eq!(frame, GamepadFrame::neutral());
        assert!(frame.is_neutral_reset());
        assert_eq!(frame.encode(), raw);
    }

    #[test]
    fn decodes_combat_combo_vector() {
        // Matches scripts/verify_protocol.py: 012a011280ff0080ff7f004000c03412
        let raw = [
            0x01, 0x2a, 0x01, 0x12, 0x80, 0xff, 0x00, 0x80, 0xff, 0x7f, 0x00, 0x40, 0x00, 0xc0,
            0x34, 0x12,
        ];
        let frame = GamepadFrame::decode(&raw).unwrap();
        assert_eq!(frame.seq, 42);
        assert_eq!(
            frame.buttons,
            buttons::DPAD_UP | buttons::RB | buttons::A
        );
        assert_eq!(frame.left_trigger, 128);
        assert_eq!(frame.right_trigger, 255);
        assert_eq!(frame.left_x, -32768);
        assert_eq!(frame.left_y, 32767);
        assert_eq!(frame.right_x, 16384);
        assert_eq!(frame.right_y, -16384);
        assert_eq!(frame.client_ts_ms, 0x1234);
        assert_eq!(frame.encode(), raw);
    }

    #[test]
    fn uuids_match_protocol_spec() {
        assert_eq!(
            SERVICE_UUID.to_string(),
            "7a500001-b5a3-4f9e-9c12-6e8a4c2d0001"
        );
        assert_eq!(
            INPUT_CHAR_UUID.to_string(),
            "7a500002-b5a3-4f9e-9c12-6e8a4c2d0001"
        );
        assert_eq!(
            CONTROL_CHAR_UUID.to_string(),
            "7a500003-b5a3-4f9e-9c12-6e8a4c2d0001"
        );
    }

    #[test]
    fn rejects_invalid_length_and_version() {
        assert_eq!(
            GamepadFrame::decode(&[0x01; 15]),
            Err(DecodeError::InvalidLength(15))
        );
        assert_eq!(
            GamepadFrame::decode(&[0x02; 16]),
            Err(DecodeError::UnsupportedVersion(2))
        );
    }
}
