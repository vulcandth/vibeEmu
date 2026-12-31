package com.example.vibeemua

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.view.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalView

internal data class TiltSample(val x: Float = 0f, val y: Float = 0f)

// The accelerometer uses the device's natural orientation and measures the
// force opposing gravity. Convert to g along the screen's right and down axes.
internal fun screenTilt(x: Float, y: Float, rotation: Int): TiltSample {
    val a = x / SensorManager.GRAVITY_EARTH
    val b = y / SensorManager.GRAVITY_EARTH
    return when (rotation) {
        Surface.ROTATION_90 -> TiltSample(b, a)
        Surface.ROTATION_180 -> TiltSample(a, -b)
        Surface.ROTATION_270 -> TiltSample(-b, -a)
        else -> TiltSample(-a, b)
    }
}

// The sensor callback must never wait on emulation or touch a native handle.
// Each cartridge gets its own mailbox, including when switching between ROMs.
internal class CartridgeTilt {
    @Volatile var latest = TiltSample()
}

@Composable
internal fun ListenForTilt(tilt: CartridgeTilt) {
    val view = LocalView.current
    DisposableEffect(tilt, view) {
        val sensors = view.context.getSystemService(Context.SENSOR_SERVICE) as? SensorManager
        val sensor = sensors?.getDefaultSensor(Sensor.TYPE_ACCELEROMETER)
        val listener = object : SensorEventListener {
            override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) = Unit
            override fun onSensorChanged(event: SensorEvent) {
                tilt.latest = screenTilt(event.values[0], event.values[1], view.display?.rotation ?: Surface.ROTATION_0)
            }
        }
        if (sensor != null) sensors.registerListener(listener, sensor, SensorManager.SENSOR_DELAY_GAME)
        onDispose {
            sensors?.unregisterListener(listener)
            tilt.latest = TiltSample()
        }
    }
}
