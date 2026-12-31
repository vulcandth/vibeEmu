package com.example.vibeemua

import android.content.Context
import android.media.AudioAttributes
import android.os.Build
import android.os.SystemClock
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.view.InputDevice
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.flow.SharedFlow

// Renew finite pulses so a stalled game or lost controller cannot leave
// the motor running. Do not restart the vibrator on every display frame.
private const val PULSE_MS = 150L
private const val RENEW_MS = 95L

internal class RumblePlayer(private val send: (Int) -> Unit) {
    private var amplitude = 0
    private var lastPulse = 0L

    fun update(strength: Int, nowMs: Long) {
        val next = (strength.coerceIn(0, 65535) + 256) / 257
        if (next == 0) return stop()
        if (next == amplitude && nowMs - lastPulse < RENEW_MS) return
        // Bound binder traffic when the game's pulse width varies constantly.
        if (amplitude != 0 && nowMs - lastPulse < 30) return
        amplitude = next
        lastPulse = nowMs
        send(next)
    }

    fun stop() {
        if (amplitude != 0) send(0)
        amplitude = 0
    }
}

@Suppress("DEPRECATION") // API 24 and 25 have no VibrationEffect. API 31 added VibratorManager.
private fun vibrator(context: Context, deviceId: Int?): Vibrator? {
    val pad = deviceId?.let { InputDevice.getDevice(it) }
    val controller = if (Build.VERSION.SDK_INT >= 31) pad?.vibratorManager?.defaultVibrator else pad?.vibrator
    if (controller?.hasVibrator() == true) return controller
    val phone = if (Build.VERSION.SDK_INT >= 31) {
        context.getSystemService(VibratorManager::class.java)?.defaultVibrator
    } else context.getSystemService(Vibrator::class.java)
    return phone?.takeIf { it.hasVibrator() }
}

@Suppress("DEPRECATION")
private fun Vibrator.drive(amplitude: Int) {
    if (amplitude == 0) return cancel()
    val game = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_GAME).build()
    if (Build.VERSION.SDK_INT >= 26) {
        val level = if (hasAmplitudeControl()) amplitude else VibrationEffect.DEFAULT_AMPLITUDE
        vibrate(VibrationEffect.createOneShot(PULSE_MS, level), game)
    } else vibrate(PULSE_MS, game)
}

@Composable
internal fun PlayRumble(samples: SharedFlow<Int>, deviceId: Int?, session: TouchInput) {
    val context = LocalContext.current
    LaunchedEffect(samples, deviceId, session) {
        // Resolve hardware only for games that actually start the motor.
        val output by lazy { vibrator(context, deviceId) }
        val player = RumblePlayer { amplitude ->
            // A Bluetooth gamepad can vanish between discovery and the call.
            try {
                output?.drive(amplitude)
            } catch (_: RuntimeException) {
                // Vibration is optional. A device change restarts this effect.
            }
        }
        try {
            samples.collect { player.update(it, SystemClock.uptimeMillis()) }
        } finally {
            player.stop()
        }
    }
}
