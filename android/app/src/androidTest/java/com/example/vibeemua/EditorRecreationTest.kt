package com.example.vibeemua

import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import org.junit.Rule
import org.junit.Test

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

    @Test fun unfinishedHexValueSurvivesRecreation() = edit("Video & Colors", "Edit colors") { scenario ->
        ui.onNodeWithTag("shade-2").performClick()
        ui.onNodeWithTag("shade-hex").performTextReplacement("AB0")
        ui.onNodeWithText("Apply").assertIsNotEnabled()
        scenario.recreate()
        ui.onNodeWithTag("shade-2").assertIsSelected()
        ui.onNodeWithTag("shade-hex").assertTextContains("AB0")
        ui.onNodeWithText("Apply").assertIsNotEnabled()
    }
}
