package com.example.vibeemua

import androidx.compose.runtime.*

/** Separate touch sources let a second finger or accessibility action press
 * the same button without releasing the first one when it finishes. */
@Stable
internal class TouchInput {
    var directions by mutableIntStateOf(0)
    private val sources = mutableMapOf<Any, Int>()
    private var pressed by mutableIntStateOf(0)
    val buttons get() = pressed and 0x30
    val mask get() = directions or pressed
    var turboA by mutableIntStateOf(0)
        private set
    var turboB by mutableIntStateOf(0)
        private set
    var slow by mutableStateOf(false)

    fun update(source: Any, bits: Int) {
        if (bits == 0) sources.remove(source) else sources[source] = bits
        pressed = sources.values.fold(0, Int::or)
    }

    fun turbo(key: Control, rate: Int) {
        when (key) {
            Control.TurboA -> turboA = rate
            Control.TurboB -> turboB = rate
            else -> error("Expected a turbo button")
        }
    }

    fun release() {
        sources.clear()
        pressed = 0
        directions = 0
        turboA = 0
        turboB = 0
        slow = false
    }
}

internal fun playbackAudioSpeed(speed: Int, volume: Int, mode: FastForwardAudio): Int = when {
    volume <= 0 || speed in 1..99 -> -1
    mode == FastForwardAudio.Mute && (speed == 0 || speed > 100) -> -1
    else -> speed
}

/** Temporary shortcuts never change the player's saved speed. */
internal fun AppOptions.playbackSpeed(boost: Boolean, slow: Boolean, hardcore: Boolean = false): Int {
    val speed = when {
        boost -> fastForward
        slow && !hardcore -> (speedPercent * slowDownPercent.coerceIn(1, 99) / 100).coerceAtLeast(1)
        else -> speedPercent
    }
    return speed.allowedSpeed(hardcore)
}

// Zero means unlimited. A paused game uses a separate flag.
internal fun Int.allowedSpeed(hardcore: Boolean): Int =
    if (hardcore && this != 0) coerceAtLeast(100) else this

/** Owned by the emulation dispatcher. Step the oscillators on completed
 * emulated frames, including frames skipped by fast-forward. A room stalled
 * on a link packet must not generate extra edges. */
internal class FrameButtons {
    private class Pulse(private val bit: Int) {
        private var phase = 0L
        var hz = 0
            set(value) {
                if (field != value) phase = 0L
                field = value
            }
        val mask get() = if (hz != 0 && phase < 500_000_000L) bit else 0
        fun step(nanos: Long) {
            if (hz != 0) phase = (phase + nanos * hz) % 1_000_000_000L
        }
    }

    private val a = Pulse(InputAction.A.mask)
    private val b = Pulse(InputAction.B.mask)
    private var held = 0
    val mask get() = held or a.mask or b.mask

    fun set(normal: Int, turboA: Int, turboB: Int) {
        held = playableMask(normal)
        a.hz = turboA
        b.hz = turboB
    }

    /** True if a new input value needs to be sent to player one. */
    fun advance(nanos: Long): Boolean {
        if (a.hz == 0 && b.hz == 0) return false
        val before = mask
        a.step(nanos)
        b.step(nanos)
        return mask != before
    }
}
