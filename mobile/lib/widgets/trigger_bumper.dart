import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

class TriggerBumperCluster extends StatelessWidget {
  const TriggerBumperCluster({
    super.key,
    required this.bumperLabel,
    required this.triggerLabel,
    required this.accentColor,
    required this.enableHaptics,
    required this.onBumperChanged,
    required this.onTriggerChanged,
  });

  final String bumperLabel;
  final String triggerLabel;
  final Color accentColor;
  final bool enableHaptics;
  final ValueChanged<bool> onBumperChanged;
  final ValueChanged<int> onTriggerChanged;

  @override
  Widget build(BuildContext context) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        _RawBumperButton(
          label: bumperLabel,
          accentColor: accentColor,
          enableHaptics: enableHaptics,
          onChanged: onBumperChanged,
        ),
        const SizedBox(height: 8),
        _AnalogTriggerPad(
          label: triggerLabel,
          accentColor: accentColor,
          enableHaptics: enableHaptics,
          onChanged: onTriggerChanged,
        ),
      ],
    );
  }
}

class _RawBumperButton extends StatefulWidget {
  const _RawBumperButton({
    required this.label,
    required this.accentColor,
    required this.enableHaptics,
    required this.onChanged,
  });

  final String label;
  final Color accentColor;
  final bool enableHaptics;
  final ValueChanged<bool> onChanged;

  @override
  State<_RawBumperButton> createState() => _RawBumperButtonState();
}

class _RawBumperButtonState extends State<_RawBumperButton> {
  final Set<int> _pointers = {};

  void _sync(bool triggerHaptic) {
    final down = _pointers.isNotEmpty;
    setState(() {});
    widget.onChanged(down);
    if (triggerHaptic && widget.enableHaptics) {
      HapticFeedback.lightImpact();
    }
  }

  @override
  Widget build(BuildContext context) {
    final active = _pointers.isNotEmpty;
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
        height: 40,
        width: double.infinity,
        alignment: Alignment.center,
        decoration: BoxDecoration(
          color: active ? widget.accentColor : const Color(0xFF1E2430),
          borderRadius: BorderRadius.circular(10),
          border: Border.all(
            color: active ? Colors.white70 : const Color(0xFF394357),
            width: 1.4,
          ),
        ),
        child: Text(
          widget.label,
          style: TextStyle(
            color: active ? Colors.black : Colors.white,
            fontWeight: FontWeight.w800,
            fontSize: 13,
            letterSpacing: 0.8,
          ),
        ),
      ),
    );
  }
}

class _AnalogTriggerPad extends StatefulWidget {
  const _AnalogTriggerPad({
    required this.label,
    required this.accentColor,
    required this.enableHaptics,
    required this.onChanged,
  });

  final String label;
  final Color accentColor;
  final bool enableHaptics;
  final ValueChanged<int> onChanged;

  @override
  State<_AnalogTriggerPad> createState() => _AnalogTriggerPadState();
}

class _AnalogTriggerPadState extends State<_AnalogTriggerPad> {
  int? _pointer;
  int _value = 0;

  void _update(Offset pos, double height, {bool isDown = false}) {
    // Top 28% snaps to full pull (255) for instant shooter response; sliding down modulates 255 -> 0.
    final clampedY = pos.dy.clamp(0.0, height);
    final frac = (1.0 - (clampedY / height)).clamp(0.0, 1.0);
    final scaled = frac >= 0.72 ? 1.0 : (frac / 0.72);
    final next = (scaled * 255.0).round().clamp(0, 255);
    if (isDown && widget.enableHaptics) {
      HapticFeedback.selectionClick();
    }
    if (next != _value) {
      setState(() => _value = next);
      widget.onChanged(next);
    }
  }

  void _release(int pointer) {
    if (pointer != _pointer) return;
    _pointer = null;
    if (_value != 0) {
      setState(() => _value = 0);
      widget.onChanged(0);
    }
  }

  @override
  Widget build(BuildContext context) {
    const height = 64.0;
    final fillFrac = _value / 255.0;
    return Listener(
      behavior: HitTestBehavior.opaque,
      onPointerDown: (e) {
        if (_pointer != null) return;
        _pointer = e.pointer;
        _update(e.localPosition, height, isDown: true);
      },
      onPointerMove: (e) {
        if (e.pointer == _pointer) _update(e.localPosition, height);
      },
      onPointerUp: (e) => _release(e.pointer),
      onPointerCancel: (e) => _release(e.pointer),
      child: Container(
        height: height,
        width: double.infinity,
        clipBehavior: Clip.antiAlias,
        decoration: BoxDecoration(
          color: const Color(0xFF161A23),
          borderRadius: BorderRadius.circular(12),
          border: Border.all(
            color: _value > 0 ? widget.accentColor : const Color(0xFF333C4F),
            width: 1.5,
          ),
        ),
        child: Stack(
          alignment: Alignment.bottomCenter,
          children: [
            FractionallySizedBox(
              heightFactor: fillFrac,
              widthFactor: 1.0,
              child: Container(
                color: widget.accentColor.withOpacity(0.75),
              ),
            ),
            Center(
              child: Text(
                '${widget.label} ${_value > 0 ? '${(fillFrac * 100).round()}%' : ''}',
                style: TextStyle(
                  color: fillFrac > 0.55 ? Colors.black : Colors.white,
                  fontWeight: FontWeight.w800,
                  fontSize: 13,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
