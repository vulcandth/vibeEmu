package com.example.vibeemua

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.*
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import com.example.vibeemua.ui.theme.VibeEmuATheme
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class PlayerControlsTest {
    @get:Rule val ui = createComposeRule()

    @Test fun boostTapsHoldAndCancellationUseTouchTimeDuringAnUnlock() {
        var boost by mutableStateOf(false)
        val touch = TouchInput()
        ui.setContent {
            VibeEmuATheme {
                PlayerLayout("Test", FrameSize(160, 144), touch, TouchStyle(), true, true,
                    {}, boost, { boost = it }, 100, unlock = AchievementUnlock("First", 5, "")) { Box(it) }
            }
        }
        val button = ui.onNodeWithContentDescription("Fast-forward")
        button.performTouchInput { click() }
        ui.runOnIdle { assertTrue(boost) }
        // Dispatch both events in one batch, with a long press in event time.
        button.performTouchInput { down(center); advanceEventTime(350L); up() }
        ui.runOnIdle { assertTrue(boost) }
        button.performTouchInput { click() }
        ui.runOnIdle { assertFalse(boost) }
        button.performTouchInput { down(center) }
        ui.runOnIdle { assertTrue(boost) }
        button.performTouchInput { cancel() }
        ui.runOnIdle { assertFalse(boost) }
        button.performTouchInput { down(center); advanceEventTime(350L); up() }
        ui.runOnIdle { assertFalse(boost) }
    }

    @Test fun switchingLayoutsReleasesLatchedButtonsAndKeepsShortcutsInertWhenDisabled() {
        val layout = PadLayout(mapOf(
            Control.Screen to ControlSpec(Offset(.5f, .4f), scale = 60f),
            Control.FastForward to ControlSpec(Offset(.9f, .6f)),
            Control.TurboA to ControlSpec(Offset(.23f, .8f), toggle = true),
            Control.TurboB to ControlSpec(Offset(.5f, .8f), rate = 12),
            Control.QuickSave to ControlSpec(Offset(.8f, .8f)),
        ))
        val touch = TouchInput()
        var boost by mutableStateOf(false)
        var keys by mutableStateOf(layout)
        var pressed: Control? = null
        ui.setContent {
            VibeEmuATheme {
                PlayerLayout("Test", FrameSize(160, 144), touch,
                    TouchStyle(customPortrait = keys, customLandscape = keys), true, true, {},
                    boost, { boost = it }, null, quickSave = false, onQuick = { pressed = it }) { Box(it) }
            }
        }
        ui.onNodeWithContentDescription("Quick save").assertIsNotEnabled().performTouchInput { click() }
        ui.onNodeWithContentDescription("Fast-forward").performTouchInput { click() }
        ui.onNodeWithContentDescription("Turbo A").performTouchInput { click() }
        val b = ui.onNodeWithContentDescription("Turbo B")
        b.performTouchInput { down(center) }
        ui.runOnIdle { assertEquals(12, touch.turboB) }
        b.performTouchInput { cancel() }
        ui.runOnIdle {
            assertNull(pressed)
            assertTrue(boost)
            assertEquals(8, touch.turboA)
            assertEquals(0, touch.turboB)
            keys = layout.without(setOf(Control.FastForward, Control.TurboA))
        }
        ui.onNodeWithContentDescription("Fast-forward").assertDoesNotExist()
        ui.runOnIdle {
            assertFalse(boost)
            assertEquals(0, touch.turboA)
        }
    }

    @Test fun longPrintPreviewKeepsAllRowsIncludingTheLastShortStrip() {
        val roll = Bitmap.createBitmap(160, 4608, Bitmap.Config.ARGB_8888)
        roll.setPixel(0, 2047, Color.RED)
        roll.setPixel(0, 2048, Color.GREEN)
        roll.setPixel(159, 4607, Color.BLUE)
        val strips = roll.previewStrips()
        assertEquals(listOf(2048, 2048, 512), strips.map { it.height })
        assertEquals(Color.RED, strips.first().getPixel(0, 2047))
        assertEquals(Color.GREEN, strips[1].getPixel(0, 0))
        assertEquals(Color.BLUE, strips.last().getPixel(159, 511))
        assertSame(strips.first(), strips.first().previewStrips().single())
    }

    @Test fun separateLayoutAndInputSettingsAndTestTheDefaultRollWithoutAGame() {
        var options by mutableStateOf(AppOptions())
        ui.setContent {
            VibeEmuATheme(true) {
                OptionsScreen(options, { options = it }, {}, emptyList(), false, {})
            }
        }
        ui.onNodeWithText("Controls").performScrollTo().performClick()
        ui.onNodeWithText("Haptic feedback").performScrollTo().performClick().assertIsOff()
        ui.onNodeWithText("Swap sides").assertDoesNotExist()
        ui.onNodeWithContentDescription("Size").assertDoesNotExist()
        ui.onNodeWithText("Edit layout").performScrollTo().performClick()
        ui.onNodeWithContentDescription("Test layout").performClick()
        ui.onNodeWithTag("touch-actions").performTouchInput { down(center) }
        ui.onAllNodes(hasStateDescription("Pressed")).assertCountEquals(2)
        ui.onNodeWithTag("touch-actions").performTouchInput { cancel() }
        ui.onAllNodes(hasStateDescription("Pressed")).assertCountEquals(0)
        ui.onNodeWithText("Done testing").performClick()
        ui.onNodeWithContentDescription("Apply").performClick()
        ui.runOnIdle { assertEquals(TouchStyle(haptics = false), options.touch) }
    }

    @Test fun tuneDiagonalsInPreviewAndTryTheResultWithoutAGame() {
        var options by mutableStateOf(AppOptions())
        ui.setContent {
            VibeEmuATheme {
                OptionsScreen(options, { options = it }, {}, emptyList(), false, {})
            }
        }
        ui.onNodeWithText("Controls").performScrollTo().performClick()
        ui.onNodeWithTag("touch-zones").performScrollTo()
        val slider = ui.onNodeWithContentDescription("D-pad diagonals")
        fun setWidth(value: Int) {
            slider.performScrollTo().performSemanticsAction(SemanticsActions.SetProgress) { it(value.toFloat()) }
            ui.runOnIdle { assertEquals(value, options.touch.diagonal) }
        }
        fun press(x: Float, y: Float, count: Int, tag: String = "touch-zones") {
            val pad = ui.onNodeWithTag(tag)
            pad.performTouchInput { down(Offset(width * x, height * y)) }
            ui.onAllNodes(hasStateDescription("Pressed")).assertCountEquals(count)
            pad.performTouchInput { up() }
        }
        press(.9f, .7f, 2)
        setWidth(20)
        press(.9f, .7f, 1)
        press(.9f, .9f, 2)
        setWidth(0)
        ui.onNodeWithText("Four-way").assertIsDisplayed()
        ui.onNodeWithText("Edit layout").performScrollTo().performClick()
        ui.onNodeWithContentDescription("Test layout").performClick()
        press(.9f, .9f, 1, "touch-dpad")
        val pad = ui.onNodeWithTag("touch-dpad")
        pad.performTouchInput {
            down(0, Offset(width * .9f, height * .5f))
            down(1, Offset(width * .5f, height * .1f))
        }
        ui.onAllNodes(hasStateDescription("Pressed")).assertCountEquals(1)
        pad.performTouchInput { cancel() }
        ui.onAllNodes(hasStateDescription("Pressed")).assertCountEquals(0)
        ui.onNodeWithText("Done testing").performClick()
        ui.onNodeWithContentDescription("Cancel").performClick()
        setWidth(DEFAULT_DIAGONAL)
    }

    @Test fun validateAdapterWithoutOpeningAnActiveConnection() {
        val native = NativeBridge()
        assertEquals("", native.validateMobile(MobileSettings().json()))
        assertEquals("", native.validateMobile(MobileSettings(relay = "[2001:db8::1]:3000").json()))
        assertTrue(native.validateMobile(MobileSettings(dns1 = "domain.invalid").json())!!.contains("primary DNS"))
        assertTrue(native.validateMobile(MobileSettings(port = 0).json())!!.contains("port"))
        assertTrue(native.validateMobile(MobileSettings(device = "unknown").json())!!.isNotBlank())
    }

    @Test fun screenshotShareFileContainsTheChosenPixelsAndBorder() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val full = Bitmap.createBitmap(256, 224, Bitmap.Config.ARGB_8888).apply {
            eraseColor(Color.BLUE)
            setPixel(48, 40, Color.YELLOW)
            setPixel(207, 183, Color.GREEN)
        }
        val area = screenshot(full, border = false, filtered = false, ScreenFilter.Scanlines)
        assertEquals(160, area.width)
        assertEquals(144, area.height)
        assertEquals(Color.YELLOW, area.getPixel(0, 0))
        assertEquals(Color.GREEN, area.getPixel(159, 143))
        assertEquals(full, screenshot(full, true, false, ScreenFilter.Grid))
        val large = screenshot(full, border = true, filtered = true, ScreenFilter.Grid)
        assertEquals(1024, large.width)
        assertEquals(896, large.height)
        val uri = large.shareUri(context)
        assertEquals("content", uri.scheme)
        assertEquals("image/png", context.contentResolver.getType(uri))
        try {
            val decoded = context.openDocument(uri).use { BitmapFactory.decodeStream(it) }!!
            assertTrue(large.sameAs(decoded))
        } finally { context.contentResolver.delete(uri, null, null) }
    }
}
