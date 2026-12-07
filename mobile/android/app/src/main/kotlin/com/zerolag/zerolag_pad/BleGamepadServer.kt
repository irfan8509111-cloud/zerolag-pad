package com.zerolag.zerolag_pad

import android.Manifest
import android.annotation.SuppressLint
import android.bluetooth.*
import android.bluetooth.le.AdvertiseCallback
import android.bluetooth.le.AdvertiseData
import android.bluetooth.le.AdvertiseSettings
import android.bluetooth.le.BluetoothLeAdvertiser
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.ParcelUuid
import androidx.core.content.ContextCompat
import java.util.UUID

class BleGamepadServer(
    private val context: Context,
    private val onStatusChanged: (Map<String, Any>) -> Unit
) {
    companion object {
        val SERVICE_UUID: UUID = UUID.fromString("7a500001-b5a3-4f9e-9c12-6e8a4c2d0001")
        val INPUT_CHAR_UUID: UUID = UUID.fromString("7a500002-b5a3-4f9e-9c12-6e8a4c2d0001")
        val CONTROL_CHAR_UUID: UUID = UUID.fromString("7a500003-b5a3-4f9e-9c12-6e8a4c2d0001")
        val CCCD_UUID: UUID = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb")
        const val DEVICE_NAME = "ZeroLagPad"
    }

    private val bluetoothManager =
        context.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager
    private val adapter: BluetoothAdapter? get() = bluetoothManager?.adapter

    private val stateLock = Any()
    private var gattServer: BluetoothGattServer? = null
    private var advertiser: BluetoothLeAdvertiser? = null
    private var inputCharacteristic: BluetoothGattCharacteristic? = null

    private var subscribedDevice: BluetoothDevice? = null
    private var isAdvertising = false
    private var currentMtu = 23

    // Latest-state coalescing slot: never queue stale input states.
    private var latestFrame: ByteArray? = null
    private var inFlight = false
    private var pendingDirty = false

    @SuppressLint("MissingPermission")
    fun start() {
        val btAdapter = adapter
        if (btAdapter == null || !btAdapter.isEnabled) {
            emitStatus("error", "Enable Bluetooth on your phone first", advertising = false, connected = false)
            return
        }
        if (!hasConnectPermission() || !hasAdvertisePermission()) {
            emitStatus("error", "Missing Bluetooth runtime permissions", advertising = false, connected = false)
            return
        }

        stop()

        val server = bluetoothManager?.openGattServer(context, gattCallback)
        if (server == null) {
            emitStatus("error", "Failed to open BluetoothGattServer", advertising = false, connected = false)
            return
        }
        gattServer = server

        val service = BluetoothGattService(
            SERVICE_UUID,
            BluetoothGattService.SERVICE_TYPE_PRIMARY
        )

        val inputChar = BluetoothGattCharacteristic(
            INPUT_CHAR_UUID,
            BluetoothGattCharacteristic.PROPERTY_NOTIFY,
            BluetoothGattCharacteristic.PERMISSION_READ
        )
        val cccd = BluetoothGattDescriptor(
            CCCD_UUID,
            BluetoothGattDescriptor.PERMISSION_READ or BluetoothGattDescriptor.PERMISSION_WRITE
        )
        inputChar.addDescriptor(cccd)
        inputCharacteristic = inputChar
        service.addCharacteristic(inputChar)

        val controlChar = BluetoothGattCharacteristic(
            CONTROL_CHAR_UUID,
            BluetoothGattCharacteristic.PROPERTY_READ or
                BluetoothGattCharacteristic.PROPERTY_WRITE or
                BluetoothGattCharacteristic.PROPERTY_WRITE_NO_RESPONSE,
            BluetoothGattCharacteristic.PERMISSION_READ or BluetoothGattCharacteristic.PERMISSION_WRITE
        )
        service.addCharacteristic(controlChar)

        val queued = server.addService(service)
        if (!queued) {
            emitStatus("error", "Failed to register GATT service", advertising = false, connected = false)
        }
    }

    @SuppressLint("MissingPermission")
    private fun startBleAdvertising(btAdapter: BluetoothAdapter) {
        val adv = btAdapter.bluetoothLeAdvertiser
        if (adv == null) {
            emitStatus("error", "BLE Peripheral advertising unsupported on this device", advertising = false, connected = false)
            return
        }
        advertiser = adv

        val settings = AdvertiseSettings.Builder()
            .setAdvertiseMode(AdvertiseSettings.ADVERTISE_MODE_LOW_LATENCY)
            .setTxPowerLevel(AdvertiseSettings.ADVERTISE_TX_POWER_HIGH)
            .setConnectable(true)
            .setTimeout(0)
            .build()

        // Keep Service UUID in primary packet and Device Name in ScanResponse so 31-byte adv limit never overflows.
        val advData = AdvertiseData.Builder()
            .setIncludeDeviceName(false)
            .addServiceUuid(ParcelUuid(SERVICE_UUID))
            .build()

        val scanResponse = AdvertiseData.Builder()
            .setIncludeDeviceName(true)
            .build()

        adv.startAdvertising(settings, advData, scanResponse, advertiseCallback)
    }

    @SuppressLint("MissingPermission")
    fun stop() {
        synchronized(stateLock) {
            subscribedDevice = null
            latestFrame = null
            inFlight = false
            pendingDirty = false
            isAdvertising = false
            currentMtu = 23
        }
        try {
            if (hasAdvertisePermission()) {
                advertiser?.stopAdvertising(advertiseCallback)
            }
        } catch (_: Throwable) {
        }
        advertiser = null

        try {
            if (hasConnectPermission()) {
                gattServer?.close()
            }
        } catch (_: Throwable) {
        }
        gattServer = null
        inputCharacteristic = null
        emitStatus("idle", "Stopped", advertising = false, connected = false)
    }

    fun submitFrame(frame: ByteArray) {
        val deviceToSend: BluetoothDevice
        val charToSend: BluetoothGattCharacteristic
        val serverToSend: BluetoothGattServer

        synchronized(stateLock) {
            val dev = subscribedDevice ?: return
            val chr = inputCharacteristic ?: return
            val srv = gattServer ?: return
            latestFrame = frame
            if (inFlight) {
                pendingDirty = true
                return
            }
            inFlight = true
            pendingDirty = false
            deviceToSend = dev
            charToSend = chr
            serverToSend = srv
        }

        if (!dispatchNotification(serverToSend, deviceToSend, charToSend, frame)) {
            synchronized(stateLock) {
                inFlight = false
            }
        }
    }

    @SuppressLint("MissingPermission")
    private fun dispatchNotification(
        server: BluetoothGattServer,
        device: BluetoothDevice,
        characteristic: BluetoothGattCharacteristic,
        payload: ByteArray
    ): Boolean {
        if (!hasConnectPermission()) return false
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val status = server.notifyCharacteristicChanged(device, characteristic, false, payload)
            status == BluetoothStatusCodes.SUCCESS
        } else {
            @Suppress("DEPRECATION")
            characteristic.value = payload
            @Suppress("DEPRECATION")
            server.notifyCharacteristicChanged(device, characteristic, false)
        }
    }

    private val advertiseCallback = object : AdvertiseCallback() {
        override fun onStartSuccess(settingsInEffect: AdvertiseSettings?) {
            val connected: Boolean
            synchronized(stateLock) {
                isAdvertising = true
                connected = subscribedDevice != null
            }
            emitStatus(
                if (connected) "connected" else "advertising",
                "Broadcasting BLE gamepad",
                advertising = true,
                connected = connected
            )
        }

        override fun onStartFailure(errorCode: Int) {
            synchronized(stateLock) {
                isAdvertising = false
            }
            emitStatus("error", "Advertise failed (code $errorCode)", advertising = false, connected = false)
        }
    }

    private val gattCallback = object : BluetoothGattServerCallback() {
        override fun onServiceAdded(status: Int, service: BluetoothGattService) {
            if (status != BluetoothGatt.GATT_SUCCESS) {
                emitStatus("error", "GATT addService failed (status $status)", advertising = false, connected = false)
                return
            }
            val btAdapter = adapter
            if (btAdapter != null && service.uuid == SERVICE_UUID) {
                startBleAdvertising(btAdapter)
            }
        }

        override fun onConnectionStateChange(device: BluetoothDevice, status: Int, newState: Int) {
            if (newState == BluetoothProfile.STATE_DISCONNECTED) {
                var wasSubscribed = false
                synchronized(stateLock) {
                    if (subscribedDevice?.address == device.address) {
                        subscribedDevice = null
                        inFlight = false
                        pendingDirty = false
                        wasSubscribed = true
                    }
                }
                if (wasSubscribed) {
                    emitStatus(
                        if (isAdvertising) "advertising" else "idle",
                        "Host disconnected",
                        advertising = isAdvertising,
                        connected = false
                    )
                }
            }
        }

        override fun onMtuChanged(device: BluetoothDevice, mtu: Int) {
            val connected: Boolean
            synchronized(stateLock) {
                currentMtu = mtu
                connected = subscribedDevice != null
            }
            emitStatus(
                if (connected) "connected" else "advertising",
                "MTU negotiated: $mtu",
                advertising = isAdvertising,
                connected = connected
            )
        }

        @SuppressLint("MissingPermission")
        override fun onDescriptorWriteRequest(
            device: BluetoothDevice,
            requestId: Int,
            descriptor: BluetoothGattDescriptor,
            preparedWrite: Boolean,
            responseNeeded: Boolean,
            offset: Int,
            value: ByteArray?
        ) {
            if (descriptor.uuid == CCCD_UUID) {
                val enabled = value != null &&
                    value.size >= 2 &&
                    (value[0].toInt() and 0x01) != 0
                synchronized(stateLock) {
                    subscribedDevice = if (enabled) device else null
                    inFlight = false
                    pendingDirty = false
                }
                if (responseNeeded && hasConnectPermission()) {
                    gattServer?.sendResponse(device, requestId, BluetoothGatt.GATT_SUCCESS, 0, null)
                }
                emitStatus(
                    if (enabled) "connected" else "advertising",
                    if (enabled) "Paired with ${device.address}" else "Host unsubscribed",
                    advertising = isAdvertising,
                    connected = enabled
                )
            } else if (responseNeeded && hasConnectPermission()) {
                gattServer?.sendResponse(device, requestId, BluetoothGatt.GATT_FAILURE, 0, null)
            }
        }

        @SuppressLint("MissingPermission")
        override fun onCharacteristicReadRequest(
            device: BluetoothDevice,
            requestId: Int,
            offset: Int,
            characteristic: BluetoothGattCharacteristic
        ) {
            if (!hasConnectPermission()) return
            if (characteristic.uuid == CONTROL_CHAR_UUID) {
                val info = byteArrayOf(0x01, 0x00)
                gattServer?.sendResponse(device, requestId, BluetoothGatt.GATT_SUCCESS, 0, info)
            } else {
                gattServer?.sendResponse(device, requestId, BluetoothGatt.GATT_FAILURE, 0, null)
            }
        }

        @SuppressLint("MissingPermission")
        override fun onCharacteristicWriteRequest(
            device: BluetoothDevice,
            requestId: Int,
            characteristic: BluetoothGattCharacteristic,
            preparedWrite: Boolean,
            responseNeeded: Boolean,
            offset: Int,
            value: ByteArray?
        ) {
            if (responseNeeded && hasConnectPermission()) {
                gattServer?.sendResponse(device, requestId, BluetoothGatt.GATT_SUCCESS, 0, null)
            }
        }

        override fun onNotificationSent(device: BluetoothDevice, status: Int) {
            val nextFrame: ByteArray
            val targetDev: BluetoothDevice
            val chr: BluetoothGattCharacteristic
            val srv: BluetoothGattServer

            synchronized(stateLock) {
                val latest = latestFrame
                val sub = subscribedDevice
                val c = inputCharacteristic
                val s = gattServer
                if (!pendingDirty || latest == null || sub == null || c == null || s == null) {
                    inFlight = false
                    pendingDirty = false
                    return
                }
                pendingDirty = false
                nextFrame = latest
                targetDev = sub
                chr = c
                srv = s
            }

            if (!dispatchNotification(srv, targetDev, chr, nextFrame)) {
                synchronized(stateLock) {
                    inFlight = false
                }
            }
        }
    }

    private fun hasConnectPermission(): Boolean {
        return Build.VERSION.SDK_INT < Build.VERSION_CODES.S ||
            ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.BLUETOOTH_CONNECT
            ) == PackageManager.PERMISSION_GRANTED
    }

    private fun hasAdvertisePermission(): Boolean {
        return Build.VERSION.SDK_INT < Build.VERSION_CODES.S ||
            ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.BLUETOOTH_ADVERTISE
            ) == PackageManager.PERMISSION_GRANTED
    }

    private fun emitStatus(
        state: String,
        detail: String,
        advertising: Boolean,
        connected: Boolean
    ) {
        onStatusChanged(
            mapOf(
                "state" to state,
                "detail" to detail,
                "mtu" to currentMtu,
                "advertising" to advertising,
                "connected" to connected
            )
        )
    }
}
