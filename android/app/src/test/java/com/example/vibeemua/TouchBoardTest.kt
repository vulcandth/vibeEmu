package com.example.vibeemua

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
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

    @Test fun changesStayInTheirOwnOrientation() {
        val portrait = TouchBoard(411f, 900f, 160f / 144f, TouchStyle())
        val landscape = TouchBoard(900f, 411f, 160f / 144f, TouchStyle())
        assertFalse(portrait.wide)
        assertTrue(landscape.wide)
        assertEquals(Rect(307f, 2f, 355f, 50f), portrait.defaults.boxes[FastForward])
        val change = portrait.place(emptyMap(), portrait.defaults, FastForward, Offset(355f, 792f), 132)
        val style = TouchStyle(portrait = change)
        assertTrue(style.layout(landscape.wide).isEmpty())
        val buttons = portrait.arrange(style.layout(portrait.wide))
        assertEquals(63.36f, buttons.boxes.getValue(FastForward).width, .01f)
        assertEquals(portrait.defaults.boxes - FastForward, buttons.boxes - FastForward)
        assertEquals(portrait.defaults, portrait.arrange(change - FastForward))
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
                checkBounds(board, board.arrange(layout))
                for (group in TouchGroup.entries) {
                    for (target in listOf(Offset(-20f, h), Offset(w, 0f), board.game.center, Offset(w, h))) {
                        val old = board.arrange(layout)
                        layout = board.place(layout, old, group, target, group.sizes.last)
                        checkBounds(board, board.arrange(layout))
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
                val bounds = board.arrange(layout)
                checkBounds(board, bounds)
                val speed = bounds.boxes.getValue(FastForward)
                val menu = bounds.boxes.getValue(StartSelect)
                val preview = board.preview(layout, Size(360f, 250f)).boxes
                assertTrue(preview.getValue(FastForward).top >= preview.getValue(Actions).bottom - .01f)
                for (button in preview.values) {
                    assertTrue(button.left >= -.01f && button.right <= 360.01f)
                    assertTrue(button.top >= -.01f && button.bottom <= 250.01f)
                }
                assertEquals("Wrong side at $w × $h", mirror, speed.center.x < w / 2)
                assertTrue("Fast-forward $speed should be below A/B at $w × $h",
                    speed.top >= bounds.boxes.getValue(Actions).bottom - .01f)
                if (!board.wide) assertEquals(menu.center.y, speed.center.y, .01f)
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

    private fun near(expected: Offset, actual: Offset) {
        assertTrue("Expected $expected, got $actual", (actual - expected).getDistance() < .01f)
    }

    @Test fun onlyTheDraggedButtonMovesAndRelinkingKeepsTheNewAngle() {
        val a = InputAction.A
        val b = InputAction.B
        for (mirror in listOf(false, true)) {
            for ((w, h) in listOf(411f to 914f, 914f to 411f, 1280f to 800f)) {
                val board = TouchBoard(w, h, 160f / 144f, TouchStyle(mirror = mirror))
                val old = board.place(emptyMap(), board.defaults, Actions, board.defaults.boxes.getValue(Actions).center, 88)
                val original = board.arrange(old)
                val split = board.toggleLink(old)
                val unlocked = board.arrange(split)
                assertFalse(unlocked.pair.linked)
                assertEquals(old, board.toggleLink(split))
                val startA = original.actionCenter(a)
                val startB = original.actionCenter(b)
                near(startA, unlocked.actionCenter(a))
                near(startB, unlocked.actionCenter(b))
                assertEquals(split, board.moveAction(split, unlocked, a, startB))
                val newA = startA - Offset(0f, 18f)
                val moveA = board.moveAction(split, unlocked, a, newA)
                val afterA = board.arrange(moveA)
                near(startB, afterA.actionCenter(b))
                near(newA, afterA.actionCenter(a))
                val newB = startB + Offset(0f, 14f)
                val moveB = board.moveAction(moveA, afterA, b, newB)
                val linked = board.toggleLink(moveB)
                val afterB = board.arrange(linked)
                assertTrue(afterB.pair.linked)
                near(newA, afterB.actionCenter(a))
                near(newB, afterB.actionCenter(b))
                assertEquals(old.getValue(Actions).percent, linked.getValue(Actions).percent)
                val shift = Offset(0f, 10f)
                val drag = board.place(linked, afterB, Actions, afterB.boxes.getValue(Actions).center + shift)
                val together = board.arrange(drag)
                near(newA + shift, together.actionCenter(a))
                near(newB + shift, together.actionCenter(b))
                checkBounds(board, together)
                val preview = board.preview(drag, Size(300f, 210f))
                assertEquals(together.pair, preview.pair)
                near((newA - newB) / together.unit, (preview.actionCenter(a) - preview.actionCenter(b)) / preview.unit)
            }
        }
    }

    @Test fun slidingAIntoLineWithBAllowsOneThumbToHoldBoth() {
        val board = TouchBoard(411f, 914f, 160f / 144f, TouchStyle())
        val split = board.toggleLink(emptyMap())
        val buttons = board.arrange(split)
        val a = buttons.actionCenter(InputAction.A)
        val b = buttons.actionCenter(InputAction.B)
        val level = board.moveAction(split, buttons, InputAction.A, Offset(a.x, b.y))
        val after = board.arrange(level)
        val gap = after.actionCenter(InputAction.A) - after.actionCenter(InputAction.B)
        near(b, after.actionCenter(InputAction.B))
        near(Offset(ActionPair.MIN_GAP * buttons.unit, 0f), gap)
        assertEquals(after.pair, ActionPair.restore(after.pair.dx, after.pair.dy, false))
        assertEquals(0x30, PadKind.Face.hit(.5f, .5f, pair = after.pair))
        checkBounds(board, after)
    }

    @Test fun customAnglesRespectTheScreenAndResizeWithoutLosingTheLayout() {
        val phone = TouchBoard(411f, 1280f, 160f / 144f, TouchStyle())
        val split = phone.toggleLink(emptyMap())
        assertTrue(phone.toggleLink(split).isEmpty())
        val original = phone.arrange(split)
        val stretched = phone.moveAction(split, original, InputAction.A, Offset(411f, 0f))
        val tall = phone.arrange(stretched)
        val tiny = TouchBoard(300f, 380f, 256f / 224f, TouchStyle())
        assertTrue(tall.pair.height * tiny.defaults.unit * .7f > tiny.regions.single().height)
        val fitted = tiny.arrange(stretched)
        assertEquals(ActionPair.Default.copy(linked = false), fitted.pair)
        checkBounds(tiny, fitted)
        assertEquals(tall, phone.arrange(stretched))

        for (board in listOf(phone, tiny, TouchBoard(720f, 320f, 160f / 144f, TouchStyle(mirror = true)))) {
            var layout = board.toggleLink(board.nearActions(emptyMap(), board.defaults))
            for (key in listOf(InputAction.A, InputAction.B)) {
                for (point in listOf(Offset.Zero, Offset(999f, 0f), Offset(999f, 999f), board.game.center)) {
                    val before = board.arrange(layout)
                    layout = board.moveAction(layout, before, key, point)
                    val after = board.arrange(layout)
                    val fixed = if (key == InputAction.A) InputAction.B else InputAction.A
                    near(before.actionCenter(fixed), after.actionCenter(fixed))
                    checkBounds(board, after)
                }
            }
        }
    }
}
