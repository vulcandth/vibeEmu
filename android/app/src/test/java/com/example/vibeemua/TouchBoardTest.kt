package com.example.vibeemua

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import com.example.vibeemua.TouchGroup.*
import org.junit.Assert.*
import org.junit.Test

class TouchBoardTest {
    private fun checkBounds(board: TouchBoard, placement: ButtonPlacement) {
        val buttons = placement.boxes
        assertEquals(TouchGroup.entries.toSet(), buttons.keys)
        for ((group, box) in buttons) {
            assertTrue("$group has no area", box.width > 0f && box.height > 0f)
            assertFalse("$group $box covers ${board.game}", board.game.overlaps(box.deflate(.01f)))
            if (!(group == FastForward && !board.wide && box == board.defaults.boxes[group])) {
                assertTrue("$group $box outside ${board.regions}", board.regions.any {
                    it.contains(box.topLeft + Offset(.01f, .01f)) &&
                        it.contains(box.bottomRight - Offset(.01f, .01f))
                })
            }
            for ((other, target) in buttons) if (other != group) {
                assertFalse("$group $box overlaps $other $target", box.deflate(.01f).overlaps(target))
            }
        }
    }

    @Test fun adaptiveLayoutsLeaveTheDisplayAndAllOtherControlsClear() {
        val sizes = listOf(300f to 380f, 320f to 480f, 411f to 914f, 800f to 1280f, 360f to 192f,
            640f to 240f, 700f to 360f, 896f to 448f, 1280f to 800f, 680f to 670f)
        for (scale in listOf(70, 100, 120)) for (height in listOf(-100, 0, 100)) {
            val style = TouchStyle(size = scale, height = height, mirror = height < 0)
            val layout = mapOf(FastForward to ButtonPosition(.84f, .94f, 112),
                DPad to ButtonPosition(.26f, .54f, 88))
            for ((w, h) in sizes) for (aspect in listOf(160f / 144f, 256f / 224f)) {
                val board = TouchBoard(w, h, aspect, style)
                checkBounds(board, board.defaults)
                checkBounds(board, board.arrange(layout))
            }
        }
    }

    @Test fun twoPadsCanTradePlacesWithoutLosingTheirSizes() {
        val board = TouchBoard(840f, 400f, 160f / 144f, TouchStyle())
        val layout = mapOf(DPad to ButtonPosition(.88f, .5f, 96), Actions to ButtonPosition(.12f, .5f, 92))
        val buttons = board.arrange(layout)
        checkBounds(board, buttons)
        assertTrue(buttons.boxes.getValue(DPad).left >= board.game.right)
        assertTrue(buttons.boxes.getValue(Actions).right <= board.game.left)
        assertEquals(board.defaults.boxes.getValue(DPad).width * .96f, buttons.boxes.getValue(DPad).width, .01f)
    }

    @Test fun customAnglesRespectTheScreenAndResizeWithoutLosingTheLayout() {
        val original = mapOf(Actions to ButtonPosition(.74f, .52f, 90, ActionPair(.1f, -2.15f, false)))
        val tall = TouchBoard(411f, 1280f, 160f / 144f, TouchStyle())
        val tiny = TouchBoard(300f, 380f, 256f / 224f, TouchStyle())
        val before = tall.arrange(original)
        assertEquals(original.getValue(Actions).pair, before.pair)
        val fitted = tiny.arrange(original)
        assertEquals(ActionPair.Default.copy(linked = false), fitted.pair)
        checkBounds(tiny, fitted)
        assertEquals(before, tall.arrange(original))
    }
}
