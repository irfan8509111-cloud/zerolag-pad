import 'package:flutter_test/flutter_test.dart';
import 'package:zerolag_pad/protocol/gamepad_frame.dart';

String toHex(List<int> bytes) =>
    bytes.map((b) => b.toRadixString(16).padLeft(2, '0')).join();

void main() {
  test('packs neutral reset vector matching host/Rust and Python verifier', () {
    final buf = GamepadStateBuffer();
    buf.pack(neutralReset: true, explicitSeq: 0, explicitTimestampMs: 0);
    expect(
      toHex(buf.snapshotBytes()),
      '21000000000000000000000000000000',
    );
  });

  test('packs combat combo vector matching host/Rust and Python verifier', () {
    final buf = GamepadStateBuffer();
    buf.setButton(ZeroLagButtons.dpadUp, true);
    buf.setButton(ZeroLagButtons.rb, true);
    buf.setButton(ZeroLagButtons.a, true);
    buf.setLeftTrigger(128);
    buf.setRightTrigger(255);
    buf.setLeftStick(-32768, 32767);
    buf.setRightStick(16384, -16384);
    buf.pack(explicitSeq: 42, explicitTimestampMs: 0x1234);

    expect(
      toHex(buf.snapshotBytes()),
      '012a011280ff0080ff7f004000c03412',
    );
  });

  test('normalizes floating axis values safely to int16 bounds', () {
    expect(ZeroLagProtocol.normToInt16(1.0), 32767);
    expect(ZeroLagProtocol.normToInt16(-1.0), -32768);
    expect(ZeroLagProtocol.normToInt16(0.0), 0);
    expect(ZeroLagProtocol.normToUint8(1.0), 255);
    expect(ZeroLagProtocol.normToUint8(0.0), 0);
  });
}
