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

    @Test fun clockAndCustomSlowDownAreIndependentOfNormalSpeedAndFastForward() {
        var options by mutableStateOf(AppOptions(speedPercent = 150, fastForward = 300))
        ui.setContent { VibeEmuATheme { OptionsScreen(options, { options = it }, {}, emptyList(), false, {}) } }
        ui.onNode(hasText("General") and hasClickAction()).performScrollTo().performClick()
        ui.onNodeWithText("Keep clock running on load").performScrollTo().assertIsOn().performClick().assertIsOff()
        val slow = ui.onNodeWithText("Slow down")
        slow.performScrollTo().performClick()
        ui.onNodeWithText("25% of gameplay speed").performScrollTo().performClick()
        ui.runOnIdle { assertEquals(37, options.playbackSpeed(false, true)) }
        slow.performScrollTo().performClick()
        ui.onNodeWithText("Custom…").performScrollTo().performClick()
        val input = ui.onNode(hasSetTextAction())
        input.performTextReplacement("100")
        ui.onNodeWithText("Apply").assertIsNotEnabled()
        input.performTextReplacement("32")
        ui.onNodeWithText("Apply").assertIsEnabled().performClick()
        ui.onNodeWithText("32% of gameplay speed").performScrollTo().assertIsDisplayed()
        ui.runOnIdle {
            assertFalse(options.keepClockRunningOnLoad)
            assertEquals(48, options.playbackSpeed(false, true))
            assertEquals(150, options.playbackSpeed(false, false))
            assertEquals(300, options.playbackSpeed(true, false))
        }
    }

    @Test fun fastForwardAudioStartsAtKeepPitchAndIsIndependentOfTheMainSoundSwitch() {
        var options by mutableStateOf(AppOptions(soundEnabled = true, speedPercent = 100))
        ui.setContent { VibeEmuATheme { androidx.compose.foundation.layout.Column { AudioSettings(options) { options = it } } } }
        ui.onNodeWithText("Audio plays", substring = true).assertDoesNotExist()
        ui.onNodeWithText("Muted", substring = true).assertDoesNotExist()
        ui.runOnIdle { options = options.copy(speedPercent = 125) }
        ui.onNodeWithText("Keep pitch").assertIsDisplayed()
        for (choice in listOf(FastForwardAudio.SpeedUp, FastForwardAudio.Mute)) {
            ui.onNodeWithText("Fast-forward").performClick()
            ui.onNodeWithText(choice.label).performClick()
            ui.runOnIdle {
                assertTrue(options.soundEnabled)
                assertEquals(choice, options.fastForwardAudio)
            }
        }
        ui.onNodeWithText("Enable sound").performClick().assertIsOff()
        ui.onNodeWithText("Mute").assertIsDisplayed()
        ui.runOnIdle { assertEquals(100, options.volume) }
    }

    @Test fun cgbDisplayChoicesUseTheSelectedShadesAndLeaveTheRawFrameIntact() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val bridge = NativeBridge()
        val handle = bridge.create(EmulationMode.ForceCgb.nativeId)
        assertNotEquals(0L, handle)
        try {
            assertTrue(bridge.loadRom(handle, context.openDemo().use { it.readBytes() }))
            val shades = DmgPalette(PaletteChoice.Sunset).colors()
            assertTrue(bridge.setDmgPalette(handle, shades))
            repeat(12) { assertTrue(bridge.advanceFrame(handle)) }
            fun frame(mode: CgbColors): IntArray {
                val pixels = IntArray(FrameSize.MAX_PIXELS)
                val packed = bridge.copyFrame(handle, pixels, mode.nativeId)
                assertEquals(FrameSize(160, 144), FrameSize.fromPacked(packed))
                return pixels.copyOf(160 * 144)
            }
            val source = frame(CgbColors.Unfiltered)
            assertFalse(source.contentEquals(frame(CgbColors.Lcd)))
            val recolored = frame(CgbColors.DmgPalette)
            assertTrue(recolored.all { (it and 0xffffff) in shades })
            assertTrue(recolored.toSet().size > 1)
            assertArrayEquals(source, frame(CgbColors.Unfiltered))
        } finally {
            bridge.discard(handle)
        }
    }

    @Test fun resizedLcdKeepsEverySourcePixelAtTheSameIntegerScale() {
        val painter = LcdPainter()
        for (frame in listOf(FrameSize(160, 144), FrameSize(256, 224))) {
            val source = Bitmap.createBitmap(frame.width, frame.height, Bitmap.Config.ARGB_8888)
            source.eraseColor(Color.CYAN)
            source.setPixel(3, 5, Color.RED)
            for ((w, h) in listOf(552 to 497, 853 to 463, 741 to 768)) {
                val destination = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
                painter.draw(android.graphics.Canvas(destination), source, true, ScreenFilter.Sharp)
                val n = minOf(w / frame.width, h / frame.height)
                val x = (w - n * frame.width) / 2
                val y = (h - n * frame.height) / 2
                val pixels = IntArray(w * h)
                destination.getPixels(pixels, 0, w, 0, 0, w, h)
                assertEquals(n * n, pixels.count { it == Color.RED })
                assertEquals(n * n * frame.width * frame.height, pixels.count { it != Color.TRANSPARENT })
                assertEquals(Color.RED, destination.getPixel(x + 3 * n, y + 5 * n))
                assertEquals(Color.CYAN, destination.getPixel(x + 4 * n, y + 5 * n))
                assertEquals(Color.CYAN, destination.getPixel(x + n * frame.width - 1, y + n * frame.height - 1))
            }
        }
    }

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
                    boost, { boost = it }, null, quickSave = false, onShortcut = { pressed = it }) { Box(it) }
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

    @Test fun optionalShortcutsAndSlowMotionWorkIndependentlyOfQuickStates() {
        val keys = PadLayout(mapOf(
            Control.Screen to ControlSpec(Offset(.5f, .4f), scale = 45f),
            Control.Pause to ControlSpec(Offset(.2f, .8f)),
            Control.FastForward to ControlSpec(Offset(.9f, .25f)),
            Control.Slow to ControlSpec(Offset(.65f, .75f)),
            Control.Mute to ControlSpec(Offset(.7f, .2f)),
            Control.Restart to ControlSpec(Offset(.3f, .6f)),
            Control.Screenshot to ControlSpec(Offset(.9f, .6f)),
        ))
        val touch = TouchInput()
        var boost by mutableStateOf(false)
        var sound by mutableStateOf(true)
        val pressed = mutableListOf<Control>()
        ui.setContent { VibeEmuATheme {
            PlayerLayout("Test", FrameSize(160, 144), touch,
                TouchStyle(customPortrait = keys, customLandscape = keys), true, true,
                { pressed += Control.Pause }, boost, { boost = it }, null,
                quickSave = false, quickLoad = false, soundEnabled = sound,
                onShortcut = { if (it == Control.Mute) sound = !sound else pressed += it }) { Box(it) }
        } }
        ui.onNodeWithContentDescription("Mute").performClick()
        ui.onNodeWithContentDescription("Unmute").performClick()
        ui.onNodeWithContentDescription("Mute").assertIsDisplayed()
        val slow = ui.onNodeWithContentDescription("Slow down")
        val size = slow.fetchSemanticsNode().size
        for (button in listOf("Menu", "Mute", "Fast-forward", "Restart game", "Screenshot")) {
            assertEquals(button, size, ui.onNodeWithContentDescription(button).fetchSemanticsNode().size)
        }
        slow.performTouchInput { click() }.assert(hasStateDescription("On"))
        ui.onNodeWithContentDescription("Fast-forward").performClick()
        slow.assert(hasStateDescription("Off"))
        slow.performClick()
        ui.runOnIdle { assertTrue(touch.slow && !boost) }
        slow.performClick()
        slow.performTouchInput { down(center); advanceEventTime(350L); up() }.assert(hasStateDescription("Off"))
        for (name in listOf("Menu", "Screenshot", "Restart game")) ui.onNodeWithContentDescription(name).performClick()
        ui.runOnIdle { assertEquals(listOf(Control.Pause, Control.Screenshot, Control.Restart), pressed) }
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
        ui.onNodeWithText("Touch feedback").performScrollTo().performClick().assertIsOff()
        ui.onNodeWithText("Cartridge rumble").performScrollTo().assertIsOn().performClick().assertIsOff()
        ui.runOnIdle { assertFalse(options.cartridgeRumble) }
        ui.onNodeWithText("Swap sides").assertDoesNotExist()
        ui.onNodeWithContentDescription("Size").assertDoesNotExist()
        ui.onNodeWithText("Edit layout").assertDoesNotExist()
        ui.onNodeWithContentDescription("Back").performClick()
        ui.onNode(hasText("Layout") and hasClickAction()).performScrollTo().performClick()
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
        fun setWidth(value: Int) {
            ui.onNodeWithContentDescription("D-pad diagonals").performScrollTo()
                .performSemanticsAction(SemanticsActions.SetProgress) { it(value.toFloat()) }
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
        ui.onNodeWithText("Edit layout").assertDoesNotExist()
        ui.onNodeWithContentDescription("Back").performClick()
        ui.onNode(hasText("Layout") and hasClickAction()).performScrollTo().performClick()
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
        ui.onNodeWithText("Controls").performScrollTo().performClick()
        ui.onNodeWithText("Four-way").assertExists()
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
