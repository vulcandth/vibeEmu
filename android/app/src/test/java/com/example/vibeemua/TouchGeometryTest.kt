package com.example.vibeemua

import org.junit.Assert.assertEquals
import org.junit.Test

class TouchGeometryTest {
    @Test fun everyButtonUsesItsPaintedCenter() {
        PadKind.entries.forEach { kind ->
            kind.keys.forEach { key ->
                assertEquals(key.action.label, key.action.mask, kind.hit(key.x, key.y))
            }
            assertEquals(0, kind.hit(-.01f, .5f))
            assertEquals(0, kind.hit(.5f, 1.01f))
        }
    }

    @Test fun diagonalsAndDeadZone() {
        val cross = PadKind.Cross
        assertEquals(0, cross.hit(.52f, .49f))
        assertEquals(1, cross.hit(.88f, .61f))
        assertEquals(5, cross.hit(.83f, .18f))
        assertEquals(6, cross.hit(.17f, .18f))
        assertEquals(9, cross.hit(.83f, .8f))
        assertEquals(10, cross.hit(.2f, .8f))
    }

    @Test fun rollAndConflictingSources() {
        assertEquals(0x30, PadKind.Face.hit(.5f, .5f))
        assertEquals(0, PadKind.Face.hit(.02f, .02f))
        assertEquals(0x35, playableMask(0x35))
        assertEquals(0xf0, playableMask(0xff))
        assertEquals(8, playableMask(11))
        assertEquals(1, playableMask(13))
    }
}
