package com.example.vibeemua

import android.hardware.SensorManager
import android.view.Surface
import org.junit.Assert.*
import org.junit.Test

class PlayerInputTest {
    @Test fun speedReadoutChangesImmediatelyAndOnlyUsesMeasurementsForTheCurrentRate() {
        val normal = SpeedSample(100, 99)
        assertEquals(400, normal.forTarget(400))
        assertEquals(400, SpeedSample(400).forTarget(400))
        val fast = SpeedSample(400, 361)
        assertEquals(361, fast.forTarget(400))
        assertEquals(100, fast.forTarget(100))
        assertEquals(50, fast.forTarget(50))
        assertEquals(0, fast.forTarget(0))
        assertEquals(872, SpeedSample(0, 872).forTarget(0))
    }

    @Test fun accelerometerTiltFollowsTheDisplayInEveryOrientation() {
        val g = SensorManager.GRAVITY_EARTH
        // The right edge is down with the bottom edge tipped up.
        for ((rotation, axes) in listOf(
            Surface.ROTATION_0 to (-g to -g / 2),
            Surface.ROTATION_90 to (-g / 2 to g),
            Surface.ROTATION_180 to (g to g / 2),
            Surface.ROTATION_270 to (g / 2 to -g),
        )) {
            assertEquals(TiltSample(1f, -0.5f), screenTilt(axes.first, axes.second, rotation))
        }
    }

    @Test fun duplicatesAndTurboReleaseIndependently() {
        val touch = TouchInput()
        touch.update(Control.A, 0x10)
        touch.update(Control.ExtraA, 0x10)
        touch.update(Control.A, 0)
        assertEquals(0x10, touch.buttons)
        touch.turbo(Control.TurboB, 12)
        touch.directions = 4
        assertEquals(0x14, touch.mask)
        touch.release()
        assertEquals(0, touch.turboB)
        touch.update(Control.Start, 0x80)
        assertEquals(0x80, touch.mask)
    }

    @Test fun eachRateProducesOnePressPerPeriodEvenWithUnrelatedInputChanges() {
        for (hz in 2..15) {
            val input = FrameButtons()
            input.set(0, hz, 0)
            assertEquals(0x10, input.mask)
            var starts = 1
            repeat(59) { n ->
                val changed = input.advance(16_742_706)
                if (changed && input.mask and 0x10 != 0) starts++
                input.set(if (n % 2 == 0) 4 else 0, hz, 0)
            }
            assertEquals(hz, starts)
        }
    }

    @Test fun holdingAnOrdinaryKeyOverridesTheGapsAndNewPressesAreImmediate() {
        val input = FrameButtons()
        input.set(0, 8, 4)
        assertEquals(0x30, input.mask)
        assertTrue(input.advance(65_000_000))
        assertEquals(0x20, input.mask)
        input.set(0x10, 8, 4)
        assertEquals(0x30, input.mask)
        input.set(0, 8, 4)
        assertEquals(0x20, input.mask)
        input.set(0, 0, 0)
        assertEquals(0, input.mask)
        assertFalse(input.advance(65_000_000))
        input.set(0, 8, 0)
        assertEquals(0x10, input.mask)
    }
}
