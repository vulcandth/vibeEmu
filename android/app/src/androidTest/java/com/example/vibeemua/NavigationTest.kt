package com.example.vibeemua

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** Runs unchanged on phone, tablet and TV emulator window configurations. */
class NavigationTest {
    @get:Rule val compose = createComposeRule()

    @Test fun categoriesEditPreferencesAndBackReturnsToParent() {
        var options by mutableStateOf(AppOptions())
        var exits = 0
        compose.setContent {
            MaterialTheme {
                OptionsScreen(options, { options = it }, { exits++ }, emptyList(), false, {})
            }
        }
        compose.onNode(hasText("Audio") and hasClickAction()).performClick()
        compose.onNodeWithText("Mono output").assertIsDisplayed().performClick().assertIsOn()
        compose.runOnIdle { assertTrue(options.mono) }
        compose.onNodeWithContentDescription("Back").performClick()
        compose.onNode(hasText("System & Boot") and hasClickAction()).assertIsDisplayed()
        compose.onNodeWithContentDescription("Back").performClick()
        compose.runOnIdle { assertEquals(1, exits) }
    }

    @Test fun systemPageOffersOnlyRelevantRevisionsAndKeepsOtherChoices() {
        var options by mutableStateOf(AppOptions())
        compose.setContent {
            MaterialTheme { OptionsScreen(options, { options = it }, {}, emptyList(), false, {}) }
        }
        fun choose(title: String, option: String) {
            compose.onNodeWithText(title).performScrollTo().performClick()
            compose.onNodeWithText(option).performScrollTo().performClick()
        }
        compose.onNode(hasText("System & Boot") and hasClickAction()).performScrollTo().performClick()
        compose.onNodeWithText("DMG-C (default)").assertExists()
        compose.onNodeWithText("CGB-E (default)").assertExists()
        choose("DMG revision", "DMG-0")
        choose("CGB revision", "CGB-D")
        choose("Hardware mode", "Force SGB")
        compose.onNodeWithText("DMG revision").assertDoesNotExist()
        compose.onNodeWithText("CGB revision").assertDoesNotExist()
        choose("Hardware mode", "GBC + initial SGB border")
        compose.onNodeWithText("DMG revision").assertDoesNotExist()
        compose.onNodeWithText("CGB-D").assertExists()
        choose("Hardware mode", "Force DMG")
        compose.onNodeWithText("CGB revision").assertDoesNotExist()
        compose.onNodeWithText("DMG-0").assertExists()
        compose.runOnIdle { assertEquals(HardwareRevisions(0, 4), options.revisions) }
    }

    @Test fun gameplayMenuRoutesToSettingsAndResume() {
        var resumed = 0
        var settings = 0
        compose.setContent {
            MaterialTheme {
                GameplayMenu("Test game", { resumed++ }, { settings++ }, {}, {}, {})
            }
        }
        compose.onNodeWithText("Settings").assertIsDisplayed().performClick()
        compose.onNodeWithText("Resume").assertIsDisplayed().performClick()
        compose.runOnIdle {
            assertEquals(1, settings)
            assertEquals(1, resumed)
        }
    }

    @Test fun searchFindsIntegerScalingByItsFullLabel() {
        compose.setContent {
            MaterialTheme { OptionsScreen(AppOptions(), {}, {}, emptyList(), false, {}) }
        }
        compose.onNodeWithText("Search settings").performTextInput("integer scaling")
        compose.onNode(hasText("Video & Colors") and hasClickAction()).performScrollTo().performClick()
        compose.onNodeWithText("Integer scaling").performScrollTo().assertIsDisplayed().assertIsOn()
    }

    @Test fun searchFindsAllPlaybackAndDisplayChoices() {
        compose.setContent {
            MaterialTheme { OptionsScreen(AppOptions(), {}, {}, emptyList(), false, {}) }
        }
        val search = compose.onNode(hasSetTextAction())
        fun checkPage(page: String, labels: List<String>) {
            for (label in labels) {
                search.performTextReplacement(label)
                compose.onNode(hasText(page) and hasClickAction()).performScrollTo().assertIsDisplayed()
            }
        }
        checkPage("Controls", listOf("Touch feedback", "Cartridge rumble", "Vibration"))
        checkPage("General", listOf("Slow down", "RTC", "Keep clock running on load"))
        checkPage("Audio", FastForwardAudio.entries.map { it.label })
        checkPage("Video & Colors", CgbColors.entries.map { it.label } + ScreenFilter.entries.map { it.label })
    }

    @Test fun searchFindsSettingsByOptionAndPendingChangesCanBeDiscarded() {
        var discarded = 0
        var reloaded = 0
        compose.setContent {
            MaterialTheme {
                OptionsScreen(AppOptions(), {}, {}, emptyList(), true, { reloaded++ },
                    pendingMachineChanges = true, onDiscardMachineChanges = { discarded++ })
            }
        }
        compose.onNodeWithText("Search settings").performTextInput("volume")
        compose.onNode(hasText("Audio") and hasClickAction()).assertIsDisplayed().performClick()
        compose.onNodeWithText("Volume").assertIsDisplayed()
        compose.onNodeWithText("100%").assertIsDisplayed()
        compose.onNodeWithText("Apply and reload").performClick()
        compose.onNodeWithText("Reload").performClick()
        compose.onNodeWithText("Discard pending changes").performClick()
        compose.runOnIdle { assertEquals(1, reloaded); assertEquals(1, discarded) }
    }
}
