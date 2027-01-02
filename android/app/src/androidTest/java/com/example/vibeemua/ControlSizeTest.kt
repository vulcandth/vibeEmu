package com.example.vibeemua

import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.*
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import androidx.test.filters.SdkSuppress
import com.example.vibeemua.Control.*
import com.example.vibeemua.ui.theme.Shell
import com.example.vibeemua.ui.theme.VibeEmuATheme
import kotlin.math.roundToInt
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class ControlSizeTest {
    @get:Rule val ui = createComposeRule()

    // Equal hit boxes can still draw different circles or padded icons.
    @Test @SdkSuppress(minSdkVersion = 26)
    fun roundToolsUseTheSameTargetFaceAndIconSize() {
        val tools = listOf(FastForward, Restart, Slow, Pause, QuickLoad, QuickSave, Screenshot, Mute)
        val touch = TouchInput()
        var scale by mutableIntStateOf(100)
        ui.setContent {
            val parts = tools.mapIndexed { i, key ->
                key to ControlSpec(Offset((i % 4 + .5f) / 4, (i / 4 + .5f) / 3), scale.toFloat())
            }.toMap()
            val layout = PadLayout(parts + (Screen to ControlSpec(Offset(.5f, .82f), 20f)))
            VibeEmuATheme {
                PlayerLayout("Test", FrameSize.LCD, touch,
                    TouchStyle(customPortrait = layout, customLandscape = layout), true, true,
                    {}, false, {}, null, soundEnabled = scale == 100) { Box(it) }
            }
        }

        for (percent in listOf(100, 125, 150)) {
            ui.runOnIdle { scale = percent }
            // Compare all eight buttons in the same frame. A separate capture
            // per button forces a full window redraw each time.
            val image = ui.onRoot().captureToImage()
            val target = with(ui.density) { 48.dp.toPx() * percent / 100 }
            for (key in tools) {
                val label = when {
                    key == Pause -> "Menu"
                    key == Mute && percent != 100 -> "Unmute"
                    else -> key.label
                }
                val bounds = ui.onNodeWithContentDescription(label).fetchSemanticsNode().boundsInRoot
                val pixels = image.toPixelMap(bounds.left.roundToInt(), bounds.top.roundToInt(),
                    bounds.width.roundToInt(), bounds.height.roundToInt())
                val faceWidth = (0 until pixels.width).count { pixels[it, pixels.height / 2].blue > Shell.blue + .06f }
                val faceHeight = (0 until pixels.height).count { pixels[pixels.width / 2, it].blue > Shell.blue + .06f }
                val ink = android.graphics.Rect()
                for (y in 0 until pixels.height) for (x in 0 until pixels.width) {
                    if (pixels[x, y].red > .55f) ink.union(x, y, x + 1, y + 1)
                }
                val message = "$label at $percent%: target ${pixels.width}×${pixels.height}, " +
                    "face ${faceWidth}×$faceHeight, icon ${ink.width()}×${ink.height()}"
                assertEquals(message, target.roundToInt(), pixels.width)
                assertEquals(message, target.roundToInt(), pixels.height)
                assertEquals(message, target * 34 / 48, faceWidth.toFloat(), 1f)
                assertEquals(message, faceWidth, faceHeight)
                assertEquals(message, target * 18 / 48, maxOf(ink.width(), ink.height()).toFloat(), 1.5f)
            }
        }
    }
}
