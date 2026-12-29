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
                0x3e, 0xf0, 0xe0, 0x12, 0x3e, 0x00, 0xe0, 0x13,
                0x3e, 0x87, 0xe0, 0x14, 0x18, 0xfe,
            ).forEachIndexed { i, byte -> this[0x100 + i] = byte.toByte() }
        }
        val screen = IntArray(256 * 224)
        val samples = ShortArray(4096)
        fun frame(speed: Int, skip: Boolean, mode: FastForwardAudio = FastForwardAudio.KeepPitch): Int {
            val rate = playbackAudioSpeed(speed, 100, mode)
            if (skip) assertTrue(bridge.advanceFrame(handle, rate, mode.nativeId))
            else assertTrue(bridge.runFrame(handle, screen, rate, mode.nativeId) > 0)
            val count = bridge.drainAudio(handle, samples)
            if (count > 0) assertTrue((0 until count * 2).any { samples[it] != 0.toShort() })
            return count
        }
        fun pitch(speed: Int, mode: FastForwardAudio): Double {
            var previous = 0
            var cycles = 0
            var frames = 0
            repeat(12) {
                val count = frame(speed, it % 2 == 0, mode)
                for (index in 0 until count) {
                    val sample = samples[index * 2].toInt()
                    if (previous < 0 && sample >= 0) ++cycles
                    previous = sample
                }
                frames += count
            }
            assertTrue(frames > 0)
            return 44100.0 * cycles / frames
        }
        try {
            assertTrue(bridge.loadRom(handle, rom))
            frame(100, false)
            val normal = frame(100, false)
            assertTrue(normal in 730..745)
            assertEquals(normal.toDouble(), frame(200, true, FastForwardAudio.SpeedUp) * 2.0, 2.0)
            assertEquals(normal.toDouble(), frame(400, false, FastForwardAudio.SpeedUp) * 4.0, 4.0)
            assertEquals(0, frame(200, true, FastForwardAudio.Mute))
            assertEquals(0, frame(0, false, FastForwardAudio.Mute))
            assertTrue(frame(0, false, FastForwardAudio.SpeedUp) > 0)
            assertEquals(normal.toDouble(), frame(100, true, FastForwardAudio.Mute).toDouble(), 1.0)
            // Both paths must keep the original 512 Hz pulse in tune.
            assertEquals(512.0, pitch(100, FastForwardAudio.KeepPitch), 12.0)
            assertEquals(512.0, pitch(200, FastForwardAudio.KeepPitch), 16.0)
            assertEquals(512.0, pitch(0, FastForwardAudio.KeepPitch), 24.0)
        } finally {
            bridge.discard(handle)
        }
    }
}
