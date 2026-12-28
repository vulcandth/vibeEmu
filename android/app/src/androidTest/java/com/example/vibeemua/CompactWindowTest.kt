package com.example.vibeemua

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

/** A phone in split screen with large text. Check the text layout itself,
 * since a title that wraps after every letter still passes assertIsDisplayed. */
class CompactWindowTest {
    @get:Rule val compose = createComposeRule()

    private fun window(fontScale: Float = 1.6f, height: Int = 480, content: @Composable () -> Unit) {
        compose.setContent {
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, fontScale)) {
                MaterialTheme {
                    Box(Modifier.size(320.dp, height.dp)) { content() }
                }
            }
        }
    }

    private fun titleFits(text: String = "Cloudrise") {
        val results = mutableListOf<TextLayoutResult>()
        compose.onNodeWithText(text, useUnmergedTree = true)
            .assertIsDisplayed().performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(results) }
        val title = results.single()
        val details = "size=${title.size} lines=${title.lineCount} width=${title.getLineRight(0)} " +
            "end=${title.getLineEnd(0, visibleEnd = true)} limit=${title.layoutInput.constraints}"
        assertEquals("$text should fit on one line. $details", 1, title.lineCount)
        assertFalse("The title was ellipsized. $details", title.isLineEllipsized(0))
        assertEquals("The title was clipped. $details", text.length, title.getLineEnd(0, visibleEnd = true))
        assertTrue("The title exceeds its layout. $details", title.getLineRight(0) <= title.size.width + 1f)
    }

    @Test fun smallPhoneShowsBothScreenOptionsWithoutScrolling() = screenOptions(1f, 480)

    @Test fun largerTextGetsRoomBelowThePreview() = screenOptions(1.5f, 680)

    private fun screenOptions(fontScale: Float, height: Int) {
        val canvas = LayoutCanvas(320f, height.toFloat(), 160f / 144f, TouchStyle())
        val history = LayoutHistory(null)
        window(fontScale, height) {
            ArrangeButtons(canvas, history, false, {}, cancel = {}, test = {}, apply = {},
                integer = true, setInteger = {})
        }
        val stage = compose.onNodeWithTag("layout-stage")
        val before = stage.fetchSemanticsNode().boundsInRoot
        compose.onNodeWithTag("move-Screen").performClick()
        titleFits("Game screen")
        assertEquals(before, stage.fetchSemanticsNode().boundsInRoot)
        compose.onNodeWithText("Integer scaling").assertIsDisplayed().assertIsOn()
        compose.onNodeWithText("Allow buttons over screen").assertIsDisplayed().performClick().assertIsOn()
    }

    @Test fun arrangementKeepsLargeLabelsAndTheApplyButtonReachable() {
        var applied = false
        val canvas = LayoutCanvas(320f, 480f, 160f / 144f, TouchStyle())
        val history = LayoutHistory(null)
        window {
            ArrangeButtons(canvas, history, false, {}, cancel = {}, test = {}, apply = { applied = true },
                integer = true, setInteger = {})
        }
        compose.onNodeWithTag("move-FastForward").performClick()
        compose.onNodeWithText("Fast-forward").performScrollTo()
        titleFits("Fast-forward")
        compose.onNodeWithTag("move-A").performClick()
        compose.onNodeWithContentDescription("Select multiple").performScrollTo().performClick()
        compose.onNodeWithTag("move-B").performClick()
        compose.onNodeWithText("Group").performScrollTo()
        titleFits("Group")
        compose.onNodeWithText("Group").performClick()
        compose.onNodeWithText("Ungroup").performScrollTo()
        titleFits("Ungroup")
        compose.onNodeWithContentDescription("Opacity").performScrollTo().assertIsDisplayed()
        compose.onNodeWithTag("move-Screen").performClick()
        compose.onNodeWithText("Integer scaling").performScrollTo().assertIsDisplayed().assertIsOn()
        compose.onNodeWithText("Allow buttons over screen").performScrollTo().assertIsDisplayed()
        compose.onNodeWithContentDescription("Apply").assertIsDisplayed().performClick()
        compose.runOnIdle { assertTrue(applied) }
    }

    @Test fun libraryMakesRoomForLargeText() {
        val repository = GameInstancesRepository(InstrumentationRegistry.getInstrumentation().targetContext)
        window { FeaturedGame(null, repository, {}) }
        titleFits()
        compose.onNodeWithText("Play demo").assertIsDisplayed()
    }

    @Test fun pauseMakesRoomForLargeTextAndScrollsToEveryCommand() {
        var returned = false
        val preview = ImageBitmap(160, 144)
        window {
            GameplayMenu("Cloudrise", {}, {}, {}, { returned = true }, {}, preview = preview, sound = false)
        }
        titleFits()
        compose.onNodeWithText("Return to library").performScrollTo().assertIsDisplayed().performClick()
        compose.runOnIdle { assertTrue(returned) }
    }

    @Test fun hardwareAndReloadRemainReachable() {
        var changed = false
        var discarded = false
        window {
            OptionsScreen(AppOptions(), { changed = true }, {}, emptyList(), true, {},
                pendingMachineChanges = true, onDiscardMachineChanges = { discarded = true })
        }
        compose.onNodeWithText("System & Boot").performScrollTo().assertIsDisplayed().performClick()
        compose.onNodeWithText("Apply and reload").assertIsDisplayed()
        compose.onNodeWithText("Discard pending changes").assertIsDisplayed().performClick()
        compose.runOnIdle { assertTrue(discarded); assertFalse(changed) }
    }
}
