package com.example.vibeemua

import org.junit.Assert.*
import org.junit.Test

class HardwareOptionsTest {
    @Test fun keyboardArrowKeysDoNotHideTouchControls() {
        val keyboardDpad = android.view.InputDevice.SOURCE_KEYBOARD or android.view.InputDevice.SOURCE_DPAD
        assertFalse(isGameControllerSources(keyboardDpad, true))
        assertTrue(isGameControllerSources(android.view.InputDevice.SOURCE_DPAD, false))
        assertTrue(isGameControllerSources(keyboardDpad or android.view.InputDevice.SOURCE_GAMEPAD, true))
        assertTrue(isGameControllerSources(android.view.InputDevice.SOURCE_JOYSTICK, false))
    }
    @Test fun oppositeDirectionsAreNeutralButOtherButtonsRemainPressed() {
        for (buttons in 0..255) {
            val result = playableMask(buttons)
            assertEquals(buttons and 0xf0, result and 0xf0)
            assertFalse(result and 3 == 3)
            assertFalse(result and 12 == 12)
            assertEquals(result, playableMask(result))
        }
        assertEquals(0x95, playableMask(0x95))
    }

    @Test fun newPreferencesHaveConservativeDefaults() {
        val options = AppOptions()
        assertEquals(100, options.volume)
        assertEquals(100, options.speedPercent)
        assertTrue(options.soundEnabled)
        assertTrue(options.saveSession)
        assertTrue(options.keepClockRunningOnLoad)
        assertFalse(options.mono)
        assertTrue(options.hideTouchWithController)
        assertEquals(EmulationMode.Auto, options.emulationMode)
        assertTrue(options.enabledBootRoms.isEmpty())
    }

    @Test fun persistedIdsAndBootFilesRemainCompatible() {
        assertEquals(0, EmulationMode.Auto.nativeId)
        assertEquals(1, EmulationMode.ForceDmg.nativeId)
        assertEquals(2, EmulationMode.ForceCgb.nativeId)
        assertEquals(12, EmulationMode.entries.map { it.nativeId }.distinct().size)
        assertEquals("bootrom_dmg.bin", BootRomMode.Dmg.fileName)
        assertEquals("bootrom_cgb.bin", BootRomMode.Cgb.fileName)
        assertEquals("dmg_bootrom_enabled", BootRomMode.Dmg.preferenceKey)
        assertEquals("cgb_bootrom_enabled", BootRomMode.Cgb.preferenceKey)
        assertEquals(3, BootRomMode.Sgb.nativeId)
        assertEquals(1, BootRomMode.Cgb.nativeId)
    }

    @Test fun bootSizesDistinguishColorAndMonochromeImages() {
        for (mode in BootRomMode.entries) {
            assertEquals(!mode.color, mode.acceptsSize(256))
            assertEquals(mode.color, mode.acceptsSize(2048))
            assertEquals(mode.color, mode.acceptsSize(2304))
            assertFalse(mode.acceptsSize(0))
            assertFalse(mode.acceptsSize(512))
        }
    }

    @Test fun nativeDimensionsOnlyAcceptSupportedFrames() {
        assertEquals(FrameSize(160, 144), FrameSize.fromPacked((160 shl 16) or 144))
        assertEquals(FrameSize(256, 224), FrameSize.fromPacked((256 shl 16) or 224))
        assertNull(FrameSize.fromPacked(0))
        assertNull(FrameSize.fromPacked(-1))
        assertNull(FrameSize.fromPacked((256 shl 16) or 144))
        assertEquals(256f / 224f, FrameSize(256, 224).aspect)
        assertTrue(FrameSize.MAX_PIXELS >= 256 * 224)
    }

    @Test fun rumbleFollowsTheActivePadOrTheFirstSgbPlayer() {
        val slots = ControllerSlots()
        assertNull(slots.rumbleDevice(false))
        slots.assign(10)
        slots.assign(11)
        assertEquals(10, slots.rumbleDevice(false))
        slots.setButton(11, 16, true)
        slots.setDirections(10, 0)
        assertEquals(11, slots.rumbleDevice(false))
        assertEquals(10, slots.rumbleDevice(true))
        slots.setDirections(10, 2)
        slots.setButton(11, 16, false)
        assertEquals(10, slots.rumbleDevice(false))
        slots.remove(10)
        assertNull(slots.rumbleDevice(true))
        assertEquals(11, slots.rumbleDevice(false))
    }

    @Test fun rumbleRenewsBoundedPulsesAndOnlyStopsItsOwnMotor() {
        val sent = mutableListOf<Int>()
        val player = RumblePlayer { sent.add(it) }
        player.stop()
        player.update(0, 0)
        assertTrue(sent.isEmpty())
        player.update(1, 1)
        player.update(32768, 10) // rate limit changes
        player.update(32768, 34)
        player.update(32768, 90)
        player.update(32768, 140) // refresh before expiry
        player.update(0, 141) // stop without waiting for the next refresh
        player.update(65535, 143)
        player.stop()
        player.stop()
        assertEquals(listOf(1, 128, 128, 0, 255, 0), sent)
    }

    @Test fun controllerDisconnectDoesNotRenumberOtherPlayers() {
        val slots = ControllerSlots()
        for (id in 10..13) assertEquals(id - 10, slots.assign(id))
        assertEquals(-1, slots.assign(14))
        slots.setButton(11, 0x10, true)
        slots.setButton(12, 0x20, true)
        slots.remove(11)
        assertEquals(listOf(10, null, 12, 13), slots.deviceIds())
        assertEquals(listOf(0, 0, 0x20, 0), slots.pressedMasks())
        assertEquals(1, slots.assign(14))
        assertEquals(0, slots.pressedMasks()[1])
    }

    @Test fun analogAndButtonDirectionsDoNotReleaseEachOther() {
        val slots = ControllerSlots()
        slots.setButton(20, 0x01, true)
        slots.setButton(20, 0x10, true)
        slots.setDirections(20, 0x04)
        assertEquals(0x15, slots.pressedMasks()[0])
        slots.setDirections(20, 0)
        assertEquals(0x11, slots.pressedMasks()[0])
        slots.setButton(20, 0x01, false)
        assertEquals(0x10, slots.pressedMasks()[0])
        slots.releaseButtons()
        assertEquals(listOf(0, 0, 0, 0), slots.pressedMasks())
        assertEquals(0, slots.assign(20))
    }
}
