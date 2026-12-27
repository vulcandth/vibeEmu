package com.example.vibeemua

import androidx.compose.ui.geometry.Offset
import com.example.vibeemua.Control.*
import org.junit.Assert.*
import org.junit.Test

class LayoutCanvasTest {
    private val aspect = 160f / 144f
    private val phone = LayoutCanvas(411f, 914f, aspect, TouchStyle())
    private val sizes = listOf(300f to 380f, 320f to 480f, 411f to 914f, 800f to 1280f, 360f to 192f,
        640f to 240f, 700f to 360f, 896f to 448f, 1280f to 800f, 680f to 670f)

    private fun near(expected: Offset, actual: Offset) {
        assertTrue("Expected $expected, got $actual", (actual - expected).getDistance() < .02f)
    }

    private fun check(canvas: LayoutCanvas, scene: LayoutScene, frame: Float = aspect) {
        val boxes = scene.boxes
        assertEquals(scene.layout.parts.keys, boxes.keys)
        assertEquals(frame, scene.game.width / scene.game.height, .001f)
        for ((key, box) in boxes) {
            val caption = "$key $box in ${canvas.width} × ${canvas.height}"
            assertTrue(caption, box.width > 0f && box.height > 0f && box.left >= -.01f && box.top >= -.01f)
            assertTrue(caption, box.right <= canvas.width + .01f && box.bottom <= canvas.height + .01f)
            assertFalse("$caption covers the menu", box.deflate(.01f).overlaps(canvas.menu))
            if (!canvas.wide && !(key == FastForward && canvas.isDocked(scene))) assertTrue(caption, box.top >= 51.99f)
            for ((other, that) in boxes) {
                if (key == other || scene.layout.overlay && (key == Screen || other == Screen)) continue
                if (key.face && other.face) {
                    val min = (box.width + that.width) / 1.1f * ActionPair.MIN_GAP
                    assertTrue("$caption too close to $other $that", (box.center - that.center).getDistance() >= min - .01f)
                } else assertFalse("$caption covers $other $that", box.deflate(.01f).overlaps(that))
            }
        }
    }

    @Test fun importsPreviewLayoutsWithoutMovingAnything() {
        val layout = mapOf(TouchGroup.Actions to ButtonPosition(.73f, .46f, 93, ActionPair(.5f, -.09f, false)),
            TouchGroup.FastForward to ButtonPosition(.87f, .9f, 122))
        for (mirror in listOf(true, false)) for (scale in listOf(70, 100, 120)) {
            val style = TouchStyle(size = scale, height = -72, opacity = 62, mirror = mirror,
                portrait = layout, landscape = layout)
            for ((w, h) in sizes) {
                val old = TouchBoard(w, h, aspect, style)
                val placement = old.arrange(layout)
                val canvas = LayoutCanvas(w, h, aspect, style)
                val scene = canvas.resolve(null)
                check(canvas, scene)
                assertEquals(old.game, scene.game)
                assertEquals(placement.boxes[TouchGroup.DPad], scene.boxes[DPad])
                for (button in listOf(A, B)) {
                    near(placement.actionCenter(button.action!!), scene.boxes.getValue(button).center)
                    assertEquals(62, scene.layout.parts.getValue(button).opacity)
                }
                assertEquals(placement.boxes[TouchGroup.FastForward], scene.boxes[FastForward])
                val roundTrip = canvas.resolve(scene.layout)
                for ((key, box) in scene.boxes) {
                    near(box.topLeft, roundTrip.boxes.getValue(key).topLeft)
                    near(box.bottomRight, roundTrip.boxes.getValue(key).bottomRight)
                }
            }
        }
    }

