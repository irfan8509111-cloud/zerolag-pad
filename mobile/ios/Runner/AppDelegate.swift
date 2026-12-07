import Flutter
import UIKit

@main
@objc class AppDelegate: FlutterAppDelegate {
  private var blePeripheral: BleGamepadPeripheral?
  private var controlChannel: FlutterMethodChannel?

  override func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
  ) -> Bool {
    UIApplication.shared.isIdleTimerDisabled = true

    if let controller = window?.rootViewController as? FlutterViewController {
      let messenger = controller.binaryMessenger
      let ctrl = FlutterMethodChannel(
        name: "com.zerolag.pad/control",
        binaryMessenger: messenger
      )
      controlChannel = ctrl

      let peripheral = BleGamepadPeripheral { [weak self] status in
        DispatchQueue.main.async {
          self?.controlChannel?.invokeMethod("onBleStatus", arguments: status)
        }
      }
      blePeripheral = peripheral

      let frameChannel = FlutterBasicMessageChannel(
        name: "com.zerolag.pad/frames",
        binaryMessenger: messenger,
        codec: FlutterBinaryCodec.sharedInstance()
      )
      frameChannel.setMessageHandler { [weak peripheral] message, reply in
        if let data = message as? Data, data.count == 16 {
          peripheral?.submitFrame(data)
        }
        reply(nil)
      }

      ctrl.setMethodCallHandler { [weak peripheral] call, result in
        switch call.method {
        case "requestPermissions":
          result(peripheral?.isAuthorized ?? true)
        case "startAdvertising":
          peripheral?.start()
          result(nil)
        case "stopAdvertising":
          peripheral?.stop()
          result(nil)
        default:
          result(FlutterMethodNotImplemented)
        }
      }
    }

    GeneratedPluginRegistrant.register(with: self)
    return super.application(application, didFinishLaunchingWithOptions: launchOptions)
  }
}
