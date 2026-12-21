package com.example.vibeemua

import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import com.example.vibeemua.ui.theme.VibeEmuATheme
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class HelpTest {
    @get:Rule val ui = createComposeRule()

    @Test fun bothTheAuthorAndOriginalCreditsAreAvailableOffline() {
        ui.setContent { VibeEmuATheme(false) { AboutMenuScreen({}, {}, {}, {}) } }
        ui.onNodeWithText("Read the full author’s note").performScrollTo().performClick()
        val full = hasText("I will never claim", substring = true)
        ui.waitUntil(10_000) { ui.onAllNodes(full).fetchSemanticsNodes().isNotEmpty() }
        ui.onNode(full).assert(hasText("— Vulcandth", substring = true))
        for (label in listOf("SameBoy", "BGB", "Licenses and credits", "Android libraries")) {
            ui.onNodeWithText(label).performScrollTo().assertHasClickAction()
        }
        val assets = InstrumentationRegistry.getInstrumentation().targetContext.assets
        val text = assets.open("licenses/THIRD_PARTY_LICENSES.md").bufferedReader().use { it.readText() }
        val entries = noticeIndex(text)
        assertTrue(entries.any { it.title == "SameBoy" && it.body.contains("LIJI32/SameBoy") })
        assertTrue(entries.any { it.title == "libmobile" })
        assertTrue(entries.any { it.matches("xkeysym Apache") })
        // A Markdown heading or a link in a legal grant must never truncate it.
        for (block in Regex("```text\\r?\\n([\\s\\S]*?)```").findAll(text)) {
            val grant = block.groupValues[1].replace("\r\n", "\n").trim('\n')
            assertTrue("Missing legal text", entries.any { it.body.contains(grant) })
        }
    }

    @Test fun searchingPackagesOpensTheAssociatedGrantAndKeepsTheQueryOnBack() {
        ui.setContent { VibeEmuATheme(true) { NoticesScreen {} } }
        ui.onNodeWithText("Package or license").performTextInput("xkeysym")
        val hit = hasText("xkeysym ", substring = true) and hasClickAction()
        ui.waitUntil(10_000) { ui.onAllNodes(hit).fetchSemanticsNodes().isNotEmpty() }
        ui.onNode(hit).performClick()
        ui.onNodeWithText("TERMS AND CONDITIONS", substring = true).assertExists()
        ui.onNodeWithContentDescription("Back").performClick()
        ui.onNode(hit).assertExists()
        ui.onNodeWithContentDescription("Clear search").performClick()
        ui.onNodeWithText("vibeEmu").performClick()
        ui.onNodeWithText("Permission is hereby granted", substring = true).assertExists()
    }
}
