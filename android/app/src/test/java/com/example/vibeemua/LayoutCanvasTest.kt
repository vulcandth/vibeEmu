package com.example.vibeemua

import androidx.compose.ui.geometry.Offset
import com.example.vibeemua.Control.*
import kotlin.math.roundToInt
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

    @Test fun previewMatchesThePlayerInPhysicalPixelsAfterResizingAndRotating() {
        for (frame in listOf(FrameSize(160, 144), FrameSize(256, 224))) {
            for ((w, h) in listOf(411f to 914f, 914f to 411f, 640f to 240f)) {
                val canvas = LayoutCanvas(w, h, frame.aspect, TouchStyle())
                val start = canvas.resolve(null)
                for (percent in listOf(42, 71, 89, 100, 122)) {
                    val layout = canvas.resize(start, setOf(Screen), Screen, percent)
                    val screen = canvas.resolve(layout).game
                    for (density in listOf(1f, 1.75f, 2.625f, 3f)) {
                        val width = (screen.width * density).roundToInt()
                        val height = (screen.height * density).roundToInt()
                        val preview = LayoutLcd(frame, width, height, integer = true)
                        val n = minOf(width / frame.width, height / frame.height)
                        if (n == 0) {
                            assertEquals("Fit", preview.scaleLabel)
                            assertEquals(frame.fit(width, height, false), preview.content)
                        } else {
                            assertEquals("${n}×", preview.scaleLabel)
                            val dw = n * frame.width
                            val dh = n * frame.height
                            assertEquals(DisplayBounds((width - dw) / 2, (height - dh) / 2, dw, dh), preview.content)
                        }
                        assertNull(LayoutLcd(frame, width, height, integer = false).scaleLabel)
                    }
                }
            }
        }
    }

    @Test fun everyIntegerStopFitsTheActualFrameAndKeepsOtherControlsInPlace() {
        for (frame in listOf(FrameSize.LCD, FrameSize(256, 224))) for ((w, h) in sizes) {
            val canvas = LayoutCanvas(w, h, frame.aspect, TouchStyle())
            val initial = canvas.resolve(null)
            for (overlay in listOf(false, true)) for (density in listOf(1f, 1.75f, 2.625f, 3.5f)) {
                val start = canvas.resolve(initial.layout.copy(overlay = overlay))
                val stops = canvas.screenStops(start, frame, density)
                val first = if ((start.game.width * density).roundToInt() < frame.width ||
                    (start.game.height * density).roundToInt() < frame.height) 0 else 1
                val max = minOf((w * density).roundToInt() / frame.width, (h * density).roundToInt() / frame.height)
                assertEquals((first..stops.keys.last()).toList(), stops.keys.toList())
                if (overlay) assertEquals(max, stops.keys.last())
                for ((n, layout) in stops) {
                    val next = canvas.resolve(layout)
                    val width = (next.game.width * density).roundToInt()
                    val height = (next.game.height * density).roundToInt()
                    val lcd = LayoutLcd(frame, width, height, true)
                    val case = "$w × $h, $frame at $density, overlay=$overlay, scale=$n"
                    assertEquals(case, n, lcd.multiple)
                    if (n == 0) {
                        assertEquals(start.layout, layout)
                        assertEquals("Fit", lcd.scaleLabel)
                    } else {
                        assertEquals(case, frame.width * n, width)
                        assertEquals(case, frame.height * n, height)
                        assertEquals(case, "${n}×", lcd.scaleLabel)
                    }
                    for (key in start.boxes.keys - Screen)
                        near(start.boxes.getValue(key).center, next.boxes.getValue(key).center)
                    check(canvas, next, frame.aspect)
                }
            }
        }
    }

    @Test fun integerStopsEndAtFixedControlsUnlessOverlayIsAllowed() {
        val start = phone.resolve(null)
        val stops = phone.screenStops(start, FrameSize.LCD, 2.625f)
        assertEquals((1..6).toList(), stops.keys.toList())
        val small = LayoutCanvas(300f, 380f, 256f / 224f, TouchStyle())
        val fit = small.resolve(null)
        assertEquals(mapOf(0 to fit.layout), small.screenStops(fit, FrameSize(256, 224), 1f))
    }

    @Test fun pauseMovesToBothScreenEdgesAndCannotBeRemoved() {
        for ((width, height) in listOf(411f to 914f, 896f to 448f)) {
            val canvas = LayoutCanvas(width, height, aspect, TouchStyle())
            val legacy = PadLayout(mapOf(Screen to ControlSpec(Offset(.5f, .5f), 50f)))
            val scene = canvas.resolve(legacy)
            assertFalse(Pause in legacy.parts)
            assertEquals(canvas.menu, scene.boxes[Pause])
            assertEquals(scene.layout, scene.layout.without(setOf(Pause)))
            for (y in listOf(0f, height)) {
                val moved = canvas.resolve(canvas.move(scene, setOf(Pause), Pause, Offset(width / 2, y), false))
                near(Offset(width / 2, if (y == 0f) 24f else height - 24f), moved.boxes.getValue(Pause).center)
                check(canvas, moved)
                val resized = canvas.resolve(canvas.resize(moved, setOf(Pause), Pause, 140))
                assertEquals(67.2f, resized.boxes.getValue(Pause).width, .02f)
            }
            for (y in listOf(scene.game.top, scene.game.bottom)) {
                val result = canvas.resolve(canvas.move(scene, setOf(Pause), Pause, Offset(width / 2, y), false))
                val box = result.boxes.getValue(Pause)
                assertEquals(y, if (y == scene.game.top) box.bottom else box.top, .02f)
            }
        }
    }

    @Test fun roundToolsHaveTheSameTargetsAtAnyChosenScale() {
        for (canvas in listOf(phone, LayoutCanvas(896f, 448f, aspect, TouchStyle()))) {
            val tools = Control.entries.filter { it.roundTool }
            for (key in tools) for (scale in listOf(100f, 125f, 150f)) {
                val spec = ControlSpec(Offset(.72f, .75f), scale)
                val layout = PadLayout(mapOf(Screen to ControlSpec(Offset(.4f, .35f), 32f), key to spec))
                val scene = canvas.resolve(layout)
                val box = scene.boxes.getValue(key)
                assertEquals(key.label, 48f * scale / 100, box.width, .01f)
                assertEquals(key.label, box.width, box.height, .01f)
                near(Offset(canvas.width * spec.center.x, canvas.height * spec.center.y), box.center)
                assertEquals(spec, scene.layout.parts[key])
                check(canvas, scene)
            }
        }
    }

    @Test fun halfPixelSizesRoundTheSameWayAtDifferentPositions() {
        val density = 420f / 160
        val canvas = LayoutCanvas(2400 / density, 1080 / density, aspect, TouchStyle())
        val layout = PadLayout(mapOf(
            Screen to ControlSpec(Offset(.5f, .82f), 20f),
            FastForward to ControlSpec(Offset(.125f, 1f / 6), 125f),
            Restart to ControlSpec(Offset(.375f, 1f / 6), 125f),
        ))
        val scene = canvas.resolve(layout)
        for (key in listOf(FastForward, Restart)) {
            val size = scene.boxes.getValue(key).buttonSize()
            assertEquals(158, (size.width * density).roundToInt())
            assertEquals(158, (size.height * density).roundToInt())
        }
    }

    @Test fun eachExtraKeyMatchesItsOriginalInPortraitAndLandscape() {
        for (canvas in listOf(phone, LayoutCanvas(896f, 448f, aspect, TouchStyle()))) {
            for (key in listOf(A, B, Start, Select, ExtraA, ExtraB, ExtraStart, ExtraSelect, TurboA, TurboB, DPad)) {
                val reference = when {
                    key.turbo || key.face -> A
                    key.menu -> Start
                    else -> DPad
                }
                val base = canvas.resolve(null).boxes.getValue(reference).size
                for (percent in listOf(100f, 125f, 150f)) {
                    val parts = mapOf(
                        Screen to ControlSpec(Offset(.5f, .2f), 20f),
                        key to ControlSpec(Offset(.5f, .7f), percent),
                    )
                    val box = canvas.resolve(PadLayout(parts)).boxes.getValue(key)
                    assertEquals(key.label, base.width * percent / 100, box.width, .01f)
                    assertEquals(key.label, base.height * percent / 100, box.height, .01f)
                }
            }
        }
    }

    @Test fun matchingFaceAndTurboSizesAndPreservedLegacyScale() {
        for (canvas in listOf(phone, LayoutCanvas(896f, 448f, aspect, TouchStyle()))) {
            val start = canvas.resolve(null)
            for ((key, regular) in listOf(TurboA to A, TurboB to B)) {
                val layout = PadLayout(mapOf(
                    Screen to ControlSpec(Offset(.50f, .5f), 34f),
                    key to ControlSpec(Offset(.75f, .75f)),
                ))
                val face = start.boxes.getValue(regular)
                val same = canvas.resolve(layout).boxes.getValue(key)
                assertEquals(face.width, same.width, .01f)
                assertEquals(face.height, same.height, .01f)
                val legacy = layout.change(setOf(key)) { it.copy(scale = 120f, legacyTurbo = true) }
                val old = canvas.resolve(legacy)
                assertEquals(86.4f, old.boxes.getValue(key).width, .01f)
                val moved = canvas.move(old, setOf(key), key, Offset(canvas.width * .7f, 60f), false)
                assertTrue(moved.parts.getValue(key).legacyTurbo)
                val reset = canvas.resize(old, setOf(key), key, 100)
                assertEquals(face.width, canvas.resolve(reset).boxes.getValue(key).width, .01f)
                assertFalse(reset.parts.getValue(key).legacyTurbo)
            }
        }
    }

    private fun check(canvas: LayoutCanvas, scene: LayoutScene, frame: Float = aspect) {
        val boxes = scene.boxes
        assertTrue(Pause in boxes)
        val status = canvas.statusBox(scene)
        assertEquals(scene.layout.parts.keys, boxes.keys)
        assertEquals(frame, scene.game.width / scene.game.height, .001f)
        for ((key, box) in boxes) {
            val caption = "$key $box in ${canvas.width} × ${canvas.height}"
            assertTrue(caption, box.width > 0f && box.height > 0f && box.left >= -.01f && box.top >= -.01f)
            assertTrue(caption, box.right <= canvas.width + .01f && box.bottom <= canvas.height + .01f)
            if (status != null) assertFalse("$caption covers status", box.deflate(.02f).overlaps(status))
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

    @Test fun gridPointsAndControlsHaveSymmetricMarginsAtEverySize() {
        for ((width, height) in sizes + listOf(412.5f to 867.3f, 914f to 411f)) {
            val canvas = LayoutCanvas(width, height, aspect, TouchStyle())
            val center = Offset(width, height) / 2f
            near(center, canvas.snapPoint(center))
            val corner = Offset(39f, height - 55f)
            val left = canvas.snapPoint(corner)
            val right = canvas.snapPoint(Offset(width - corner.x, corner.y))
            near(Offset(width - right.x, right.y), left)
            near(center * 2f - left, canvas.snapPoint(center * 2f - corner))
            val steps = (left - canvas.gridStart) / GRID_DP
            near(Offset(steps.x.roundToInt().toFloat(), steps.y.roundToInt().toFloat()), steps)
        }
    }

    @Test fun mirroredDragsPutEqualSizeRoundButtonsAtEqualDistancesFromTheEdge() {
        val start = phone.resolve(null)
        val room = start.layout.copy(parts = start.layout.parts.filterKeys { it in setOf(A, B, Screen, Pause) })
        val pair = phone.resolve(room)
        val left = phone.resolve(phone.move(pair, setOf(B), B, Offset(56f, 850f), true))
        val right = phone.resolve(phone.move(left, setOf(A), A, Offset(411f - 56f, 850f), true))
        val a = right.boxes.getValue(A)
        val b = right.boxes.getValue(B)
        assertEquals(b.left, 411f - a.right, .01f)
        assertEquals(b.bottom, a.bottom, .01f)
        near(phone.snapPoint(Offset(56f, 850f)), b.center)
    }

    @Test fun screenAndKeysUseTheSameGridAndOnlyOverlapByChoice() {
        val start = phone.resolve(null)
        val moved = phone.resolve(phone.move(start, setOf(Select), Select, Offset(111f, 831f), true))
        near(Offset(109.5f, 825f), moved.boxes.getValue(Select).center)
        near(start.boxes.getValue(Start).center, moved.boxes.getValue(Start).center)
        val resized = phone.resolve(phone.resize(moved, setOf(Screen), Screen, 66))
        assertEquals(start.game.width * .66f, resized.game.width, .01f)
        val lcd = phone.resolve(phone.move(resized, setOf(Screen), Screen, Offset(171f, 300f), true))
        near(Offset(173.5f, 297f), lcd.game.center)
        val inFront = phone.resolve(phone.move(lcd, setOf(FastForward), FastForward, lcd.game.center, false))
        check(phone, inFront)
        assertNotEquals(start.boxes[FastForward], inFront.boxes[FastForward])
        val overlapping = phone.resolve(phone.move(inFront.copy(layout = inFront.layout.copy(overlay = true)),
            setOf(FastForward), FastForward, lcd.game.center, false))
        near(lcd.game.center, overlapping.boxes.getValue(FastForward).center)
        check(phone, phone.resolve(overlapping.layout.copy(overlay = false)))
        val top = phone.resolve(phone.move(overlapping, setOf(FastForward), FastForward, Offset.Zero, false))
        near(Offset.Zero, top.boxes.getValue(FastForward).topLeft)
    }

    @Test fun resizingAPortraitWindowDoesNotChangeTheChosenFastForwardLocation() {
        val original = phone.resolve(null)
        val tall = LayoutCanvas(520f, 2112f, aspect, TouchStyle())
        assertEquals(tall.resolve(null).boxes[FastForward], tall.resolve(original.layout).boxes[FastForward])
        val small = LayoutCanvas(300f, 380f, aspect, TouchStyle())
        val over = original.copy(layout = original.layout.copy(overlay = true))
        val undocked = phone.move(over, setOf(FastForward), FastForward, Offset(215f, 95f), false)
        val fitted = small.resolve(undocked)
        assertNotEquals(small.resolve(null).boxes[FastForward], fitted.boxes[FastForward])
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
