package com.example.vibeemua

import androidx.compose.runtime.*
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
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
        ui.onNode(hasText("Controls") and hasClickAction()).performScrollTo().performClick()
        tap("Edit controls")
        tap("Arrange buttons")
    }

    private fun tap(label: String) = ui.onNodeWithText(label).performScrollTo().performClick()
    private fun target(group: TouchGroup) = ui.onNodeWithTag("move-${group.name}")
    private fun position(group: TouchGroup) = target(group).fetchSemanticsNode().boundsInRoot

    @Test fun moveResizeTryAndApplyFastForward() {
        enter()
        val group = TouchGroup.FastForward
        val original = position(group)
        val pad = position(TouchGroup.Actions)
        val destination = Offset(pad.center.x, pad.bottom + original.height / 2)
        target(group).performTouchInput {
            swipe(center, center + destination - original.center, 300)
        }
        val moved = position(group)
        assertTrue("Expected a drag away from $original, got $moved", moved.top > original.bottom)
        ui.onNode(hasContentDescription(group.label) and SemanticsMatcher.keyIsDefined(SemanticsActions.SetProgress)).performScrollTo()
            .performSemanticsAction(SemanticsActions.SetProgress) { it(120f) }
        val resized = position(group)
        assertTrue("Expected a larger target than $original, got $resized", resized.width > original.width)
        ui.runOnIdle { assertEquals(TouchStyle(), options.touch) }

        tap("Test layout")
        val boost = ui.onNodeWithContentDescription("Fast-forward")
        assertEquals(resized, boost.fetchSemanticsNode().boundsInRoot)
        boost.performTouchInput { click() }.assert(hasStateDescription("On"))
        boost.performTouchInput { click() }.assert(hasStateDescription("Off"))
        val dpad = ui.onNodeWithTag("touch-dpad")
        dpad.performTouchInput { down(0, Offset(width * .9f, height * .5f)) }
        boost.performTouchInput { down(1, center) }.assert(hasStateDescription("On"))
        ui.onNodeWithContentDescription("Right").assert(hasStateDescription("Pressed"))
        boost.performTouchInput { advanceEventTime(350); up(1) }.assert(hasStateDescription("Off"))
        ui.onNodeWithContentDescription("Right").assert(hasStateDescription("Pressed"))
        dpad.performTouchInput { up(0) }
        ui.onNodeWithText("Done testing").performClick()
        assertEquals(resized, position(group))
        tap("Apply")
        ui.runOnIdle {
            val style = options.touch
            val saved = style.portrait + style.landscape
            assertTrue(style.portrait.isEmpty() xor style.landscape.isEmpty())
            assertEquals(120, saved.getValue(group).percent)
        }
        ui.onNodeWithContentDescription("Fast-forward").assertIsDisplayed()
        ui.onNodeWithText("Test layout").performClick()
        assertEquals(resized, boost.fetchSemanticsNode().boundsInRoot)
    }

    @Test fun eachPadHasItsOwnSizeAndPosition() {
        enter()
        val pads = listOf(TouchGroup.DPad, TouchGroup.Actions, TouchGroup.StartSelect)
        val old = pads.associateWith(::position)
        for (pad in pads) {
            target(pad).performClick().assertIsSelected()
            ui.onNode(hasContentDescription(pad.label) and SemanticsMatcher.keyIsDefined(SemanticsActions.SetProgress))
                .performScrollTo().performSemanticsAction(SemanticsActions.SetProgress) { it(80f) }
            val smaller = position(pad)
            assertEquals(old.getValue(pad).width * .8f, smaller.width, 1f)
            target(pad).performTouchInput {
                swipe(center, center - Offset(0f, height * .42f), 220L)
            }
            assertNotEquals(old.getValue(pad).center, position(pad).center)
        }
        val next = pads.associateWith(::position)
        tap("Test layout")
        for (pad in pads) {
            val actual = ui.onNodeWithTag(checkNotNull(pad.kind).tag).fetchSemanticsNode().boundsInRoot
            assertEquals(next.getValue(pad), actual)
        }
        ui.onNodeWithText("Done testing").performClick()
        tap("Apply")
        ui.runOnIdle {
            val saved = options.touch.portrait + options.touch.landscape
            assertEquals(pads.toSet(), saved.keys)
            for (pos in saved.values) assertEquals(80, pos.percent)
        }
    }

    @Test fun cancelAndResetDoNotOverwriteExistingChoices() {
        enter()
        val group = TouchGroup.FastForward
        val original = position(group)
        tap("Near A/B")
        val moved = position(group)
        assertNotEquals(original, moved)
        tap("Reset button")
        assertEquals(original, position(group))
        tap("Near A/B")
        tap("Apply")
        tap("Arrange buttons")
        assertEquals(moved, position(group))
        tap("Reset layout")
        assertEquals(original, position(group))
        tap("Cancel")
        tap("Arrange buttons")
        assertEquals(moved, position(group))
        tap("Cancel")
        tap("Restore defaults")
        ui.onNodeWithText("Cancel").performClick()
        ui.runOnIdle { assertNotEquals(TouchStyle(), options.touch) }
        tap("Restore defaults")
        ui.onNodeWithText("Restore").performClick()
        ui.runOnIdle { assertEquals(TouchStyle(), options.touch) }
    }
}
