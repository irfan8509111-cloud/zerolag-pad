import 'dart:math' as math;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import '../protocol/gamepad_frame.dart';

class DpadCluster extends StatefulWidget {
  const DpadCluster({
    super.key,
    required this.onMaskChanged,
    this.enableHaptics = true,
  });

  final ValueChanged<int> onMaskChanged;
  final bool enableHaptics;

  @override
  State<DpadCluster> createState() => _DpadClusterState();
}

class _DpadClusterState extends State<DpadCluster> {
  final Map<int, Offset> _pointers = {};
  int _mask = 0;

  void _recompute(Size size) {
    final center = Offset(size.width / 2, size.height / 2);
    final deadRadius = math.min(size.width, size.height) * 0.10;
    var nextMask = 0;

    for (final pos in _pointers.values) {
      final delta = pos - center;
      if (delta.distance < deadRadius) continue;

      final angle = math.atan2(delta.dy, delta.dx); // -pi..pi, 0 = right
      // 8-way sector classification (45 deg slices centered on 8 directions)
      final deg = angle * 180.0 / math.pi;
      if (deg >= -67.5 && deg <= 67.5) nextMask |= ZeroLagButtons.dpadRight;
      if (deg >= 112.5 || deg <= -112.5) nextMask |= ZeroLagButtons.dpadLeft;
      if (deg >= 22.5 && deg <= 157.5) nextMask |= ZeroLagButtons.dpadDown;
      if (deg <= -22.5 && deg >= -157.5) nextMask |= ZeroLagButtons.dpadUp;
    }

    if (nextMask != _mask) {
      if (widget.enableHaptics && (nextMask & ~_mask) != 0) {
        HapticFeedback.selectionClick();
      }
      setState(() => _mask = nextMask);
      widget.onMaskChanged(nextMask);
    }
  }

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final size = Size(constraints.maxWidth, constraints.maxHeight);
        return Listener(
          behavior: HitTestBehavior.opaque,
          onPointerDown: (e) {
            _pointers[e.pointer] = e.localPosition;
            _recompute(size);
          },
          onPointerMove: (e) {
            _pointers[e.pointer] = e.localPosition;
            _recompute(size);
          },
          onPointerUp: (e) {
            _pointers.remove(e.pointer);
            _recompute(size);
          },
          onPointerCancel: (e) {
            _pointers.remove(e.pointer);
            _recompute(size);
          },
          child: CustomPaint(
            size: size,
            painter: _DpadPainter(mask: _mask),
          ),
        );
      },
    );
  }
}

class _DpadPainter extends CustomPainter {
  _DpadPainter({required this.mask});
  final int mask;

  @override
  void paint(Canvas canvas, Size size) {
    final c = Offset(size.width / 2, size.height / 2);
    final armLen = math.min(size.width, size.height) * 0.28;
    final armThick = armLen * 0.85;

    final arms = [
      (Offset(0, -armLen), ZeroLagButtons.dpadUp, '▲'),
      (Offset(0, armLen), ZeroLagButtons.dpadDown, '▼'),
      (Offset(-armLen, 0), ZeroLagButtons.dpadLeft, '◀'),
      (Offset(armLen, 0), ZeroLagButtons.dpadRight, '▶'),
    ];

    for (final (offset, bit, glyph) in arms) {
      final active = (mask & bit) != 0;
      final rect = Rect.fromCenter(
        center: c + offset,
        width: armThick,
        height: armThick,
      );
      final rrect = RRect.fromRectAndRadius(rect, const Radius.circular(8));
      canvas.drawRRect(
        rrect,
        Paint()
          ..color = active ? const Color(0xFF4CC9F0) : const Color(0xFF1F2533),
      );
      canvas.drawRRect(
        rrect,
        Paint()
          ..color = active ? Colors.white : const Color(0xFF394357)
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.4,
      );

      final tp = TextPainter(
        text: TextSpan(
          text: glyph,
          style: TextStyle(
            color: active ? Colors.black : Colors.white70,
            fontSize: armThick * 0.42,
            fontWeight: FontWeight.bold,
          ),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, rect.center - Offset(tp.width / 2, tp.height / 2));
    }

    canvas.drawCircle(
      c,
      armThick * 0.34,
      Paint()..color = const Color(0xFF141821),
    );
  }

  @override
  bool shouldRepaint(covariant _DpadPainter oldDelegate) =>
      oldDelegate.mask != mask;
}
