import 'dart:math' as math;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import '../protocol/gamepad_frame.dart';

class FaceButtonDiamond extends StatefulWidget {
  const FaceButtonDiamond({
    super.key,
    required this.onMaskChanged,
    this.enableHaptics = true,
  });

  final ValueChanged<int> onMaskChanged;
  final bool enableHaptics;

  @override
  State<FaceButtonDiamond> createState() => _FaceButtonDiamondState();
}

class _FaceButtonDiamondState extends State<FaceButtonDiamond> {
  final Map<int, Offset> _pointers = {};
  int _mask = 0;

  List<_FaceButtonSpec> _specs(Size size) {
    final c = Offset(size.width / 2, size.height / 2);
    final spread = math.min(size.width, size.height) * 0.28;
    final btnRadius = math.min(size.width, size.height) * 0.17;
    return [
      _FaceButtonSpec(
        label: 'Y',
        mask: ZeroLagButtons.y,
        center: c + Offset(0, -spread),
        radius: btnRadius,
        color: const Color(0xFFF5C846),
      ),
      _FaceButtonSpec(
        label: 'B',
        mask: ZeroLagButtons.b,
        center: c + Offset(spread, 0),
        radius: btnRadius,
        color: const Color(0xFFEB5055),
      ),
      _FaceButtonSpec(
        label: 'A',
        mask: ZeroLagButtons.a,
        center: c + Offset(0, spread),
        radius: btnRadius,
        color: const Color(0xFF46D26E),
      ),
      _FaceButtonSpec(
        label: 'X',
        mask: ZeroLagButtons.x,
        center: c + Offset(-spread, 0),
        radius: btnRadius,
        color: const Color(0xFF4BA0F5),
      ),
    ];
  }

  void _recompute(Size size) {
    final specs = _specs(size);
    var nextMask = 0;
    for (final pos in _pointers.values) {
      for (final btn in specs) {
        // Generous hit radius allows natural thumb-roll combos (e.g. A+B or X+Y).
        if ((pos - btn.center).distance <= btn.radius * 1.18) {
          nextMask |= btn.mask;
        }
      }
    }
    if (nextMask != _mask) {
      if (widget.enableHaptics && (nextMask & ~_mask) != 0) {
        HapticFeedback.lightImpact();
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
        final specs = _specs(size);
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
            painter: _FaceDiamondPainter(specs: specs, mask: _mask),
          ),
        );
      },
    );
  }
}

class _FaceButtonSpec {
  const _FaceButtonSpec({
    required this.label,
    required this.mask,
    required this.center,
    required this.radius,
    required this.color,
  });

  final String label;
  final int mask;
  final Offset center;
  final double radius;
  final Color color;
}

class _FaceDiamondPainter extends CustomPainter {
  _FaceDiamondPainter({required this.specs, required this.mask});

  final List<_FaceButtonSpec> specs;
  final int mask;

  @override
  void paint(Canvas canvas, Size size) {
    for (final btn in specs) {
      final active = (mask & btn.mask) != 0;
      canvas.drawCircle(
        btn.center,
        btn.radius,
        Paint()
          ..color = active ? btn.color : const Color(0xFF1E232F)
          ..style = PaintingStyle.fill,
      );
      canvas.drawCircle(
        btn.center,
        btn.radius,
        Paint()
          ..color = active ? Colors.white : btn.color.withOpacity(0.85)
          ..style = PaintingStyle.stroke
          ..strokeWidth = active ? 2.4 : 1.8,
      );

      final tp = TextPainter(
        text: TextSpan(
          text: btn.label,
          style: TextStyle(
            color: active ? Colors.black : btn.color,
            fontSize: btn.radius * 0.72,
            fontWeight: FontWeight.w900,
          ),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(
        canvas,
        btn.center - Offset(tp.width / 2, tp.height / 2),
      );
    }
  }

  @override
  bool shouldRepaint(covariant _FaceDiamondPainter oldDelegate) =>
      oldDelegate.mask != mask;
}
