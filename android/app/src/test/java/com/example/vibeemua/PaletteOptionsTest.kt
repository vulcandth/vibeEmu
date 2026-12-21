package com.example.vibeemua

import org.junit.Assert.*
import org.junit.Test

class PaletteOptionsTest {
    @Test fun pastedHexAndSavedCustomColorsRoundTrip() {
        assertEquals(0x00ffaa, DmgPalette.parse(" #00ffAa  "))
        assertEquals("00FFAA", DmgPalette.hex(0xffaa))
        for (bad in listOf("", "123", "＃FFF", "#11223344", "12345g", "+12345", "-00000", "0x0123")) {
            assertNull(bad, DmgPalette.parse(bad))
        }
        val custom = DmgPalette(PaletteChoice.Custom, listOf(0xffffff, 0x00ffaa, 0x555555, 0))
        val classic = custom.copy(choice = PaletteChoice.Classic)
        assertEquals("FFFFFF 00FFAA 555555 000000", classic.encoded())
        assertEquals(custom, DmgPalette.fromSettings(PaletteChoice.Custom, classic.encoded()))
    }

    @Test fun badSettingsCannotBecomePartiallyAppliedColors() {
        for (text in listOf(null, "", "bad", "ffffff 000000", "000000 ff00aa --aaaa 000000")) {
            assertEquals(DmgPalette(), DmgPalette.fromSettings(PaletteChoice.Custom, text))
            assertEquals(DmgPalette(PaletteChoice.LcdGreen), DmgPalette.fromSettings(PaletteChoice.LcdGreen, text))
        }
        for (custom in listOf(listOf(0), listOf(0, 0, 0, -1), listOf(0, 0, 0, 0x1000000))) {
            assertTrue(runCatching { DmgPalette(PaletteChoice.Custom, custom) }.isFailure)
        }
    }
}