    @Test fun aAndBAreIndependentUntilGrouped() {
        val start = phone.resolve(null)
        val b = start.boxes.getValue(B).center
        val a = start.boxes.getValue(A).center
        val level = phone.resolve(phone.move(start, setOf(A), A, Offset(a.x, b.y), false))
        val moved = level.boxes.getValue(A).center
        near(b, level.boxes.getValue(B).center)
        near(Offset(ActionPair.MIN_GAP * start.boxes.getValue(DPad).width, 0f), moved - b)
        check(phone, level)
        val grouped = level.layout.grouped(setOf(A, B), true)
        assertEquals(setOf(A, B), grouped.members(B))
        val up = Offset(0f, -15f)
        val together = phone.resolve(phone.move(level.copy(layout = grouped), grouped.members(A), A, moved + up, false))
        near(moved + up, together.boxes.getValue(A).center)
        near(b + up, together.boxes.getValue(B).center)
        val smaller = phone.resolve(phone.resize(together, setOf(A, B), A, 80))
        near((moved - b) * .8f, smaller.boxes.getValue(A).center - smaller.boxes.getValue(B).center)
        assertEquals(setOf(B), smaller.layout.without(setOf(A)).members(B))
        assertEquals(setOf(B), smaller.layout.grouped(setOf(A, B), false).members(B))
        check(phone, smaller)
    }

    @Test fun screenAndKeysUseTheSameGridAndOnlyOverlapByChoice() {
        val start = phone.resolve(null)
        val moved = phone.resolve(phone.move(start, setOf(Select), Select, Offset(111f, 831f), true))
        near(Offset(112f, 832f), moved.boxes.getValue(Select).center)
        near(start.boxes.getValue(Start).center, moved.boxes.getValue(Start).center)
        val resized = phone.resolve(phone.resize(moved, setOf(Screen), Screen, 66))
        assertEquals(start.game.width * .66f, resized.game.width, .01f)
        val lcd = phone.resolve(phone.move(resized, setOf(Screen), Screen, Offset(171f, 300f), true))
        near(Offset(176f, 304f), lcd.game.center)
        val inFront = phone.resolve(phone.move(lcd, setOf(FastForward), FastForward, lcd.game.center, false))
        check(phone, inFront)
        assertFalse(phone.isDocked(inFront))
        val overlapping = phone.resolve(phone.move(inFront.copy(layout = inFront.layout.copy(overlay = true)),
            setOf(FastForward), FastForward, lcd.game.center, false))
        near(lcd.game.center, overlapping.boxes.getValue(FastForward).center)
        check(phone, phone.resolve(overlapping.layout.copy(overlay = false)))
        assertTrue(phone.isDocked(phone.resolve(phone.move(overlapping, setOf(FastForward), FastForward, Offset.Zero, false))))
    }

    @Test fun resizingAPortraitWindowDoesNotChangeTheChosenFastForwardLocation() {
        val original = phone.resolve(null)
        val tall = LayoutCanvas(520f, 2112f, aspect, TouchStyle())
        assertTrue(tall.isDocked(tall.resolve(original.layout)))
        val small = LayoutCanvas(300f, 380f, aspect, TouchStyle())
        val over = original.copy(layout = original.layout.copy(overlay = true))
        val undocked = phone.move(over, setOf(FastForward), FastForward, Offset(215f, 95f), false)
        val fitted = small.resolve(undocked)
        assertFalse(small.isDocked(fitted))
        check(small, fitted)
        near(Offset(215f, 95f), phone.resolve(undocked).boxes.getValue(FastForward).center)
    }

    @Test fun removingAndAddingDoesNotResetOtherKeysOrTheOtherOrientation() {
        val start = phone.resolve(null)
        var layout = start.layout.without(setOf(Screen, FastForward))
        assertTrue(Screen in layout.parts)
        assertFalse(FastForward in phone.resolve(layout).boxes)
        for (key in listOf(TurboA, TurboB, QuickSave, QuickLoad, ExtraA, ExtraB, FastForward)) {
            layout = requireNotNull(phone.add(phone.resolve(layout), key)) { "$key did not fit" }
            assertNull(phone.add(phone.resolve(layout), key))
            assertFalse(key in layout.available())
            check(phone, phone.resolve(layout))
        }
        val style = TouchStyle(customPortrait = layout)
        assertNull(style.custom(true))
        assertEquals(layout, style.custom(false))
        assertEquals(start, phone.resolve(PadLayout.Automatic))
    }

