package com.example.vibeemua

import org.junit.Assert.*
import org.junit.Test

class PlayerOptionsTest {
    @Test fun hardcoreDisablesSlowdownWithoutOverwritingSavedSpeed() {
        assertEquals(100, 1.allowedSpeed(true))
        assertEquals(100, 99.allowedSpeed(true))
        assertEquals(0, 0.allowedSpeed(true))
        assertEquals(25, 25.allowedSpeed(false))
        val slow = AppOptions(speedPercent = 25, fastForward = 400)
        for (held in listOf(true, false)) {
            assertEquals(100, slow.playbackSpeed(boost = false, slow = held, hardcore = true))
            assertEquals(400, slow.playbackSpeed(boost = true, slow = held, hardcore = true))
        }
        assertEquals(25, slow.playbackSpeed(boost = false, slow = false))
        assertEquals(150, slow.copy(speedPercent = 150).playbackSpeed(false, true, hardcore = true))
        assertEquals(0, slow.copy(fastForward = 0).playbackSpeed(true, true, hardcore = true))
    }

    @Test fun fastAudioTracksManualTemporaryAndUnlimitedSpeeds() {
        val options = AppOptions()
        assertEquals(FastForwardAudio.KeepPitch, options.fastForwardAudio)
        for (mode in FastForwardAudio.entries) {
            for (speed in listOf(101, 150, 200, 400, 800, 0)) {
                assertEquals(if (mode == FastForwardAudio.Mute) -1 else speed,
                    playbackAudioSpeed(speed, 50, mode))
                assertEquals(-1, playbackAudioSpeed(speed, 0, mode))
            }
            assertEquals(100, playbackAudioSpeed(100, 20, mode))
            assertEquals(-1, playbackAudioSpeed(50, 20, mode))
        }
    }

    @Test fun libraryPreviewUsesTheSampleCartridgesBorderBeforeOpeningAGame() {
        val options = AppOptions(integerScale = true)
        for (mode in EmulationMode.entries) {
            val sample = options.copy(emulationMode = mode, showSgbBorder = true)
            val expected = when (mode) {
                EmulationMode.Auto, EmulationMode.AutoPreferCgb, EmulationMode.ForceDmg,
                EmulationMode.ForceMgb, EmulationMode.ForceCgb, EmulationMode.ForceAgb0,
                EmulationMode.ForceAgb -> FrameSize(160, 144)
                else -> FrameSize(256, 224)
            }
            assertEquals(mode.label, expected, sample.sampleFrame())
            assertEquals(FrameSize(160, 144), sample.copy(showSgbBorder = false).sampleFrame())
        }
    }

    @Test fun temporarySlowMotionHalvesTheChosenRateWithoutOverwritingIt() {
        val options = AppOptions(speedPercent = 150, fastForward = 0)
        assertEquals(75, options.playbackSpeed(boost = false, slow = true))
        assertEquals(0, options.playbackSpeed(boost = true, slow = true))
        assertEquals(150, options.playbackSpeed(boost = false, slow = false))
        assertEquals(1, options.copy(speedPercent = 1).playbackSpeed(boost = false, slow = true))
    }

    @Test fun slowDownUsesTheChosenFractionAndNeverOverridesBoostOrHardcore() {
        val options = AppOptions(speedPercent = 150, slowDownPercent = 25, fastForward = 300)
        assertEquals(37, options.playbackSpeed(false, true))
        assertEquals(150, options.playbackSpeed(false, false))
        assertEquals(150, options.playbackSpeed(false, true, hardcore = true))
        assertEquals(300, options.playbackSpeed(true, true))
        assertEquals(1, options.copy(speedPercent = 1).playbackSpeed(false, true))
        assertEquals(396, options.copy(speedPercent = 400, slowDownPercent = 99).playbackSpeed(false, true))
    }

    @Test fun revisionsUseTheHistoricalAndroidDefaultsAndStableLabels() {
        val defaults = AppOptions().revisions
        assertEquals(HardwareRevisions(3, 5), defaults)
        assertEquals(listOf("0", "A", "B", "C", "D", "E"), (0..5).map { HardwareRevisions.label(it) })
        for (dmg in 0..3) for (cgb in 0..5) {
            assertEquals(dmg, HardwareRevisions(dmg, cgb).dmg)
            assertEquals(cgb, HardwareRevisions(dmg, cgb).cgb)
        }
        for (invalid in listOf(-1, 4)) assertTrue(runCatching { defaults.copy(dmg = invalid) }.isFailure)
        for (invalid in listOf(-1, 6)) assertTrue(runCatching { defaults.copy(cgb = invalid) }.isFailure)
    }

