package com.example.vibeemua

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import com.example.vibeemua.TouchGroup.*
import org.junit.Assert.*
import org.junit.Test

class TouchBoardTest {
    private fun checkBounds(board: TouchBoard, buttons: ButtonBounds) {
        assertEquals(TouchGroup.entries.toSet(), buttons.keys)
        for ((group, box) in buttons) {
            assertTrue("$group has no area", box.width > 0f && box.height > 0f)
            assertFalse("$group $box covers ${board.game}", board.game.overlaps(box.deflate(.01f)))
            if (!(group == FastForward && !board.wide && box == board.defaults[group])) {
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

    @Test fun changesStayInTheirOwnOrientation() {
        val portrait = TouchBoard(411f, 900f, 160f / 144f, TouchStyle())
        val landscape = TouchBoard(900f, 411f, 160f / 144f, TouchStyle())
        assertFalse(portrait.wide)
        assertTrue(landscape.wide)
        assertEquals(Rect(307f, 2f, 355f, 50f), portrait.defaults[FastForward])
        val change = portrait.place(emptyMap(), portrait.defaults, FastForward, Offset(355f, 792f), 132)
        val style = TouchStyle(portrait = change)
        assertTrue(style.layout(landscape.wide).isEmpty())
        val buttons = portrait.bounds(style.layout(portrait.wide))
        assertEquals(63.36f, buttons.getValue(FastForward).width, .01f)
        assertEquals(portrait.defaults - FastForward, buttons - FastForward)
        assertEquals(portrait.defaults, portrait.bounds(change - FastForward))
        checkBounds(portrait, buttons)
    }

    @Test fun adaptiveLayoutsLeaveTheDisplayAndAllOtherControlsClear() {
        val sizes = listOf(300f to 380f, 320f to 480f, 411f to 914f, 800f to 1280f, 360f to 192f,
            640f to 240f, 700f to 360f, 896f to 448f, 1280f to 800f, 680f to 670f)
        for (scale in listOf(70, 100, 120)) for (height in listOf(-100, 0, 100)) {
            val style = TouchStyle(size = scale, height = height, mirror = height < 0)
            var layout: ButtonLayout = emptyMap()
            for ((w, h) in sizes) for (aspect in listOf(160f / 144f, 256f / 224f)) {
                val board = TouchBoard(w, h, aspect, style)
                checkBounds(board, board.defaults)
                checkBounds(board, board.bounds(layout))
                for (group in TouchGroup.entries) {
                    for (target in listOf(Offset(-20f, h), Offset(w, 0f), board.game.center, Offset(w, h))) {
                        val old = board.bounds(layout)
                        layout = board.place(layout, old, group, target, group.sizes.last)
                        checkBounds(board, board.bounds(layout))
                    }
                }
            }
        }
    }

    @Test fun fastForwardShortcutSitsBesideStartOrBetweenRows() {
        for (mirror in listOf(false, true)) {
            for ((w, h) in listOf(411f to 914f, 320f to 560f, 720f to 320f, 914f to 411f)) {
                val board = TouchBoard(w, h, 160f / 144f, TouchStyle(mirror = mirror))
                val layout = board.nearActions(emptyMap(), board.defaults)
                val bounds = board.bounds(layout)
                checkBounds(board, bounds)
                val speed = bounds.getValue(FastForward)
                val menu = bounds.getValue(StartSelect)
                val preview = board.preview(layout, Size(360f, 250f))
                assertTrue(preview.getValue(FastForward).top >= preview.getValue(Actions).bottom - .01f)
                for (button in preview.values) {
                    assertTrue(button.left >= -.01f && button.right <= 360.01f)
                    assertTrue(button.top >= -.01f && button.bottom <= 250.01f)
                }
                assertEquals("Wrong side at $w × $h", mirror, speed.center.x < w / 2)
                assertTrue("Fast-forward $speed should be below A/B at $w × $h",
                    speed.top >= bounds.getValue(Actions).bottom - .01f)
                if (!board.wide) assertEquals(menu.center.y, speed.center.y, .01f)
            }
        }
    }

    @Test fun twoPadsCanTradePlacesWithoutLosingTheirSizes() {
        val board = TouchBoard(840f, 400f, 160f / 144f, TouchStyle())
        val layout = mapOf(DPad to ButtonPosition(.88f, .5f, 96), Actions to ButtonPosition(.12f, .5f, 92))
        val buttons = board.bounds(layout)
        checkBounds(board, buttons)
        assertTrue(buttons.getValue(DPad).left >= board.game.right)
        assertTrue(buttons.getValue(Actions).right <= board.game.left)
        assertEquals(board.defaults.getValue(DPad).width * .96f, buttons.getValue(DPad).width, .01f)
    }
}
