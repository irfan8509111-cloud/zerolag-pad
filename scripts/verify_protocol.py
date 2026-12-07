#!/usr/bin/env python3
"""Cross-verifies the 16-byte ZeroLagPad BLE binary protocol test vectors."""

import struct

PACKET_FMT = "<BBHBBhhhhH"
PACKET_SIZE = 16

BTN_DPAD_UP = 0x0001
BTN_DPAD_DOWN = 0x0002
BTN_DPAD_LEFT = 0x0004
BTN_DPAD_RIGHT = 0x0008
BTN_START = 0x0010
BTN_BACK = 0x0020
BTN_LTHUMB = 0x0040
BTN_RTHUMB = 0x0080
BTN_LB = 0x0100
BTN_RB = 0x0200
BTN_GUIDE = 0x0400
BTN_A = 0x1000
BTN_B = 0x2000
BTN_X = 0x4000
BTN_Y = 0x8000


def encode_frame(
    version_flags: int,
    seq: int,
    buttons: int,
    left_trigger: int,
    right_trigger: int,
    left_x: int,
    left_y: int,
    right_x: int,
    right_y: int,
    client_ts_ms: int,
) -> bytes:
    return struct.pack(
        PACKET_FMT,
        version_flags & 0xFF,
        seq & 0xFF,
        buttons & 0xFFFF,
        left_trigger & 0xFF,
        right_trigger & 0xFF,
        left_x,
        left_y,
        right_x,
        right_y,
        client_ts_ms & 0xFFFF,
    )


def decode_frame(raw: bytes) -> dict:
    assert len(raw) == PACKET_SIZE, f"expected {PACKET_SIZE} bytes, got {len(raw)}"
    vf, seq, btns, lt, rt, lx, ly, rx, ry, ts = struct.unpack(PACKET_FMT, raw)
    return {
        "version_flags": vf,
        "seq": seq,
        "buttons": btns,
        "left_trigger": lt,
        "right_trigger": rt,
        "left_x": lx,
        "left_y": ly,
        "right_x": rx,
        "right_y": ry,
        "client_ts_ms": ts,
    }


def main() -> None:
    assert struct.calcsize(PACKET_FMT) == PACKET_SIZE

    # Vector 1: Neutral frame
    neutral = encode_frame(0x21, 0, 0, 0, 0, 0, 0, 0, 0, 0)
    assert neutral == bytes.fromhex("21000000000000000000000000000000")
    assert decode_frame(neutral)["buttons"] == 0

    # Vector 2: Full combat combo (A + RB + DPAD_UP, RT=255, LT=128, LX=-32768, LY=32767, RX=16384, RY=-16384)
    buttons = BTN_DPAD_UP | BTN_RB | BTN_A  # 0x0001 | 0x0200 | 0x1000 = 0x1201
    combo = encode_frame(0x01, 42, buttons, 128, 255, -32768, 32767, 16384, -16384, 0x1234)
    expected_hex = "012a011280ff0080ff7f004000c03412"
    assert combo.hex() == expected_hex, f"{combo.hex()} != {expected_hex}"
    decoded = decode_frame(combo)
    assert decoded["seq"] == 42
    assert decoded["buttons"] == 0x1201
    assert decoded["left_trigger"] == 128
    assert decoded["right_trigger"] == 255
    assert decoded["left_x"] == -32768
    assert decoded["left_y"] == 32767
    assert decoded["right_x"] == 16384
    assert decoded["right_y"] == -16384
    assert decoded["client_ts_ms"] == 0x1234

    print("PASS: All 16-byte ZeroLagPad protocol vectors verified.")
    print(f"  Neutral hex: {neutral.hex()}")
    print(f"  Combo hex:   {combo.hex()}")


if __name__ == "__main__":
    main()
