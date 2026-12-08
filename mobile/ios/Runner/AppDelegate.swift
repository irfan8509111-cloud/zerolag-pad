import CoreBluetooth
import Flutter
import UIKit

@main
@objc class AppDelegate: FlutterAppDelegate, FlutterImplicitEngineDelegate {
  private var blePeripheral: BleGamepadPeripheral?
  private var controlChannel: FlutterMethodChannel?
  private var frameChannel: FlutterBasicMessageChannel?

  override func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
  ) -> Bool {
    UIApplication.shared.isIdleTimerDisabled = true
    return super.application(application, didFinishLaunchingWithOptions: launchOptions)
  }

  func didInitializeImplicitFlutterEngine(_ engineBridge: FlutterImplicitEngineBridge) {
    GeneratedPluginRegistrant.register(with: engineBridge.pluginRegistry)

    let messenger = engineBridge.applicationRegistrar.messenger()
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

    let frames = FlutterBasicMessageChannel(
      name: "com.zerolag.pad/frames",
      binaryMessenger: messenger,
      codec: FlutterBinaryCodec.sharedInstance()
    )
    frameChannel = frames
    frames.setMessageHandler { [weak peripheral] message, reply in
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
}

final class BleGamepadPeripheral: NSObject, CBPeripheralManagerDelegate {
  private static let serviceUuid = CBUUID(string: "7a500001-b5a3-4f9e-9c12-6e8a4c2d0001")
  private static let inputCharUuid = CBUUID(string: "7a500002-b5a3-4f9e-9c12-6e8a4c2d0001")
  private static let controlCharUuid = CBUUID(string: "7a500003-b5a3-4f9e-9c12-6e8a4c2d0001")
  private static let deviceName = "ZeroLagPad"

  private let bleQueue = DispatchQueue(label: "com.zerolag.pad.ble", qos: .userInteractive)
  private let onStatusChanged: ([String: Any]) -> Void

  private var peripheralManager: CBPeripheralManager?
  private var inputCharacteristic: CBMutableCharacteristic?
  private var subscribedCentrals: [CBCentral] = []
  private var pendingStart = false
  private var serviceAdded = false

  // Latest-state coalescing slot: only keep the freshest 16-byte state when HCI queue is full.
  private var pendingFrame: Data?

  init(onStatusChanged: @escaping ([String: Any]) -> Void) {
    self.onStatusChanged = onStatusChanged
    super.init()
  }

  var isAuthorized: Bool {
    if #available(iOS 13.1, *) {
      let auth = CBManager.authorization
      return auth == .allowedAlways || auth == .notDetermined
    }
    return true
  }

  func start() {
    bleQueue.async { [weak self] in
      guard let self = self else { return }
      if self.peripheralManager == nil {
        self.peripheralManager = CBPeripheralManager(delegate: self, queue: self.bleQueue)
      }
      self.pendingStart = true
      if self.peripheralManager?.state == .poweredOn {
        self.ensureServiceAndAdvertise()
      }
    }
  }

  func stop() {
    bleQueue.async { [weak self] in
      guard let self = self else { return }
      self.pendingStart = false
      self.pendingFrame = nil
      self.subscribedCentrals.removeAll()
      self.peripheralManager?.stopAdvertising()
      self.emitStatus(state: "idle", detail: "Stopped", advertising: false, connected: false, mtu: 23)
    }
  }

  func submitFrame(_ data: Data) {
    bleQueue.async { [weak self] in
      guard let self = self,
            let pm = self.peripheralManager,
            let char = self.inputCharacteristic,
            !self.subscribedCentrals.isEmpty else {
        return
      }
      let sent = pm.updateValue(data, for: char, onSubscribedCentrals: self.subscribedCentrals)
      self.pendingFrame = sent ? nil : data
    }
  }

  private func ensureServiceAndAdvertise() {
    guard let pm = peripheralManager, pm.state == .poweredOn else { return }

    if !serviceAdded {
      let inputChar = CBMutableCharacteristic(
        type: Self.inputCharUuid,
        properties: [.notify],
        value: nil,
        permissions: [.readable]
      )
      let controlChar = CBMutableCharacteristic(
        type: Self.controlCharUuid,
        properties: [.read, .write, .writeWithoutResponse],
        value: nil,
        permissions: [.readable, .writeable]
      )
      let service = CBMutableService(type: Self.serviceUuid, primary: true)
      service.characteristics = [inputChar, controlChar]
      inputCharacteristic = inputChar
      pm.removeAllServices()
      pm.add(service)
      serviceAdded = true
    } else {
      startAdvertisingNow()
    }
  }

  private func startAdvertisingNow() {
    guard let pm = peripheralManager, pendingStart else { return }
    pm.stopAdvertising()
    pm.startAdvertising([
      CBAdvertisementDataServiceUUIDsKey: [Self.serviceUuid],
      CBAdvertisementDataLocalNameKey: Self.deviceName,
    ])
  }

  // MARK: - CBPeripheralManagerDelegate

  func peripheralManagerDidUpdateState(_ peripheral: CBPeripheralManager) {
    switch peripheral.state {
    case .poweredOn:
      if pendingStart {
        ensureServiceAndAdvertise()
      }
    case .poweredOff:
      emitStatus(state: "error", detail: "Bluetooth is turned off", advertising: false, connected: false, mtu: 23)
    case .unauthorized:
      emitStatus(state: "error", detail: "Bluetooth permission denied", advertising: false, connected: false, mtu: 23)
    case .unsupported:
      emitStatus(state: "error", detail: "BLE Peripheral unsupported", advertising: false, connected: false, mtu: 23)
    default:
      break
    }
  }

  func peripheralManager(_ peripheral: CBPeripheralManager, didAdd service: CBService, error: Error?) {
    if let error = error {
      serviceAdded = false
      emitStatus(state: "error", detail: "GATT addService failed: \(error.localizedDescription)", advertising: false, connected: false, mtu: 23)
      return
    }
    startAdvertisingNow()
  }

  func peripheralManagerDidStartAdvertising(_ peripheral: CBPeripheralManager, error: Error?) {
    if let error = error {
      emitStatus(state: "error", detail: "Advertising failed: \(error.localizedDescription)", advertising: false, connected: false, mtu: 23)
      return
    }
    let connected = !subscribedCentrals.isEmpty
    emitStatus(
      state: connected ? "connected" : "advertising",
      detail: "Broadcasting as \(Self.deviceName)",
      advertising: true,
      connected: connected,
      mtu: subscribedCentrals.first?.maximumUpdateValueLength ?? 20
    )
  }

  func peripheralManager(_ peripheral: CBPeripheralManager, central: CBCentral, didSubscribeTo characteristic: CBCharacteristic) {
    guard characteristic.uuid == Self.inputCharUuid else { return }
    if !subscribedCentrals.contains(where: { $0.identifier == central.identifier }) {
      subscribedCentrals.append(central)
    }
    // Request minimum BLE connection latency supported by iOS for this central.
    peripheral.setDesiredConnectionLatency(.low, for: central)
    emitStatus(
      state: "connected",
      detail: "Host connected",
      advertising: peripheral.isAdvertising,
      connected: true,
      mtu: central.maximumUpdateValueLength
    )
  }

  func peripheralManager(_ peripheral: CBPeripheralManager, central: CBCentral, didUnsubscribeFrom characteristic: CBCharacteristic) {
    subscribedCentrals.removeAll { $0.identifier == central.identifier }
    if subscribedCentrals.isEmpty {
      pendingFrame = nil
      emitStatus(
        state: peripheral.isAdvertising ? "advertising" : "idle",
        detail: "Host disconnected",
        advertising: peripheral.isAdvertising,
        connected: false,
        mtu: 23
      )
    }
  }

  func peripheralManagerIsReady(toUpdateSubscribers peripheral: CBPeripheralManager) {
    guard let data = pendingFrame,
          let char = inputCharacteristic,
          !subscribedCentrals.isEmpty else {
      return
    }
    let sent = peripheral.updateValue(data, for: char, onSubscribedCentrals: subscribedCentrals)
    if sent {
      pendingFrame = nil
    }
  }

  func peripheralManager(_ peripheral: CBPeripheralManager, didReceiveRead request: CBATTRequest) {
    if request.characteristic.uuid == Self.controlCharUuid {
      request.value = Data([0x01, 0x00])
      peripheral.respond(to: request, withResult: .success)
    } else {
      peripheral.respond(to: request, withResult: .attributeNotFound)
    }
  }

  func peripheralManager(_ peripheral: CBPeripheralManager, didReceiveWrite requests: [CBATTRequest]) {
    for req in requests {
      peripheral.respond(to: req, withResult: .success)
    }
  }

  private func emitStatus(
    state: String,
    detail: String,
    advertising: Bool,
    connected: Bool,
    mtu: Int
  ) {
    onStatusChanged([
      "state": state,
      "detail": detail,
      "mtu": mtu,
      "advertising": advertising,
      "connected": connected,
    ])
  }
}