    @Test fun onlyExactValidPortsAndHostsCanConnect() {
        assertEquals(LinkEndpoint("", 5000), AppOptions().link)
        assertEquals(1, portNumber(" 1 "))
        assertEquals(65535, portNumber("65535"))
        listOf("", "0", "65536", "655351", "10.1", "1a2", "+1", "9".repeat(50)).forEach {
            assertNull(it, portNumber(it))
        }
        for (host in listOf("", "a b", "host\nname", "a".repeat(254), "ä".repeat(127))) {
            assertFalse(LinkEndpoint(host).canConnect)
        }
        assertFalse(LinkEndpoint("localhost", 0).canConnect)
        for (host in listOf("localhost", "192.0.2.1", "[2001:db8::4]", "::1")) {
            assertTrue(LinkEndpoint(host).canConnect)
        }
    }

    @Test fun theCableNamesItsCurrentActionAndWhoPaused() {
        val attempt = LinkStatus(active = true)
        assertEquals("Cancel connection", attempt.stopLabel)
        assertEquals("Stop listening", attempt.copy(listeningPort = 5000).stopLabel)
        assertEquals("Connected", attempt.copy(connected = true).label)
        val waiting = attempt.copy(connected = true, peerPaused = true)
        assertEquals("Partner paused", waiting.label)
        assertEquals("Disconnect", waiting.stopLabel)
        assertEquals("Link failed", LinkStatus(problem = "Busy").label)
        val host = attempt.copy(connected = true, listeningPort = 5001, player = 1)
        assertEquals("Player 1 · Lobby", host.label)
        assertEquals("Close room", host.stopLabel)
        val guest = host.copy(player = 4, listeningPort = 0, playing = true)
        assertEquals("Player 4 · In game", guest.label)
        assertEquals("Leave room", guest.stopLabel)
        assertEquals("Room paused", guest.copy(peerPaused = true).label)
        assertEquals(5001, AppOptions().room.port)
        assertNull(AppOptions(serialPeripheral = SerialPeripheral.FourPlayer).attachment)
    }

    @Test fun fittingPreservesTheScreenAndLetterboxesAtWholePixels() {
        val lcd = FrameSize(160, 144)
        assertEquals(DisplayBounds(0, 50, 1000, 900), lcd.fit(1000, 1000, false))
        assertEquals(DisplayBounds(20, 68, 960, 864), lcd.fit(1000, 1000, true))
        assertEquals(DisplayBounds(0, 4, 80, 72), lcd.fit(80, 80, true))
        assertEquals(DisplayBounds(88, 2, 1024, 896), FrameSize(256, 224).fit(1200, 900, true))
    }

    @Test fun monoUsesBothChannelsAndLeavesAnUnwrittenTailAlone() {
        val sound = shortArrayOf(Short.MIN_VALUE, Short.MAX_VALUE, 100, 50, 22, 44)
        scaleStereo(sound, 4, 80, true)
        assertArrayEquals(shortArrayOf(0, 0, 60, 60, 22, 44), sound)
        scaleStereo(sound, sound.size, 50, false)
        assertArrayEquals(shortArrayOf(0, 0, 30, 30, 11, 22), sound)
    }

    @Test fun swappingBindingsPreservesOtherDeviceAndActions() {
        val keys = InputAction.entries.associateWith { 10 + it.ordinal }
        val pads = InputAction.entries.associateWith { 40 + it.ordinal }
        val original = InputMappings(keys, pads)
        assertEquals(InputAction.Right, original.conflicting(InputAction.Start, false, 13))
        val remapped = original.assign(InputAction.Start, false, 13)
        assertEquals(pads, remapped.controller)
        assertEquals(keys[InputAction.Start], remapped.keyboard[InputAction.Right])
        assertEquals(13, remapped.keyboard[InputAction.Start])
        assertEquals(keys.size, remapped.keyboard.values.distinct().size)
        assertNull(remapped.conflicting(InputAction.Start, false, 13))
        assertEquals(70, remapped.assign(InputAction.A, true, 70).controller[InputAction.A])
    }

    @Test fun filterPreservesFavoriteAndRecencySemantics() {
        fun game(name: String, favorite: Boolean = false, last: Long? = null) =
            LibraryGame(GameInstance(id = name, nickname = name, romDisplayName = "filename-$name.gb",
                createdAtMillis = 25, favorite = favorite, lastPlayedMillis = last), false, false)
        val games = listOf(game("Arcade"), game("zebra", true, 50), game("Cloudrise", true, 100))
        assertEquals("Cloudrise", games.filtered("", false, LibraryOrder.Played).first().game.nickname)
        assertEquals("zebra", games.filtered(" filename-Z ", true, LibraryOrder.Added).single().game.nickname)
        assertEquals(listOf("Arcade", "Cloudrise", "zebra"), games.filtered("", false, LibraryOrder.Name).map { it.game.nickname })
        assertTrue(games.filtered("Arcade", true, LibraryOrder.Played).isEmpty())
    }
}