    @Test fun crowdedLayoutsKeepEveryControlWhenAWindowChangesSize() {
        val tablet = LayoutCanvas(800f, 1280f, aspect, TouchStyle())
        var draft = tablet.resolve(null).layout
        for (key in draft.available()) draft = requireNotNull(tablet.add(tablet.resolve(draft), key))
        assertEquals(Control.entries.toSet(), draft.parts.keys)
        val saved = tablet.resolve(draft)
        for ((w, h) in sizes) {
            val canvas = LayoutCanvas(w, h, aspect, TouchStyle())
            check(canvas, canvas.resolve(draft))
            val large = draft.change(setOf(Screen)) { it.copy(scale = 240f) }
            val fitted = canvas.resolve(large)
            check(canvas, fitted)
            assertFalse(fitted.layout.overlay)
            assertTrue(fitted.boxes.values.all { it.size.minDimension >= 15f })
        }
        assertEquals(saved, tablet.resolve(draft))
    }

    @Test fun editingAFittedLayoutMovesTheIntendedButtonInsteadOfRevertingOnTheNextFrame() {
        val initial = phone.resolve(null)
        val oversized = initial.layout.change(setOf(Screen)) { it.copy(scale = 280f) }
        val shown = phone.resolve(oversized)
        assertTrue(shown.reflowed)
        val change = Offset(10f, -25f)
        val original = shown.boxes.getValue(DPad).center
        val result = phone.move(shown, setOf(DPad), DPad, original + change, false)
        near(original + change, phone.resolve(result).boxes.getValue(DPad).center)
        val blocked = phone.move(shown, setOf(DPad), DPad, original + Offset(0f, 25f), false)
        assertEquals(shown.boxes.getValue(Select).top, phone.resolve(blocked).boxes.getValue(DPad).bottom, .01f)
        assertEquals(280f, oversized.parts.getValue(Screen).scale, .01f)
    }

    @Test fun movingAGroupPastTheScreenKeepsItsShapeAndAllOtherKeysFixed() {
        val scene = phone.resolve(null)
        val group = setOf(Start, Select, DPad)
        val selected = scene.boxes.filterKeys { it in group }
        for (point in listOf(scene.game.center, Offset(999f, 999f), Offset(-500f, 0f))) {
            val next = phone.resolve(phone.move(scene, group, Start, point, snap = true))
            check(phone, next)
            val shift = next.boxes.getValue(Start).center - selected.getValue(Start).center
            for ((key, original) in scene.boxes) near(original.center + if (key in group) shift else Offset.Zero,
                next.boxes.getValue(key).center)
        }
    }

    @Test fun dragAndScaleInSplitScreenKeepsThePauseButtonAndGameClear() {
        for ((w, h) in sizes) for (frame in listOf(aspect, 256f / 224f)) {
            val canvas = LayoutCanvas(w, h, frame, TouchStyle())
            var scene = canvas.resolve(null)
            for (key in scene.boxes.keys) {
                for (target in listOf(Offset(-20f, h), Offset(w, 0f), scene.game.center, Offset(w, h))) {
                    val before = scene
                    scene = canvas.resolve(canvas.move(scene, setOf(key), key, target, false))
                    check(canvas, scene, frame)
                    for (fixed in before.boxes.keys - key) near(before.boxes.getValue(fixed).center,
                        scene.boxes.getValue(fixed).center)
                    scene = canvas.resolve(canvas.resize(scene, setOf(key), key, 150))
                    check(canvas, scene, frame)
                }
            }
            val saved = scene.layout
            val small = LayoutCanvas(300f, 380f, aspect, TouchStyle())
            check(small, small.resolve(saved))
            assertEquals(scene, canvas.resolve(saved))
        }
    }
}
