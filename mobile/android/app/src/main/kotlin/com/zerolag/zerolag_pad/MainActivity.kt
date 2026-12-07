package com.zerolag.zerolag_pad

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.BasicMessageChannel
import io.flutter.plugin.common.BinaryCodec
import io.flutter.plugin.common.MethodChannel
import java.nio.ByteBuffer

class MainActivity : FlutterActivity() {
    companion object {
        private const val REQ_BLE_PERMS = 4001
        private const val FRAME_CHANNEL = "com.zerolag.pad/frames"
        private const val CONTROL_CHANNEL = "com.zerolag.pad/control"
    }

    private var controlChannel: MethodChannel? = null
    private var bleServer: BleGamepadServer? = null
    private var pendingPermResult: MethodChannel.Result? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        val messenger = flutterEngine.dartExecutor.binaryMessenger

        val ctrl = MethodChannel(messenger, CONTROL_CHANNEL)
        controlChannel = ctrl

        val server = BleGamepadServer(applicationContext) { statusMap ->
            runOnUiThread {
                controlChannel?.invokeMethod("onBleStatus", statusMap)
            }
        }
        bleServer = server

        val frameChannel = BasicMessageChannel(messenger, FRAME_CHANNEL, BinaryCodec.INSTANCE)
        frameChannel.setMessageHandler { message: ByteBuffer?, reply ->
            if (message != null && message.remaining() == 16) {
                val frame = ByteArray(16)
                message.get(frame)
                server.submitFrame(frame)
            }
            reply.reply(null)
        }

        ctrl.setMethodCallHandler { call, result ->
            when (call.method) {
                "requestPermissions" -> handlePermissionRequest(result)
                "startAdvertising" -> {
                    server.start()
                    result.success(null)
                }
                "stopAdvertising" -> {
                    server.stop()
                    result.success(null)
                }
                else -> result.notImplemented()
            }
        }
    }

    override fun onDestroy() {
        bleServer?.stop()
        bleServer = null
        super.onDestroy()
    }

    private fun requiredBlePermissions(): Array<String> {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            arrayOf(
                Manifest.permission.BLUETOOTH_ADVERTISE,
                Manifest.permission.BLUETOOTH_CONNECT
            )
        } else {
            arrayOf(Manifest.permission.ACCESS_FINE_LOCATION)
        }
    }

    private fun hasAllBlePermissions(): Boolean {
        return requiredBlePermissions().all {
            ContextCompat.checkSelfPermission(this, it) == PackageManager.PERMISSION_GRANTED
        }
    }

    private fun handlePermissionRequest(result: MethodChannel.Result) {
        if (hasAllBlePermissions()) {
            result.success(true)
            return
        }
        pendingPermResult?.success(false)
        pendingPermResult = result
        ActivityCompat.requestPermissions(this, requiredBlePermissions(), REQ_BLE_PERMS)
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQ_BLE_PERMS) {
            val allGranted = grantResults.isNotEmpty() &&
                grantResults.all { it == PackageManager.PERMISSION_GRANTED }
            pendingPermResult?.success(allGranted)
            pendingPermResult = null
        }
    }
}
