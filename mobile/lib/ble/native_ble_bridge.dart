import 'dart:async';
import 'package:flutter/services.dart';

class BleStatus {
  const BleStatus({
    required this.state,
    required this.detail,
    this.mtu = 23,
    this.isAdvertising = false,
    this.isConnected = false,
  });

  final String state;
  final String detail;
  final int mtu;
  final bool isAdvertising;
  final bool isConnected;

  factory BleStatus.idle() => const BleStatus(
        state: 'idle',
        detail: 'Tap Start BLE to broadcast controller',
      );

  factory BleStatus.fromMap(Map<dynamic, dynamic> map) {
    return BleStatus(
      state: (map['state'] as String?) ?? 'idle',
      detail: (map['detail'] as String?) ?? '',
      mtu: (map['mtu'] as int?) ?? 23,
      isAdvertising: (map['advertising'] as bool?) ?? false,
      isConnected: (map['connected'] as bool?) ?? false,
    );
  }
}

class NativeBleBridge {
  static const BasicMessageChannel<ByteData?> _frameChannel =
      BasicMessageChannel<ByteData?>(
    'com.zerolag.pad/frames',
    BinaryCodec(),
  );

  static const MethodChannel _controlChannel =
      MethodChannel('com.zerolag.pad/control');

  final StreamController<BleStatus> _statusController =
      StreamController<BleStatus>.broadcast();

  BleStatus _currentStatus = BleStatus.idle();
  BleStatus get currentStatus => _currentStatus;
  Stream<BleStatus> get statusStream => _statusController.stream;

  void initialize() {
    _controlChannel.setMethodCallHandler((call) async {
      if (call.method == 'onBleStatus' && call.arguments is Map) {
        _currentStatus =
            BleStatus.fromMap(call.arguments as Map<dynamic, dynamic>);
        _statusController.add(_currentStatus);
      }
      return null;
    });
  }

  Future<bool> requestPermissions() async {
    try {
      final granted =
          await _controlChannel.invokeMethod<bool>('requestPermissions');
      return granted ?? false;
    } on MissingPluginException {
      return false;
    }
  }

  Future<void> startAdvertising() async {
    try {
      await _controlChannel.invokeMethod<void>('startAdvertising');
    } on MissingPluginException {
      _currentStatus = const BleStatus(
        state: 'error',
        detail: 'Native BLE plugin unavailable on this platform',
      );
      _statusController.add(_currentStatus);
    }
  }

  Future<void> stopAdvertising() async {
    try {
      await _controlChannel.invokeMethod<void>('stopAdvertising');
    } on MissingPluginException {
      // Ignored in widget/unit tests.
    }
  }

  /// Sends the 16-byte controller snapshot directly via BinaryCodec.
  void pushFrame(ByteData frameBytes) {
    // Fire-and-forget: native side performs latest-state coalescing.
    unawaited(_frameChannel.send(frameBytes).catchError((_) => null));
  }

  void dispose() {
    _controlChannel.setMethodCallHandler(null);
    _statusController.close();
  }
}
