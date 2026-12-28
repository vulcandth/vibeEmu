package com.example.vibeemua

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import org.junit.Rule
import org.junit.Test

// Keyboard and system bar transitions move editor controls between pointer
// down and up. For state and gallery checks activate the visible control
// directly. The gesture tests still send real pointer events.
internal fun SemanticsNodeInteraction.activateEditorControl() =
    performScrollTo().assertIsDisplayed().assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)

/** Recreate the host while an editor is open, as Android can do on rotation. */
class EditorRecreationTest {
    @get:Rule val ui = createEmptyComposeRule()

    private fun edit(category: String, action: String, check: (ActivityScenario<MainActivity>) -> Unit) {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { ViewModelProvider(it)[EmulatorViewModel::class.java].showSettings() }
            ui.waitForIdle()
            for (label in listOf(category, action)) {
                ui.onNode(hasText(label) and hasClickAction()).performScrollTo().performClick()
            }
            ui.waitForIdle()
            check(scenario)
        }
    }

    @Test fun touchTestRestoresTheOpenEditor() = edit("Controls", "Edit layout") { scenario ->
        ui.onNodeWithContentDescription("Test layout").performClick()
        ui.onNodeWithText("Done testing").assertExists()
        scenario.recreate()
        ui.onNodeWithText("Done testing").assertExists().performClick()
        ui.onNodeWithContentDescription("Test layout").assertExists()
    }

    @Test fun scalingAloneSurvivesRecreationAndCanBeDiscarded() = edit("Controls", "Edit layout") { scenario ->
        ui.onNodeWithTag("move-Screen").performClick()
        val scaling = ui.onNodeWithText("Integer scaling")
        val original = isOn().matches(scaling.fetchSemanticsNode())
        scaling.activateEditorControl()
        scenario.recreate()
        ui.onNodeWithTag("move-Screen").assertIsSelected()
        org.junit.Assert.assertEquals(!original, isOn().matches(scaling.fetchSemanticsNode()))
        ui.onNodeWithContentDescription("Cancel").performClick()
        ui.onNodeWithText("Discard").performClick()
        ui.onNodeWithText("Edit layout").activateEditorControl()
        ui.onNodeWithTag("move-Screen").performClick()
        org.junit.Assert.assertEquals(original, isOn().matches(scaling.fetchSemanticsNode()))
    }

    @Test fun unsavedArrangementSurvivesRecreation() = edit("Controls", "Edit layout") { scenario ->
        ui.onNodeWithContentDescription("Snap to grid").performClick()
        ui.onNodeWithContentDescription("Add button").performClick()
        ui.onNodeWithText("Turbo B").performScrollTo().performClick()
        val boost = ui.onNodeWithTag("move-TurboB")
        val position = boost.fetchSemanticsNode().boundsInRoot
        ui.onNodeWithTag("move-DPad").performClick()
        scenario.recreate()
        ui.onNodeWithTag("move-DPad").assertIsSelected()
        ui.onNodeWithContentDescription("Snap to grid").assertIsOn()
        org.junit.Assert.assertEquals(position, boost.fetchSemanticsNode().boundsInRoot)
        ui.onNodeWithContentDescription("Undo").performClick()
        boost.assertDoesNotExist()
        ui.onNodeWithContentDescription("Redo").performClick()
        org.junit.Assert.assertEquals(position, boost.fetchSemanticsNode().boundsInRoot)
        ui.onNodeWithContentDescription("Cancel").performClick()
        ui.onNodeWithText("Discard").performClick()
        ui.onNodeWithText("Edit layout").assertExists()
    }

    @Test fun independentButtonsKeepTheirUnsavedSpacingOnRecreation() = edit("Controls", "Edit layout") { scenario ->
        val b = ui.onNodeWithTag("move-B")
        val before = b.fetchSemanticsNode().boundsInRoot
        b.performTouchInput { swipe(center, center.copy(y = height * .85f), 230) }
        val moved = b.fetchSemanticsNode().boundsInRoot
        org.junit.Assert.assertNotEquals(before, moved)
        scenario.recreate()
        b.assertIsSelected()
        org.junit.Assert.assertEquals(moved, b.fetchSemanticsNode().boundsInRoot)
        ui.onNodeWithContentDescription("Cancel").performClick()
        ui.onNodeWithText("Discard").performClick()
        ui.onNodeWithText("Edit layout").activateEditorControl()
        org.junit.Assert.assertEquals(before, b.fetchSemanticsNode().boundsInRoot)
    }

    @Test fun enteringFourColorsKeepsEachShadeSeparate() = edit("Video & Colors", "Edit colors") { scenario ->
        val colors = listOf("FE9122", "83CEB2", "1F2233", "02000B")
        for (index in colors.indices) {
            val button = ui.onNodeWithTag("shade-$index")
            button.activateEditorControl().assertIsSelected()
            ui.onNodeWithTag("shade-hex").performTextReplacement("#" + colors[index])
            button.assertContentDescriptionEquals("Shade ${index + 1}, #${colors[index]}")
        }
        scenario.recreate()
        for (index in colors.indices.reversed()) {
            ui.onNodeWithTag("shade-$index").activateEditorControl().assertIsSelected()
            ui.onNodeWithTag("shade-hex").assertTextContains(colors[index])
        }
    }

    @Test fun unfinishedHexValueSurvivesRecreation() = edit("Video & Colors", "Edit colors") { scenario ->
        ui.onNodeWithTag("shade-2").activateEditorControl().assertIsSelected()
        ui.onNodeWithTag("shade-hex").performTextReplacement("AB0")
        ui.onNodeWithText("Apply").assertIsNotEnabled()
        scenario.recreate()
        ui.onNodeWithTag("shade-2").assertIsSelected()
        ui.onNodeWithTag("shade-hex").assertTextContains("AB0")
        ui.onNodeWithText("Apply").assertIsNotEnabled()
    }
}
