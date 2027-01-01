package com.example.vibeemua

import androidx.activity.BackEventCompat
import androidx.activity.OnBackPressedDispatcher
import androidx.activity.compose.LocalOnBackPressedDispatcherOwner
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.unit.LayoutDirection
import androidx.test.filters.SdkSuppress
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

/** Drive the same callback as an Android edge swipe, including cancellation.
 * A preview may draw the destination, but never activate it. */
class BackGestureTest {
    @get:Rule val ui = createComposeRule()

    private fun swipe(dispatcher: OnBackPressedDispatcher) {
        ui.runOnIdle {
            dispatcher.dispatchOnBackStarted(BackEventCompat(0f, 100f, 0f, BackEventCompat.EDGE_LEFT))
        }
        ui.runOnIdle {
            dispatcher.dispatchOnBackProgressed(BackEventCompat(130f, 100f, .6f, BackEventCompat.EDGE_LEFT))
        }
    }

    @Test @SdkSuppress(minSdkVersion = 26)
    fun holdingBackRevealsTheParentWithoutBlendingPages() {
        lateinit var dispatcher: OnBackPressedDispatcher
        ui.setContent {
            dispatcher = checkNotNull(LocalOnBackPressedDispatcherOwner.current).onBackPressedDispatcher
            CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
                ScreenTransition(true, { if (it) false else null }, Modifier.testTag("pages")) { detail ->
                    Box(Modifier.fillMaxSize().background(if (detail) Color.Red else Color.Blue))
                }
            }
        }
        ui.waitForIdle()
        swipe(dispatcher)
        val colors = ui.onNodeWithTag("pages").captureToImage().toPixelMap()
        assertEquals(Color.Blue, colors[colors.width / 10, colors.height / 2])
        assertEquals(Color.Red, colors[colors.width * 9 / 10, colors.height / 2])
        ui.runOnIdle { dispatcher.dispatchOnBackCancelled() }
    }

    @Test fun cancelRestoresTheCurrentPageAndCommitRunsBackJustOnce() {
        lateinit var dispatcher: OnBackPressedDispatcher
        var page by mutableStateOf("Pause")
        var actions = 0
        var resumes = 0
        val visible = mutableSetOf<String>()
        ui.setContent {
            dispatcher = checkNotNull(LocalOnBackPressedDispatcherOwner.current).onBackPressedDispatcher
            ScreenTransition(page, { if (it == "Pause") "Play" else null }) { screen ->
                DisposableEffect(screen) {
                    visible.add(screen)
                    onDispose { visible.remove(screen) }
                }
                if (screen == "Pause") PageBackHandler { actions++; page = "Play" }
                if (screen == "Play" && LocalPageActive.current) LaunchedEffect(Unit) { resumes++ }
                Text(screen)
            }
        }
        ui.waitForIdle()
        swipe(dispatcher)
        ui.runOnIdle {
            assertEquals(setOf("Pause", "Play"), visible)
            assertEquals(0, resumes)
            assertEquals(0, actions)
            dispatcher.dispatchOnBackCancelled()
        }
        ui.runOnIdle {
            assertEquals(setOf("Pause"), visible)
            assertEquals(0, resumes)
            assertEquals(0, actions)
        }
        swipe(dispatcher)
        ui.runOnIdle { dispatcher.onBackPressed() }
        ui.runOnIdle {
            assertEquals(setOf("Play"), visible)
            assertEquals(1, actions)
            assertEquals(1, resumes)
        }
    }

    @Test fun detailGesturePreviewsItsOwnListBeforeLeavingTheSection() {
        lateinit var dispatcher: OnBackPressedDispatcher
        var page by mutableStateOf("Settings")
        var item by mutableStateOf<String?>("Audio")
        var preview by mutableStateOf("")
        ui.setContent {
            dispatcher = checkNotNull(LocalOnBackPressedDispatcherOwner.current).onBackPressedDispatcher
            ScreenTransition(page, { if (it == "Settings") "Library" else null }) { screen ->
                if (screen == "Library") Text(screen)
                else DetailTransition(item, list = {
                    if (!LocalPageActive.current) SideEffect { preview = screen }
                    PageBackHandler { page = "Library" }
                    Text(screen)
                }) { title ->
                    PageBackHandler { item = null }
                    Text(title)
                }
            }
        }
        ui.waitForIdle()
        swipe(dispatcher)
        ui.runOnIdle {
            assertEquals("Settings", preview)
            assertEquals("Audio", item)
            dispatcher.onBackPressed()
        }
        ui.onNodeWithText("Settings").assertExists()
        ui.runOnIdle { dispatcher.onBackPressed() }
        ui.onNodeWithText("Library").assertExists()
    }
}
