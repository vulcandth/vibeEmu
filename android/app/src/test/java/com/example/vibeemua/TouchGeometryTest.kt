package com.example.vibeemua

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import org.junit.Assert.assertEquals
import org.junit.Test
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.sin

class TouchGeometryTest {
    private fun face(x: Float, y: Float, pair: ActionPair = ActionPair.Default): Int {
        val boxes = pair.keys.associate {
            val center = Offset(it.x * pair.width, it.y * pair.height)
            val key = if (it.action == InputAction.A) Control.A else Control.B
            key to Rect(center - Offset(.275f, .273f), ActionPair.buttonSize)
        }
        return boxes.hit(Offset(x * pair.width, y * pair.height))
    }

    @Test fun everyButtonUsesItsPaintedCenter() {
        for (key in directions) assertEquals(key.action.mask, dPadHit(key.x, key.y))
        val canvas = LayoutCanvas(411f, 914f, 160f / 144f, TouchStyle())
        val boxes = canvas.resolve(null).boxes
        for ((key, box) in boxes) if (key.face || key.menu) assertEquals(key.action!!.mask, boxes.hit(box.center))
        assertEquals(0, boxes.hit(Offset.Zero))
    }

    @Test fun diagonalsAndDeadZone() {
        assertEquals(0, dPadHit(.52f, .49f))
        assertEquals(1, dPadHit(.88f, .61f))
        assertEquals(5, dPadHit(.83f, .18f))
        assertEquals(6, dPadHit(.17f, .18f))
        assertEquals(9, dPadHit(.83f, .8f))
        assertEquals(10, dPadHit(.2f, .8f))
    }

    @Test fun rollAndConflictingSources() {
        assertEquals(0x30, face(.5f, .5f))
        assertEquals(0, face(.02f, .02f))
        assertEquals(0x35, playableMask(0x35))
        assertEquals(0xf0, playableMask(0xff))
        assertEquals(8, playableMask(11))
        assertEquals(1, playableMask(13))
    }

    @Test fun customButtonCentersControlHitsAndOverlapEvenAfterLinking() {
        for (linked in listOf(false, true)) {
            val close = ActionPair(0f, .5f, linked)
            val far = ActionPair(-.82f, .21f, linked)
            for (pair in listOf(close, far)) {
                for (key in pair.keys) {
                    assertEquals(key.action.mask, face(key.x, key.y, pair = pair))
                }
            }
            assertEquals(0x30, face(.5f, .5f, pair = close))
            assertEquals(0, face(.5f, .5f, pair = far))
        }
    }

    @Test fun trimmingEmptySpacePreservesTheOriginalActionHits() {
        for (column in 0 until 100) for (row in 0 until 100) {
            val x = (column + .5f) / 100
            val y = (row + .5f) / 100
            fun circle(cx: Float, cy: Float) = (x - cx) * (x - cx) + (y - cy) * (y - cy) <= .273f * .273f
            val a = if (circle(.725f, .385f)) 0x10 else 0
            val b = if (circle(.275f, .615f)) 0x20 else 0
            val local = (y - .5f) / ACTION_HEIGHT + .5f
            assertEquals("At $x, $y", a or b, face(x, local))
        }
    }

    @Test fun diagonalWidthsMatchThePaintedSectorsInEveryQuadrant() {
        // Half-degree samples avoid ambiguous points exactly on a boundary.
        for (width in diagonalWidths) {
            for (quarter in 0..3) for (tick in 0..179) {
                val angle = tick / 2.0 + .25
                val radians = Math.toRadians(quarter * 90 + angle)
                val x = .5f + .45f * cos(radians).toFloat()
                val y = .5f + .45f * sin(radians).toFloat()
                val horizontal = if (x > .5f) 1 else 2
                val vertical = if (y > .5f) 8 else 4
                val expected = when {
                    abs(angle - 45) < width / 2.0 -> horizontal or vertical
                    abs(x - .5f) > abs(y - .5f) -> horizontal
                    else -> vertical
                }
                assertEquals("Width $width at $quarter × 90 + $angle", expected, dPadHit(x, y, width))
            }
            assertEquals(0, dPadHit(.594f, .594f, width))
            assertEquals(0, dPadHit(1.1f, .5f, width))
        }
        assertEquals(1, dPadHit(.875f, .875f, 0))
        assertEquals(2, dPadHit(.125f, .125f, 0))
        assertEquals(9, dPadHit(.875f, .875f, 1))
    }

    @Test fun narrowZonesFavorStraightsAndWiderZonesAllowEarlierDiagonals() {
        assertEquals(9, dPadHit(.9f, .7f))
        assertEquals(1, dPadHit(.9f, .7f, 20))
        assertEquals(1, dPadHit(.9f, .6f))
        assertEquals(9, dPadHit(.9f, .6f, 70))
    }
}
