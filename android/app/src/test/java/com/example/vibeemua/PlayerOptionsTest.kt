package com.example.vibeemua

import org.junit.Assert.*
import org.junit.Test

class PlayerOptionsTest {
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
                createdAtMillis = 25, favorite = favorite, lastPlayedMillis = last), null, false)
        val games = listOf(game("Arcade"), game("zebra", true, 50), game("Cloudrise", true, 100))
        assertEquals("Cloudrise", games.filtered("", false, LibraryOrder.Played).first().game.nickname)
        assertEquals("zebra", games.filtered(" filename-Z ", true, LibraryOrder.Added).single().game.nickname)
        assertEquals(listOf("Arcade", "Cloudrise", "zebra"), games.filtered("", false, LibraryOrder.Name).map { it.game.nickname })
        assertTrue(games.filtered("Arcade", true, LibraryOrder.Played).isEmpty())
    }
}
