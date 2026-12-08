import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:zerolag_pad/main.dart';

void main() {
  testWidgets('ControllerScreen renders core gamepad layout controls',
      (WidgetTester tester) async {
    tester.view.physicalSize = const Size(1920, 1080);
    tester.view.devicePixelRatio = 2.0;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);

    await tester.pumpWidget(const ZeroLagPadApp());

    expect(find.text('START BLE'), findsOneWidget);
    expect(find.text('BACK'), findsOneWidget);
    expect(find.text('GUIDE'), findsOneWidget);
    expect(find.text('START'), findsOneWidget);
    expect(find.text('LB'), findsOneWidget);
    expect(find.text('RB'), findsOneWidget);
    expect(find.text('L3'), findsOneWidget);
    expect(find.text('R3'), findsOneWidget);
  });
}
