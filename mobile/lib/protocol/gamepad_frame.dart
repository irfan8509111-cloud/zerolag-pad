import 'dart:typed_data';

class ZeroLagButtons {
  static const int dpadUp = 0x0001;
  static const int dpadDown = 0x0002;
  static const int dpadLeft = 0x0004;
  static const int dpadRight = 0x0008;
  static const int start = 0x0010;
  static const int back = 0x0020;
  static const int lThumb = 0x0040;
  static const int rThumb = 0x0080;
  static const int lb = 0x0100;
  static const int rb = 0x0200;
  static const int guide = 0x0400;
  static const int a = 0x1000;
  static const int b = 0x2000;
  static const int x = 0x4000;
  static const int y = 0x8000;
}

class ZeroLagProtocol {
  static const String serviceUuid = '7a500001-b5a3-4f9e-9c12-6e8a4c2d0001';
  static const String inputCharUuid = '7a500002-b5a3-4f9e-9c12-6e8a4c2d0001';
  static const String controlCharUuid = '7a500003-b5a3-4f9e-9c12-6e8a4c2d0001';

  static const int version = 0x01;
  static const int flagKeepalive = 0x10;
  static const int flagNeutralReset = 0x20;
  static const int frameSize = 16;

  /// Converts normalized [-1.0, 1.0] axis value to signed 16-bit integer.
  static int normToInt16(double value) {
    final clamped = value.clamp(-1.0, 1.0);
    if (clamped >= 0.0) {
      return (clamped * 32767.0).round().clamp(0, 32767);
    }
    return (clamped * 32768.0).round().clamp(-32768, 0);
  }

  /// Converts normalized [0.0, 1.0] trigger value to unsigned 8-bit integer.
  static int normToUint8(double value) {
    return (value.clamp(0.0, 1.0) * 255.0).round().clamp(0, 255);
  }
}

/// Mutable zero-allocation encoder for the 16-byte ZeroLagPad BLE packet.
class GamepadStateBuffer {
  GamepadStateBuffer() {
    _view = ByteData.view(_bytes.buffer);
  }

  final Uint8List _bytes = Uint8List(ZeroLagProtocol.frameSize);
  late final ByteData _view;

  int _seq = 0;
  int _buttons = 0;
  int _leftTrigger = 0;
  int _rightTrigger = 0;
  int _leftX = 0;
  int _leftY = 0;
  int _rightX = 0;
  int _rightY = 0;

  int get buttons => _buttons;
  int get leftTrigger => _leftTrigger;
  int get rightTrigger => _rightTrigger;
  int get leftX => _leftX;
  int get leftY => _leftY;
  int get rightX => _rightX;
  int get rightY => _rightY;

  void setButton(int mask, bool pressed) {
    if (pressed) {
      _buttons |= mask;
    } else {
      _buttons &= ~mask;
    }
  }

  void setButtonsMasked(int clearMask, int setMask) {
    _buttons = (_buttons & ~clearMask) | setMask;
  }

  void setLeftStick(int x, int y) {
    _leftX = x.clamp(-32768, 32767);
    _leftY = y.clamp(-32768, 32767);
  }

  void setRightStick(int x, int y) {
    _rightX = x.clamp(-32768, 32767);
    _rightY = y.clamp(-32768, 32767);
  }

  void setLeftTrigger(int value) {
    _leftTrigger = value.clamp(0, 255);
  }

  void setRightTrigger(int value) {
    _rightTrigger = value.clamp(0, 255);
  }

  void resetNeutral() {
    _buttons = 0;
    _leftTrigger = 0;
    _rightTrigger = 0;
    _leftX = 0;
    _leftY = 0;
    _rightX = 0;
    _rightY = 0;
  }

  /// Packs current state into the shared 16-byte little-endian buffer.
  ByteData pack({
    bool keepalive = false,
    bool neutralReset = false,
    int? explicitSeq,
    int? explicitTimestampMs,
  }) {
    var flags = ZeroLagProtocol.version;
    if (keepalive) flags |= ZeroLagProtocol.flagKeepalive;
    if (neutralReset) flags |= ZeroLagProtocol.flagNeutralReset;

    final seq = explicitSeq ?? _seq;
    if (explicitSeq == null) {
      _seq = (_seq + 1) & 0xFF;
    }

    final tsMs =
        (explicitTimestampMs ?? DateTime.now().millisecondsSinceEpoch) & 0xFFFF;

    _view.setUint8(0, flags);
    _view.setUint8(1, seq & 0xFF);
    _view.setUint16(2, _buttons & 0xFFFF, Endian.little);
    _view.setUint8(4, _leftTrigger & 0xFF);
    _view.setUint8(5, _rightTrigger & 0xFF);
    _view.setInt16(6, _leftX, Endian.little);
    _view.setInt16(8, _leftY, Endian.little);
    _view.setInt16(10, _rightX, Endian.little);
    _view.setInt16(12, _rightY, Endian.little);
    _view.setUint16(14, tsMs, Endian.little);

    return _view;
  }

  Uint8List snapshotBytes() => Uint8List.fromList(_bytes);
}
