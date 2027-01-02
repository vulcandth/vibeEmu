package com.example.vibeemua

import androidx.compose.runtime.*
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import com.example.vibeemua.Control.*
import com.example.vibeemua.ui.theme.VibeEmuATheme
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class ArrangementTest {
    @get:Rule val ui = createComposeRule()
    private var options by mutableStateOf(AppOptions())

    private fun enter() {
        ui.setContent {
            VibeEmuATheme {
                OptionsScreen(options, { options = it }, {}, emptyList(), false, {})
            }
        }
        tap("Layout")
    }

    private fun tap(label: String) = ui.onNodeWithText(label).activateEditorControl()
    private fun tool(label: String) = ui.onNodeWithContentDescription(label).performClick()
    private fun target(key: Control) = ui.onNodeWithTag("move-${key.name}")
    private fun position(key: Control) = target(key).fetchSemanticsNode().boundsInRoot
    private fun saved(): PadLayout = requireNotNull(options.touch.customPortrait ?: options.touch.customLandscape)
    private fun slider(title: String, value: Int) = ui.onNodeWithContentDescription(title).performScrollTo()
        .performSemanticsAction(SemanticsActions.SetProgress) { it(value.toFloat()) }

    private fun assertIntegerSize() {
        val size = ui.onNodeWithContentDescription("Size").performScrollTo()
        val n = size.fetchSemanticsNode().config[SemanticsProperties.ProgressBarRangeInfo].current.toInt()
        size.assert(hasStateDescription(if (n == 0) "Fit" else "${n}×"))
    }

    private fun add(key: Control) {
        tool("Add button")
        tap(key.label)
        target(key).assertIsSelected()
    }

    private fun near(a: Rect, b: Rect) {
        assertTrue("Expected $a, got $b", (a.center - b.center).getDistance() < 3f)
        assertEquals(a.width, b.width, 2f)
        assertEquals(a.height, b.height, 2f)
    }

    @Test fun restartMatchesFastForwardInTheEditorAndDuringPlay() {
        enter()
        add(Restart)
        ui.onNodeWithContentDescription("Size").assert(hasStateDescription("100%"))
        assertEquals(position(FastForward).size, position(Restart).size)
        tool("Test layout")
        val fast = ui.onNodeWithContentDescription(FastForward.label).fetchSemanticsNode()
        val restart = ui.onNodeWithContentDescription(Restart.label).fetchSemanticsNode()
        assertEquals(fast.size, restart.size)
    }

    @Test fun moveResizeTryAndApplyFastForward() {
        enter()
        val original = position(FastForward)
        val destination = Offset(position(A).center.x, position(B).bottom + original.height / 2)
        target(FastForward).performTouchInput { swipe(center, center + destination - original.center, 300) }
        val moved = position(FastForward)
        assertTrue("Expected a drag away from $original, got $moved", moved.top > original.bottom)
        tool("Undo")
        near(original, position(FastForward))
        tool("Redo")
        near(moved, position(FastForward))
        slider("Size", 120)
        val resized = position(FastForward)
        assertTrue("Expected a larger target than $original, got $resized", resized.width > original.width)
        slider("Opacity", 55)
        ui.runOnIdle { assertEquals(TouchStyle(), options.touch) }

        val stage = ui.onNodeWithTag("layout-stage").fetchSemanticsNode().boundsInRoot
        tool("Test layout")
        val boost = ui.onNodeWithContentDescription("Fast-forward")
        val screen = ui.onNode(hasTestTag("portrait-layout") or hasTestTag("landscape-layout"))
            .fetchSemanticsNode().boundsInRoot
        val zoom = screen.width / stage.width
        near(Rect(screen.topLeft + (resized.topLeft - stage.topLeft) * zoom, resized.size * zoom),
            boost.fetchSemanticsNode().boundsInRoot)
        boost.performTouchInput { click() }.assert(hasStateDescription("On"))
        boost.performTouchInput { click() }.assert(hasStateDescription("Off"))
        val dpad = ui.onNodeWithTag("touch-dpad")
        dpad.performTouchInput { down(0, Offset(width * .9f, height * .5f)) }
        boost.performTouchInput { down(1, center) }.assert(hasStateDescription("On"))
        ui.onNode(hasContentDescription("Right") and hasAnyAncestor(isDialog())).assert(hasStateDescription("Pressed"))
        boost.performTouchInput { advanceEventTime(350); up(1) }.assert(hasStateDescription("Off"))
        ui.onNode(hasContentDescription("Right") and hasAnyAncestor(isDialog())).assert(hasStateDescription("Pressed"))
        dpad.performTouchInput { up(0) }
        ui.onNodeWithText("Done testing").performClick()
        near(resized, position(FastForward))
        tool("Apply")
        ui.runOnIdle {
            val style = options.touch
            assertTrue((style.customPortrait == null) xor (style.customLandscape == null))
            assertEquals(120f, saved().parts.getValue(FastForward).scale, .01f)
            assertEquals(55, saved().parts.getValue(FastForward).opacity)
        }
        tap("Layout")
        near(resized, position(FastForward))
    }

    @Test fun aAndBCanBeGroupedMovedAndSeparated() {
        enter()
        val first = position(A)
        val second = position(B)
        target(A).performTouchInput { swipe(center, center - Offset(0f, height * .38f), 240) }
        val moved = position(A)
        assertTrue(first.center.y > moved.center.y)
        near(second, position(B))
        ui.onNodeWithContentDescription("Select multiple").performScrollTo().performClick()
        target(B).performClick()
        tap("Group")
        target(A).assertIsSelected()
        target(B).assertIsSelected()
        target(B).performTouchInput { swipe(center, center + Offset(0f, height * .22f), 220) }
        val together = position(A)
        assertTrue(together.center.y > moved.center.y)
        assertEquals(position(B).center.y - second.center.y, together.center.y - moved.center.y, 2f)
        tool("Apply")
        ui.runOnIdle { assertEquals(setOf(A, B), saved().members(B)) }
        tap("Layout")
        target(B).performClick()
        tap("Ungroup")
        target(B).performTouchInput { swipe(center, center + Offset(0f, height * .12f), 240) }
        near(together, position(A))
        tool("Test layout")
        val a = ui.onNodeWithText("A")
        val b = ui.onNodeWithText("B")
        a.performTouchInput { down(0, center) }
        a.assert(hasStateDescription("Pressed"))
        b.assert(hasStateDescription("Released"))
        b.performTouchInput { down(1, center) }
        a.performTouchInput { up(0) }
        a.assert(hasStateDescription("Released"))
        b.assert(hasStateDescription("Pressed"))
        b.performTouchInput { up(1) }
        b.assert(hasStateDescription("Released"))
    }

    @Test fun resizingTheScreenPreservesIntegerScalingAndShowsTheEffectiveScale() {
        enter()
        target(Screen).performClick()
        ui.onNodeWithText("Integer scaling").assertIsOn()
        val size = ui.onNodeWithContentDescription("Size").performScrollTo()
        val info = size.fetchSemanticsNode().config[SemanticsProperties.ProgressBarRangeInfo]
        assertEquals(1f, info.range.start, 0f)
        assertEquals((info.range.endInclusive.toInt() - 2).coerceAtLeast(0), info.steps)
        val n = if (info.current > 1f) 1 else 2
        slider("Size", n)
        size.assert(hasStateDescription("${n}×"))
        tool("Test layout")
        val screen = ui.onNode(hasTestTag("portrait-game") or hasTestTag("landscape-game"))
            .fetchSemanticsNode().size
        assertEquals(160 * n, screen.width)
        assertEquals(144 * n, screen.height)
        ui.onNodeWithText("Done testing").performClick()
        size.assert(hasStateDescription("${n}×"))
        ui.captureGallery("integer-scaling")
        tool("Apply")
        ui.runOnIdle {
            assertTrue(options.integerScale)
            assertTrue(Screen in saved().parts)
        }
    }

    @Test fun gameScreenAndVideoSettingsUseTheSamePreference() {
        enter()
        val scaling = ui.onNodeWithText("Integer scaling")
        scaling.assertDoesNotExist()
        target(Screen).performClick()
        val before = position(Screen)
        scaling.performScrollTo().assertIsOn().performClick().assertIsOff()
        ui.onNodeWithText("Selected").assertExists()
        near(before, position(Screen))
        tool("Test layout")
        ui.onNodeWithText("Done testing").performClick()
        scaling.assertIsOff()
        ui.runOnIdle { assertTrue(options.integerScale) }
        tool("Apply")
        ui.runOnIdle { assertEquals(AppOptions(integerScale = false), options) }

        ui.onNode(hasText("Video & Colors") and hasClickAction()).performScrollTo().performClick()
        scaling.performScrollTo().assertIsOff().performClick().assertIsOn()
        tool("Back")
        tap("Layout")
        target(Screen).performClick()
        scaling.assertIsOn()
        assertIntegerSize()
        target(A).performClick()
        scaling.assertDoesNotExist()
    }

    @Test fun resizingAndTurningScalingOnApplyTogether() {
        options = options.copy(integerScale = false)
        enter()
        target(Screen).performClick()
        slider("Size", 71)
        ui.onNodeWithContentDescription("Size").assert(hasStateDescription("71%"))
        ui.onNodeWithText("Integer scaling").performScrollTo().assertIsOff().performClick().assertIsOn()
        assertIntegerSize()
        tool("Apply")
        ui.runOnIdle {
            assertTrue(options.integerScale)
            assertEquals(71f, saved().parts.getValue(Screen).scale, .02f)
        }
    }

    @Test fun screenSizeStartSelectAndGridAreIndependent() {
        options = options.copy(integerScale = false)
        enter()
        val original = position(Screen)
        target(Screen).performClick()
        slider("Size", 71)
        assertEquals(original.width * .71f, position(Screen).width, 2f)
        tool("Snap to grid")
        val select = position(Select)
        target(Start).performTouchInput { swipe(center, center + Offset(0f, -height * 1.75f), 320) }
        target(Start).assertIsSelected()
        near(select, position(Select))
        slider("Opacity", 73)
        tool("Apply")
        ui.runOnIdle {
            assertTrue(options.touch.snap)
            val parts = saved().parts
            assertEquals(71f, parts.getValue(Screen).scale, .01f)
            assertEquals(73, parts.getValue(Start).opacity)
            assertEquals(100, parts.getValue(Select).opacity)
        }
    }

    @Test fun muteIsOptionalAndTestingItDoesNotChangeAudioSettings() {
        enter()
        target(Mute).assertDoesNotExist()
        add(Mute)
        val placement = position(Mute)
        tool("Test layout")
        ui.onNodeWithContentDescription("Mute").performTouchInput { click() }
        ui.onNodeWithContentDescription("Unmute").assertIsDisplayed()
        ui.onNodeWithText("Done testing").performClick()
        tool("Apply")
        ui.runOnIdle {
            assertTrue(Mute in saved().parts)
            assertTrue(options.soundEnabled)
        }
        tap("Layout")
        near(placement, position(Mute))
        tool("Test layout")
        ui.onNodeWithContentDescription("Mute").assertIsDisplayed()
    }

    @Test fun addConfigureTestAndRemoveTurbo() {
        enter()
        add(TurboA)
        tap("Turbo")
        slider("Presses per second", 12)
        ui.onNodeWithText("Hold for turbo").assertIsSelected()
        tap("Tap to toggle turbo")
        ui.onNodeWithText("Tap to toggle turbo").assertIsSelected()
        ui.onNodeWithText("Done").performClick()
        tool("Test layout")
        ui.onNodeWithContentDescription("Turbo A").performTouchInput { click() }.assert(hasStateDescription("On"))
        ui.onNodeWithText("Done testing").performClick()
        tool("Test layout")
        ui.onNodeWithContentDescription("Turbo A").assert(hasStateDescription("Off"))
        ui.onNodeWithText("Done testing").performClick()
        tool("Apply")
        ui.runOnIdle {
            val spec = saved().parts.getValue(TurboA)
            assertEquals(12, spec.rate)
            assertTrue(spec.toggle)
        }
        tap("Layout")
        target(TurboA).performClick()
        ui.onNodeWithContentDescription("Remove").performScrollTo().performClick()
        target(TurboA).assertDoesNotExist()
        tool("Undo")
        target(TurboA).assertExists()
        tool("Redo")
        target(TurboA).assertDoesNotExist()
        tool("Cancel")
        ui.onNodeWithText("Keep editing").performClick()
        tool("Cancel")
        ui.onNodeWithText("Discard").performClick()
        ui.runOnIdle { assertTrue(TurboA in saved().parts) }
    }

    @Test fun selectPauseAndDuplicateOnlyTheSelectedAction() {
        enter()
        target(Pause).performClick()
        target(Pause).assertIsSelected()
        ui.onNodeWithContentDescription("Remove").assertDoesNotExist()
        slider("Opacity", 75)
        tool("Add button")
        ui.onNodeWithText("Second A").assertDoesNotExist()
        ui.onNodeWithText("Slow down").assertExists()
        ui.onNodeWithText("Cancel").performClick()
        target(A).performClick()
        tool("Layout options")
        ui.onNodeWithText("Duplicate A").performClick()
        target(ExtraA).assertIsSelected()
        tool("Apply")
        ui.runOnIdle {
            assertEquals(75, saved().parts.getValue(Pause).opacity)
            assertTrue(ExtraA in saved().parts)
        }
    }

    @Test fun restoreJustThisOrientationAndRemoveOrRestoreFastForward() {
        enter()
        val original = position(FastForward)
        target(FastForward).performClick()
        ui.onNodeWithContentDescription("Remove").performScrollTo().performClick()
        tool("Test layout")
        ui.onNodeWithContentDescription("Fast-forward").assertDoesNotExist()
        ui.onNodeWithText("Done testing").performClick()
        add(FastForward)
        near(original, position(FastForward))
        add(TurboB)
        ui.onNodeWithContentDescription("Layout options").performScrollTo().performClick()
        ui.onNodeWithText("Reset ", substring = true).performClick()
        target(TurboB).assertDoesNotExist()
        tool("Undo")
        target(TurboB).assertExists()
        tool("Redo")
        tool("Apply")
        ui.runOnIdle { assertEquals(PadLayout.Automatic, saved()) }
    }
}
