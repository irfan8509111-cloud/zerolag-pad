import 'dart:math' as math;
import 'package:flutter/material.dart';
import '../protocol/gamepad_frame.dart';

class ThumbstickPad extends StatefulWidget {
  const ThumbstickPad({
    super.key,
    required this.label,
    required this.accentColor,
    required this.onChanged,
    this.deadzone = 0.06,
    this.curveExponent = 1.0,
    this.floatingOrigin = true,
  });

  final String label;
  final Color accentColor;
  final void Function(int x, int y) onChanged;
  final double deadzone;
  final double curveExponent;
  final bool floatingOrigin;

  @override
  State<ThumbstickPad> createState() => _ThumbstickPadState();
}

class _ThumbstickPadState extends State<ThumbstickPad> {
  final ValueNotifier<_StickVisualState> _visual =
      ValueNotifier(_StickVisualState.neutral);

  int? _activePointer;
  Offset _origin = Offset.zero;
  int _lastSentX = 0;
  int _lastSentY = 0;

  @override
  void dispose() {
    _visual.dispose();
    super.dispose();
  }

  void _handleDown(PointerDownEvent event, Size size) {
    if (_activePointer != null) return;
    _activePointer = event.pointer;
    final center = Offset(size.width / 2, size.height / 2);
    final maxTravel = math.min(size.width, size.height) * 0.34;

    if (widget.floatingOrigin) {
      // Clamp floating anchor inside the outer bezel so full travel remains ergonomic.
      final delta = event.localPosition - center;
      final dist = delta.distance;
      final anchorLimit = maxTravel * 0.45;
      _origin = dist > anchorLimit
          ? center + delta * (anchorLimit / dist)
          : event.localPosition;
    } else {
      _origin = center;
    }

    _updateFromPosition(event.localPosition, maxTravel, active: true);
  }

  void _handleMove(PointerMoveEvent event, Size size) {
    if (event.pointer != _activePointer) return;
    final maxTravel = math.min(size.width, size.height) * 0.34;
    _updateFromPosition(event.localPosition, maxTravel, active: true);
  }

  void _handleRelease(int pointer) {
    if (pointer != _activePointer) return;
    _activePointer = null;
    _visual.value = _StickVisualState.neutral;
    if (_lastSentX != 0 || _lastSentY != 0) {
      _lastSentX = 0;
      _lastSentY = 0;
      widget.onChanged(0, 0);
    }
  }

  void _updateFromPosition(
    Offset pos,
    double maxTravel, {
    required bool active,
  }) {
    final rawDelta = pos - _origin;
    final dist = rawDelta.distance;
    final clampedDelta =
        dist > maxTravel && dist > 0 ? rawDelta * (maxTravel / dist) : rawDelta;

    final rawNormX = (clampedDelta.dx / maxTravel).clamp(-1.0, 1.0);
    // Screen Y grows downward; XInput Y grows upward.
    final rawNormY = (-clampedDelta.dy / maxTravel).clamp(-1.0, 1.0);

    final mag = math.sqrt(rawNormX * rawNormX + rawNormY * rawNormY);
    double outX = 0.0;
    double outY = 0.0;

    if (mag > widget.deadzone) {
      final rescaled = ((mag - widget.deadzone) / (1.0 - widget.deadzone))
          .clamp(0.0, 1.0);
      final curved = math.pow(rescaled, widget.curveExponent).toDouble();
      final scale = curved / mag;
      outX = (rawNormX * scale).clamp(-1.0, 1.0);
      outY = (rawNormY * scale).clamp(-1.0, 1.0);
    }

    _visual.value = _StickVisualState(
      active: active,
      knobOffset: Offset(clampedDelta.dx / maxTravel, clampedDelta.dy / maxTravel),
    );

    final intX = ZeroLagProtocol.normToInt16(outX);
    final intY = ZeroLagProtocol.normToInt16(outY);
    if (intX != _lastSentX || intY != _lastSentY) {
      _lastSentX = intX;
      _lastSentY = intY;
      widget.onChanged(intX, intY);
    }
  }

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final size = Size(constraints.maxWidth, constraints.maxHeight);
        return Listener(
          behavior: HitTestBehavior.opaque,
          onPointerDown: (e) => _handleDown(e, size),
          onPointerMove: (e) => _handleMove(e, size),
          onPointerUp: (e) => _handleRelease(e.pointer),
          onPointerCancel: (e) => _handleRelease(e.pointer),
          child: RepaintBoundary(
            child: ValueListenableBuilder<_StickVisualState>(
              valueListenable: _visual,
              builder: (context, state, _) {
                return CustomPaint(
                  size: size,
                  painter: _ThumbstickPainter(
                    label: widget.label,
                    accentColor: widget.accentColor,
                    state: state,
                  ),
                );
              },
            ),
          ),
        );
      },
    );
  }
}

class _StickVisualState {
  const _StickVisualState({
    required this.active,
    required this.knobOffset,
  });

  static const neutral =
      _StickVisualState(active: false, knobOffset: Offset.zero);

  final bool active;
  final Offset knobOffset;
}

class _ThumbstickPainter extends CustomPainter {
  _ThumbstickPainter({
    required this.label,
    required this.accentColor,
    required this.state,
  });

  final String label;
  final Color accentColor;
  final _StickVisualState state;

  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(size.width / 2, size.height / 2);
    final outerRadius = math.min(size.width, size.height) * 0.44;
    final travel = math.min(size.width, size.height) * 0.34;
    final knobRadius = outerRadius * 0.44;

    final wellPaint = Paint()
      ..color = const Color(0xFF141821)
      ..style = PaintingStyle.fill;
    canvas.drawCircle(center, outerRadius, wellPaint);

    final ringPaint = Paint()
      ..color = state.active
          ? accentColor.withOpacity(0.85)
          : const Color(0xFF2D3648)
      ..style = PaintingStyle.stroke
      ..strokeWidth = state.active ? 2.4 : 1.5;
    canvas.drawCircle(center, outerRadius, ringPaint);

    final crossPaint = Paint()
      ..color = const Color(0xFF232A38)
      ..strokeWidth = 1.0;
    canvas.drawLine(
      center - Offset(outerRadius * 0.72, 0),
      center + Offset(outerRadius * 0.72, 0),
      crossPaint,
    );
    canvas.drawLine(
      center - Offset(0, outerRadius * 0.72),
      center + Offset(0, outerRadius * 0.72),
      crossPaint,
    );

    final knobCenter = center + state.knobOffset * travel;
    final knobPaint = Paint()
      ..color = state.active ? accentColor : const Color(0xFF2B3344)
      ..style = PaintingStyle.fill;
    canvas.drawCircle(knobCenter, knobRadius, knobPaint);

    final innerBorder = Paint()
      ..color = state.active ? Colors.white70 : const Color(0xFF47546E)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5;
    canvas.drawCircle(knobCenter, knobRadius, innerBorder);

    final tp = TextPainter(
      text: TextSpan(
        text: label,
        style: TextStyle(
          color: state.active ? Colors.black : Colors.white70,
          fontWeight: FontWeight.w700,
          fontSize: knobRadius * 0.55,
        ),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    tp.paint(canvas, knobCenter - Offset(tp.width / 2, tp.height / 2));
  }

  @override
  bool shouldRepaint(covariant _ThumbstickPainter oldDelegate) {
    return oldDelegate.state.active != state.active ||
        oldDelegate.state.knobOffset != state.knobOffset ||
        oldDelegate.accentColor != accentColor;
  }
}
