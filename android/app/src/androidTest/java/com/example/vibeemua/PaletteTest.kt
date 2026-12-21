package com.example.vibeemua

import android.content.Context
import android.content.ContextWrapper
import android.content.SharedPreferences
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.*
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class PaletteTest {
    @get:Rule val compose = createComposeRule()
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test fun legacyNeutralAndCustomChoicesSurviveReopening() {
        val key = "test-palette-${System.nanoTime()}"
        val isolated = object : ContextWrapper(context) {
            override fun getSharedPreferences(name: String, mode: Int): SharedPreferences =
                context.getSharedPreferences(key, Context.MODE_PRIVATE)
        }
        try {
            context.getSharedPreferences(key, Context.MODE_PRIVATE).edit().putBoolean("dmg_neutral_palette", true).apply()
            val repo = OptionsRepository(isolated)
            val initial = repo.load()
            assertEquals(PaletteChoice.LcdGreen, initial.dmgPalette.choice)
            assertArrayEquals(intArrayOf(0xe0f8d0, 0x88c070, 0x346856, 0x081820), initial.dmgPalette.colors())
            val custom = DmgPalette(PaletteChoice.Custom, listOf(0xffffff, 0xff2277, 0x993355, 0))
            repo.save(initial.copy(dmgPalette = custom, revisions = HardwareRevisions(0, 4)))
            val loaded = OptionsRepository(isolated).load()
            assertEquals(HardwareRevisions(0, 4), loaded.revisions)
            assertEquals(custom, loaded.dmgPalette)
            repo.save(loaded.copy(dmgPalette = custom.copy(choice = PaletteChoice.Greyscale)))
            assertEquals(custom.custom, OptionsRepository(isolated).load().dmgPalette.custom)
        } finally {
            context.deleteSharedPreferences(key)
        }
    }

    @Test fun previewUsesEveryShadeAndInvalidJniColorsAreRejected() {
        val sample = runBlocking { paletteSample(context) }
        assertEquals(160 * 144, sample.size)
        assertEquals(setOf(0, 1, 2, 3), sample.map { it.toInt() }.toSet())
        val native = NativeBridge()
        assertNull(native.dmgPalette(777, 0, 0))
        assertNull(native.dmgPalette(-1, -1, 0))
        assertArrayEquals(intArrayOf(0xffe8b0, 0xf48b79, 0x7c5c94, 0x142749), DmgPalette(PaletteChoice.Sunset).colors())
        val handle = native.create(EmulationMode.ForceDmg.nativeId)
        try {
            assertTrue(handle != 0L)
            assertFalse(native.setRevisions(handle, 4, 0))
            assertFalse(native.setRevisions(handle, 0, -1))
            assertFalse(native.setDmgPalette(handle, intArrayOf(0)))
            assertFalse(native.setDmgPalette(handle, intArrayOf(1, 2, 3, 0x1000000)))
            assertTrue(native.setDmgPalette(handle, intArrayOf(1, 2, 3, 4)))
        } finally { native.discard(handle) }
    }

    @Test fun editByHexAndSliderBlendCancelAndReopen() {
        var options by mutableStateOf(AppOptions())
        compose.setContent {
            MaterialTheme { OptionsScreen(options, { options = it }, {}, emptyList(), false, {}) }
        }
        fun tap(label: String) = compose.onNodeWithText(label).performScrollTo().performClick()
        tap("Video & Colors")
        tap("Edit colors")
        compose.waitUntil(15_000) {
            compose.onAllNodesWithContentDescription("Cloudrise preview").fetchSemanticsNodes().isNotEmpty()
        }
        fun shade(i: Int) = compose.onNodeWithTag("shade-$i").performScrollTo().performClick()
        val hex = compose.onNodeWithTag("shade-hex")
        hex.performTextReplacement("123")
        compose.onNodeWithText("Apply").assertIsNotEnabled()
        hex.performTextReplacement("#FFFFFF")
        shade(3)
        hex.performTextReplacement("000000")
        tap("Blend middle shades")
        shade(1)
        hex.assertTextContains("AAAAAA")
        compose.onNodeWithContentDescription("Green").performScrollTo()
            .performSemanticsAction(SemanticsActions.SetProgress) { it(68f) }
        hex.assertTextContains("AA44AA")
        compose.onNodeWithText("Apply").assertIsEnabled().performClick()
        val custom = DmgPalette(PaletteChoice.Custom, listOf(0xffffff, 0xaa44aa, 0x555555, 0))
        compose.runOnIdle { assertEquals(custom, options.dmgPalette) }
        tap("Palette")
        tap("LCD green")
        tap("Edit colors")
        compose.onNodeWithTag("shade-hex").performTextReplacement("ff0000")
        compose.onNode(hasContentDescription("Back") and hasAnyAncestor(isDialog())).performClick()
        compose.runOnIdle { assertEquals(PaletteChoice.LcdGreen, options.dmgPalette.choice) }
        tap("Palette")
        tap("Custom")
        compose.runOnIdle { assertEquals(custom, options.dmgPalette) }
    }
}
