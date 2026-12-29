package com.example.vibeemua

import org.junit.Assert.*
import org.junit.Test

/** Inspect the PCM sent to AudioTrack without opening a device or changing its volume. */
class PlaybackAudioTest {
    @Test fun bothFramePathsDeliverFastAudioAndRespectMute() {
        val bridge = NativeBridge()
        val handle = bridge.create(0)
        val rom = ByteArray(0x8000).apply {
            // Full-volume pulse on both outputs, then a stable loop.
            intArrayOf(
                0x3e, 0x80, 0xe0, 0x26, 0x3e, 0x77, 0xe0, 0x24,
                0x3e, 0x11, 0xe0, 0x25, 0x3e, 0x80, 0xe0, 0x11,
                0x3e, 0xf0, 0xe0, 0x12, 0x3e, 0x87, 0xe0, 0x14, 0x18, 0xfe,
            ).forEachIndexed { i, byte -> this[0x100 + i] = byte.toByte() }
        }
        val screen = IntArray(256 * 224)
        val samples = ShortArray(4096)
        fun frame(speed: Int, skip: Boolean, mute: Boolean = false): Int {
            val rate = playbackAudioSpeed(speed, 100, mute)
            if (skip) assertTrue(bridge.advanceFrame(handle, rate))
            else assertTrue(bridge.runFrame(handle, screen, rate) > 0)
            val count = bridge.drainAudio(handle, samples)
            if (count > 0) assertTrue((0 until count * 2).any { samples[it] != 0.toShort() })
            return count
        }
        try {
            assertTrue(bridge.loadRom(handle, rom))
            frame(100, false)
            val normal = frame(100, false)
            assertTrue(normal in 730..745)
            assertEquals(normal.toDouble(), frame(200, true) * 2.0, 2.0)
            assertEquals(normal.toDouble(), frame(400, false) * 4.0, 4.0)
            assertEquals(0, frame(200, true, mute = true))
            assertEquals(0, frame(0, false, mute = true))
            assertTrue(frame(0, false) > 0)
            assertEquals(normal.toDouble(), frame(100, true, mute = true).toDouble(), 1.0)
        } finally {
            bridge.discard(handle)
        }
    }
}
