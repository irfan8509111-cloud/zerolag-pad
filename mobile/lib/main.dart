import 'dart:async';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'ble/native_ble_bridge.dart';
import 'protocol/gamepad_frame.dart';
import 'widgets/dpad_cluster.dart';
import 'widgets/face_buttons.dart';
import 'widgets/thumbstick_pad.dart';
import 'widgets/trigger_bumper.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await SystemChrome.setPreferredOrientations([
    DeviceOrientation.landscapeLeft,
    DeviceOrientation.landscapeRight,
  ]);
  await SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky);
  runApp(const ZeroLagPadApp());
}

class ZeroLagPadApp extends StatelessWidget {
  const ZeroLagPadApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'ZeroLagPad',
      debugShowCheckedModeBanner: false,
      theme: ThemeData.dark(useMaterial3: true).copyWith(
        scaffoldBackgroundColor: const Color(0xFF0C0F16),
      ),
      home: const ControllerScreen(),
    );
  }
}

class ControllerScreen extends StatefulWidget {
  const ControllerScreen({super.key});

  @override
  State<ControllerScreen> createState() => _ControllerScreenState();
}

class _ControllerScreenState extends State<ControllerScreen>
    with WidgetsBindingObserver {
  final NativeBleBridge _ble = NativeBleBridge();
  final GamepadStateBuffer _state = GamepadStateBuffer();

  StreamSubscription<BleStatus>? _statusSub;
  Timer? _keepaliveTimer;
  BleStatus _status = BleStatus.idle();

  double _deadzone = 0.06;
  double _curveExponent = 1.0;
  bool _floatingOrigin = true;
  bool _enableHaptics = true;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _ble.initialize();
    _statusSub = _ble.statusStream.listen((status) {
      if (!mounted) return;
      setState(() => _status = status);
    });

    // Periodic keepalive keeps the laptop watchdog alive and heals transient RF drops.
    _keepaliveTimer = Timer.periodic(const Duration(milliseconds: 250), (_) {
      if (_status.isConnected) {
        _ble.pushFrame(_state.pack(keepalive: true));
      }
    });
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _keepaliveTimer?.cancel();
    _statusSub?.cancel();
    _sendNeutralReset();
    _ble.dispose();
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.inactive ||
        state == AppLifecycleState.paused) {
      _sendNeutralReset();
    }
  }

  void _sendCurrentState() {
    _ble.pushFrame(_state.pack());
  }

  void _sendNeutralReset() {
    _state.resetNeutral();
    _ble.pushFrame(_state.pack(neutralReset: true));
  }

  Future<void> _toggleAdvertising() async {
    if (_status.isAdvertising || _status.isConnected) {
      _sendNeutralReset();
      await _ble.stopAdvertising();
    } else {
      final granted = await _ble.requestPermissions();
      if (granted) {
        await _ble.startAdvertising();
      } else if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(
            content: Text('Bluetooth permissions are required to broadcast.'),
          ),
        );
      }
    }
  }

  void _openSettings() {
    showModalBottomSheet<void>(
      context: context,
      backgroundColor: const Color(0xFF151A24),
      builder: (ctx) {
        return StatefulBuilder(
          builder: (ctx, setSheetState) {
            return Padding(
              padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 16),
              child: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    const Text(
                      'Controller Tuning',
                      style: TextStyle(
                        fontSize: 18,
                        fontWeight: FontWeight.bold,
                      ),
                    ),
                    const SizedBox(height: 10),
                    Row(
                      children: [
                        Expanded(
                          child: Text(
                            'Deadzone: ${(_deadzone * 100).round()}%',
                          ),
                        ),
                        Expanded(
                          flex: 2,
                          child: Slider(
                            value: _deadzone,
                            min: 0.0,
                            max: 0.25,
                            onChanged: (v) {
                              setSheetState(() => _deadzone = v);
                              setState(() {});
                            },
                          ),
                        ),
                      ],
                    ),
                    Row(
                      children: [
                        Expanded(
                          child: Text(
                            'Stick Curve: ${_curveExponent.toStringAsFixed(2)}',
                          ),
                        ),
                        Expanded(
                          flex: 2,
                          child: Slider(
                            value: _curveExponent,
                            min: 0.8,
                            max: 2.0,
                            onChanged: (v) {
                              setSheetState(() => _curveExponent = v);
                              setState(() {});
                            },
                          ),
                        ),
                      ],
                    ),
                    SwitchListTile(
                      title: const Text('Floating Stick Origin'),
                      subtitle: const Text(
                        'Touch anywhere inside pad to set stick center',
                      ),
                      value: _floatingOrigin,
                      onChanged: (v) {
                        setSheetState(() => _floatingOrigin = v);
                        setState(() {});
                      },
                    ),
                    SwitchListTile(
                      title: const Text('Haptic Button Taps'),
                      value: _enableHaptics,
                      onChanged: (v) {
                        setSheetState(() => _enableHaptics = v);
                        setState(() {});
                      },
                    ),
                  ],
                ),
              ),
            );
          },
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final activeLink = _status.isConnected || _status.isAdvertising;
    return Scaffold(
      body: SafeArea(
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
          child: Column(
            children: [
              // Top HUD bar: BLE controls + Back / Guide / Start + Tuning
              Row(
                children: [
                  _BlePowerPill(
                    status: _status,
                    activeLink: activeLink,
                    onTap: _toggleAdvertising,
                  ),
                  const Spacer(),
                  _RawPillButton(
                    label: 'BACK',
                    enableHaptics: _enableHaptics,
                    onChanged: (down) {
                      _state.setButton(ZeroLagButtons.back, down);
                      _sendCurrentState();
                    },
                  ),
                  const SizedBox(width: 8),
                  _RawPillButton(
                    label: 'GUIDE',
                    accentColor: const Color(0xFF46D26E),
                    enableHaptics: _enableHaptics,
                    onChanged: (down) {
                      _state.setButton(ZeroLagButtons.guide, down);
                      _sendCurrentState();
                    },
                  ),
                  const SizedBox(width: 8),
                  _RawPillButton(
                    label: 'START',
                    enableHaptics: _enableHaptics,
                    onChanged: (down) {
                      _state.setButton(ZeroLagButtons.start, down);
                      _sendCurrentState();
                    },
                  ),
                  const Spacer(),
                  IconButton(
                    icon: const Icon(Icons.tune_rounded),
                    tooltip: 'Controller Tuning',
                    onPressed: _openSettings,
                  ),
                ],
              ),
              const SizedBox(height: 4),
              // Main Ergonomic Dual-Thumb Layout
              Expanded(
                child: Row(
                  children: [
                    // Left Side: LB/LT + Left Stick + D-Pad + L3
                    Expanded(
                      flex: 5,
                      child: Column(
                        children: [
                          Row(
                            children: [
                              SizedBox(
                                width: 112,
                                child: TriggerBumperCluster(
                                  bumperLabel: 'LB',
                                  triggerLabel: 'LT',
                                  accentColor: const Color(0xFF4CC9F0),
                                  enableHaptics: _enableHaptics,
                                  onBumperChanged: (down) {
                                    _state.setButton(ZeroLagButtons.lb, down);
                                    _sendCurrentState();
                                  },
                                  onTriggerChanged: (val) {
                                    _state.setLeftTrigger(val);
                                    _sendCurrentState();
                                  },
                                ),
                              ),
                              const SizedBox(width: 10),
                              Expanded(
                                child: SizedBox(
                                  height: 112,
                                  child: Align(
                                    alignment: Alignment.bottomLeft,
                                    child: _RawPillButton(
                                      label: 'L3',
                                      enableHaptics: _enableHaptics,
                                      onChanged: (down) {
                                        _state.setButton(
                                          ZeroLagButtons.lThumb,
                                          down,
                                        );
                                        _sendCurrentState();
                                      },
                                    ),
                                  ),
                                ),
                              ),
                            ],
                          ),
                          Expanded(
                            child: Row(
                              children: [
                                Expanded(
                                  flex: 6,
                                  child: ThumbstickPad(
                                    label: 'L',
                                    accentColor: const Color(0xFF4CC9F0),
                                    deadzone: _deadzone,
                                    curveExponent: _curveExponent,
                                    floatingOrigin: _floatingOrigin,
                                    onChanged: (x, y) {
                                      _state.setLeftStick(x, y);
                                      _sendCurrentState();
                                    },
                                  ),
                                ),
                                Expanded(
                                  flex: 5,
                                  child: DpadCluster(
                                    enableHaptics: _enableHaptics,
                                    onMaskChanged: (dpadMask) {
                                      const clearMask =
                                          ZeroLagButtons.dpadUp |
                                              ZeroLagButtons.dpadDown |
                                              ZeroLagButtons.dpadLeft |
                                              ZeroLagButtons.dpadRight;
                                      _state.setButtonsMasked(
                                        clearMask,
                                        dpadMask,
                                      );
                                      _sendCurrentState();
                                    },
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(width: 8),
                    // Right Side: RB/RT + Right Stick + ABXY + R3
                    Expanded(
                      flex: 5,
                      child: Column(
                        children: [
                          Row(
                            children: [
                              Expanded(
                                child: SizedBox(
                                  height: 112,
                                  child: Align(
                                    alignment: Alignment.bottomRight,
                                    child: _RawPillButton(
                                      label: 'R3',
                                      enableHaptics: _enableHaptics,
                                      onChanged: (down) {
                                        _state.setButton(
                                          ZeroLagButtons.rThumb,
                                          down,
                                        );
                                        _sendCurrentState();
                                      },
                                    ),
                                  ),
                                ),
                              ),
                              const SizedBox(width: 10),
                              SizedBox(
                                width: 112,
                                child: TriggerBumperCluster(
                                  bumperLabel: 'RB',
                                  triggerLabel: 'RT',
                                  accentColor: const Color(0xFF46D26E),
                                  enableHaptics: _enableHaptics,
                                  onBumperChanged: (down) {
                                    _state.setButton(ZeroLagButtons.rb, down);
                                    _sendCurrentState();
                                  },
                                  onTriggerChanged: (val) {
                                    _state.setRightTrigger(val);
                                    _sendCurrentState();
                                  },
                                ),
                              ),
                            ],
                          ),
                          Expanded(
                            child: Row(
                              children: [
                                Expanded(
                                  flex: 5,
                                  child: ThumbstickPad(
                                    label: 'R',
                                    accentColor: const Color(0xFF46D26E),
                                    deadzone: _deadzone,
                                    curveExponent: _curveExponent,
                                    floatingOrigin: _floatingOrigin,
                                    onChanged: (x, y) {
                                      _state.setRightStick(x, y);
                                      _sendCurrentState();
                                    },
                                  ),
                                ),
                                Expanded(
                                  flex: 6,
                                  child: FaceButtonDiamond(
                                    enableHaptics: _enableHaptics,
                                    onMaskChanged: (faceMask) {
                                      const clearMask = ZeroLagButtons.a |
                                          ZeroLagButtons.b |
                                          ZeroLagButtons.x |
                                          ZeroLagButtons.y;
                                      _state.setButtonsMasked(
                                        clearMask,
                                        faceMask,
                                      );
                                      _sendCurrentState();
                                    },
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _BlePowerPill extends StatelessWidget {
  const _BlePowerPill({
    required this.status,
    required this.activeLink,
    required this.onTap,
  });

  final BleStatus status;
  final bool activeLink;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final Color color;
    final String label;
    if (status.isConnected) {
      color = const Color(0xFF26AA64);
      label = 'PAIRED · MTU ${status.mtu}';
    } else if (status.isAdvertising) {
      color = const Color(0xFF3C7DD2);
      label = 'BROADCASTING BLE';
    } else {
      color = const Color(0xFF262D3D);
      label = 'START BLE';
    }

    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(18),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 7),
        decoration: BoxDecoration(
          color: color,
          borderRadius: BorderRadius.circular(18),
          border: Border.all(
            color: activeLink ? Colors.white60 : const Color(0xFF46526A),
          ),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(
              status.isConnected
                  ? Icons.bluetooth_connected_rounded
                  : Icons.bluetooth_searching_rounded,
              size: 16,
            ),
            const SizedBox(width: 6),
            Text(
              label,
              style: const TextStyle(
                fontWeight: FontWeight.w800,
                fontSize: 12,
                letterSpacing: 0.4,
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _RawPillButton extends StatefulWidget {
  const _RawPillButton({
    required this.label,
    required this.enableHaptics,
    required this.onChanged,
    this.accentColor = const Color(0xFF4CC9F0),
  });

  final String label;
  final bool enableHaptics;
  final ValueChanged<bool> onChanged;
  final Color accentColor;

  @override
  State<_RawPillButton> createState() => _RawPillButtonState();
}

class _RawPillButtonState extends State<_RawPillButton> {
  final Set<int> _pointers = {};

  void _sync(bool haptic) {
    final down = _pointers.isNotEmpty;
    setState(() {});
    widget.onChanged(down);
    if (haptic && widget.enableHaptics) {
      HapticFeedback.selectionClick();
    }
  }

  @override
  Widget build(BuildContext context) {
    final down = _pointers.isNotEmpty;
    return Listener(
      behavior: HitTestBehavior.opaque,
      onPointerDown: (e) {
        final wasEmpty = _pointers.isEmpty;
        _pointers.add(e.pointer);
        if (wasEmpty) _sync(true);
      },
      onPointerUp: (e) {
        if (_pointers.remove(e.pointer) && _pointers.isEmpty) _sync(false);
      },
      onPointerCancel: (e) {
        if (_pointers.remove(e.pointer) && _pointers.isEmpty) _sync(false);
      },
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 7),
        decoration: BoxDecoration(
          color: down ? widget.accentColor : const Color(0xFF1C222E),
          borderRadius: BorderRadius.circular(14),
          border: Border.all(
            color: down ? Colors.white : const Color(0xFF394357),
          ),
        ),
        child: Text(
          widget.label,
          style: TextStyle(
            color: down ? Colors.black : Colors.white,
            fontWeight: FontWeight.w800,
            fontSize: 11,
            letterSpacing: 0.6,
          ),
        ),
      ),
    );
  }
}
