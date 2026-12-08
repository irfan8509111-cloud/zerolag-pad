# ZeroLagPad Privacy Policy

*Last updated: December 2026*

ZeroLagPad is a local-only open-source Bluetooth Low Energy (BLE) input utility.

## Data Collection

- **Zero personal data collected:** ZeroLagPad does not collect, store, sell, or transmit names, email addresses, account identifiers, analytics, crash logs, advertising identifiers, or gameplay inputs to any external server.
- **No internet access required:** All controller data travels directly over local peer-to-peer Bluetooth Low Energy between your mobile device and your own desktop computer.

## Device Permissions

- **Bluetooth (`BLUETOOTH_ADVERTISE`, `BLUETOOTH_CONNECT`, `BLUETOOTH_SCAN`):** Used strictly to advertise the ZeroLagPad GATT service and stream local controller button/axis states to your paired desktop host.
- **Android <= 11 Location Permission (`ACCESS_FINE_LOCATION`, `maxSdkVersion=30`):** Required only by older Android OS versions to allow Bluetooth LE operations; ZeroLagPad never reads, stores, or transmits GPS or location coordinates (`neverForLocation` is set for modern Android `BLUETOOTH_SCAN`).

## Third-Party Software

The optional desktop host integrates with operating-system virtual input facilities (`/dev/uinput` on Linux and the third-party [ViGEmBus](https://github.com/nefarius/ViGEmBus) driver on Windows), which operate locally on your computer under their own respective licenses.

## Contact

Questions or security/privacy reports can be opened in the public repository:
https://github.com/irfan8509111-cloud/zerolag-pad/issues
