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

    @Test fun touchTestRestoresTheOpenEditor() = edit("Controls", "Edit controls") { scenario ->
        ui.onNodeWithText("Test layout").performClick()
        ui.onNodeWithText("Done testing").assertExists()
        scenario.recreate()
        ui.onNodeWithText("Done testing").assertExists().performClick()
        ui.onNodeWithText("Test layout").assertExists()
    }

    @Test fun unsavedArrangementSurvivesRecreation() = edit("Controls", "Edit controls") { scenario ->
        ui.onNodeWithText("Arrange buttons").performScrollTo().performClick()
        ui.onNodeWithText("Near A/B").activateEditorControl()
        ui.onNodeWithText("Reset button").assertIsEnabled()
        val boost = ui.onNodeWithTag("move-FastForward")
        val position = boost.fetchSemanticsNode().boundsInRoot
        ui.onNodeWithTag("move-DPad").performClick()
        scenario.recreate()
        ui.onNodeWithTag("move-DPad").assertIsSelected()
        org.junit.Assert.assertEquals(position, boost.fetchSemanticsNode().boundsInRoot)
        ui.onNodeWithText("Cancel").performScrollTo().performClick()
        ui.onNodeWithText("Arrange buttons").assertExists()
    }

    @Test fun unlinkedButtonsKeepTheirUnsavedSpacingOnRecreation() = edit("Controls", "Edit controls") { scenario ->
        ui.onNodeWithText("Arrange buttons").activateEditorControl()
        ui.onNodeWithTag("move-Actions").performClick()
        ui.onNodeWithText("Unlink A/B").activateEditorControl()
        val b = ui.onNodeWithTag("move-B")
        val before = b.fetchSemanticsNode().boundsInRoot
        b.performTouchInput { swipe(center, center.copy(y = height * .85f), 230) }
        val moved = b.fetchSemanticsNode().boundsInRoot
        org.junit.Assert.assertNotEquals(before, moved)
        scenario.recreate()
        b.assertIsSelected()
        org.junit.Assert.assertEquals(moved, b.fetchSemanticsNode().boundsInRoot)
        ui.onNodeWithText("Link A/B").assertIsEnabled()
        ui.onNodeWithText("Cancel").activateEditorControl()
        ui.onNodeWithText("Arrange buttons").activateEditorControl()
        ui.onNodeWithTag("move-Actions").assertExists()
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
