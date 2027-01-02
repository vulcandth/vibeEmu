package com.example.vibeemua

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathBuilder
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

/** Original 24 dp icons. The touch controls occupy 20 units on their longest axis. */
internal object PlayerIcons {
    private fun lineIcon(name: String, width: Float = 1.95f, draw: PathBuilder.() -> Unit) =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
            path(stroke = SolidColor(Color.Black), strokeLineWidth = width,
                strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round, pathBuilder = draw)
        }.build()

    val Pause = lineIcon("Pause", width = 4f) {
        for (x in listOf(8f, 16f)) {
            moveTo(x, 4f)
            lineTo(x, 20f)
        }
    }

    private fun speedIcon(name: String, slow: Boolean) =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
            path(fill = SolidColor(Color.Black)) {
                if (slow) for (x in listOf(2f, 7f)) {
                    moveTo(x, 5f)
                    lineTo(x + 2f, 5f)
                    lineTo(x + 2f, 19f)
                    lineTo(x, 19f)
                    close()
                }
                for (x in if (slow) listOf(12f) else listOf(2f, 12f)) {
                    moveTo(x, 5f)
                    lineTo(x + 10f, 12f)
                    lineTo(x, 19f)
                    close()
                }
            }
        }.build()

    val FastForward = speedIcon("Fast-forward", slow = false)
    val Slow = speedIcon("Slow down", slow = true)

    private fun stateIcon(name: String, save: Boolean) = lineIcon(name) {
        moveTo(3f, 16f)
        lineTo(3f, 21f)
        lineTo(21f, 21f)
        lineTo(21f, 16f)
        moveTo(12f, 3f)
        lineTo(12f, 16f)
        val tip = if (save) 16f else 3f
        val end = if (save) 10.5f else 8.5f
        moveTo(6.5f, end)
        lineTo(12f, tip)
        lineTo(17.5f, end)
    }

    val QuickSave = stateIcon("Quick save", save = true)
    val QuickLoad = stateIcon("Quick load", save = false)

    val Restart = lineIcon("Restart") {
        moveTo(21f, 13f)
        curveTo(20.5f, 17.5f, 16.7f, 21f, 12f, 21f)
        curveTo(7f, 21f, 3f, 17f, 3f, 12f)
        curveTo(3f, 7f, 7f, 3f, 12f, 3f)
        curveTo(16f, 3f, 18.5f, 5f, 21f, 9f)
        moveTo(21f, 3f)
        lineTo(21f, 9f)
        lineTo(15f, 9f)
    }

    val Undo = lineIcon("Undo") {
        moveTo(9f, 5f)
        lineTo(3f, 11f)
        lineTo(9f, 17f)
        moveTo(4f, 11f)
        lineTo(13f, 11f)
        curveTo(18f, 11f, 21f, 14f, 21f, 19f)
    }

    val Redo = lineIcon("Redo") {
        moveTo(15f, 5f)
        lineTo(21f, 11f)
        lineTo(15f, 17f)
        moveTo(20f, 11f)
        lineTo(11f, 11f)
        curveTo(6f, 11f, 3f, 14f, 3f, 19f)
    }

    val Snap = lineIcon("Snap to grid") {
        for (p in listOf(8f, 16f)) {
            moveTo(3f, p)
            lineTo(21f, p)
            moveTo(p, 3f)
            lineTo(p, 21f)
        }
    }

    val Multiple = lineIcon("Select multiple") {
        moveTo(3f, 8f)
        lineTo(3f, 21f)
        lineTo(16f, 21f)
        moveTo(7f, 3f)
        lineTo(21f, 3f)
        lineTo(21f, 17f)
        lineTo(7f, 17f)
        close()
        moveTo(10f, 10f)
        lineTo(13f, 13f)
        lineTo(18f, 7f)
    }

    val Cheats = lineIcon("Cheats") {
        moveTo(7f, 6f)
        lineTo(2f, 12f)
        lineTo(7f, 18f)
        moveTo(17f, 6f)
        lineTo(22f, 12f)
        lineTo(17f, 18f)
        moveTo(14f, 4f)
        lineTo(10f, 20f)
    }

    val Trophy = lineIcon("Achievements") {
        moveTo(6f, 3f)
        lineTo(18f, 3f)
        lineTo(18f, 8f)
        curveTo(18f, 17f, 6f, 17f, 6f, 8f)
        close()
        moveTo(6f, 5f)
        lineTo(2f, 5f)
        curveTo(2f, 10f, 4f, 11f, 6.5f, 11f)
        moveTo(18f, 5f)
        lineTo(22f, 5f)
        curveTo(22f, 10f, 20f, 11f, 17.5f, 11f)
        moveTo(12f, 15f)
        lineTo(12f, 20f)
        moveTo(7f, 21f)
        lineTo(17f, 21f)
    }

    val Printer = lineIcon("Printer") {
        moveTo(6f, 8f)
        lineTo(6f, 3f)
        lineTo(18f, 3f)
        lineTo(18f, 8f)
        moveTo(6f, 17f)
        lineTo(3f, 17f)
        lineTo(3f, 8f)
        lineTo(21f, 8f)
        lineTo(21f, 17f)
        lineTo(18f, 17f)
        moveTo(18f, 11f)
        lineTo(17f, 11f)
        moveTo(6f, 14f)
        lineTo(18f, 14f)
        lineTo(18f, 21f)
        lineTo(6f, 21f)
        close()
    }

    val Cable = lineIcon("Link cable") {
        moveTo(8f, 3f)
        lineTo(8f, 6f)
        moveTo(4f, 6f)
        lineTo(12f, 6f)
        lineTo(12f, 9f)
        curveTo(12f, 13f, 4f, 13f, 4f, 9f)
        close()
        moveTo(8f, 12f)
        lineTo(8f, 17f)
        curveTo(8f, 22f, 18f, 22f, 18f, 17f)
        lineTo(18f, 12f)
        moveTo(15f, 12f)
        lineTo(21f, 12f)
        lineTo(21f, 9f)
        lineTo(15f, 9f)
        close()
        moveTo(18f, 9f)
        lineTo(18f, 6f)
    }

    val Controller = lineIcon("Gamepad") {
        moveTo(8f, 5.5f)
        lineTo(16f, 5.5f)
        curveTo(19f, 5.5f, 20f, 7f, 21f, 11f)
        curveTo(24f, 22f, 19f, 20f, 15.5f, 16f)
        lineTo(8.5f, 16f)
        curveTo(5f, 20f, 0f, 22f, 3f, 11f)
        curveTo(4f, 7f, 5f, 5.5f, 8f, 5.5f)
        close()
        moveTo(6f, 11f)
        lineTo(10f, 11f)
        moveTo(8f, 9f)
        lineTo(8f, 13f)
        moveTo(14.5f, 12f)
        lineTo(14.7f, 12f)
        moveTo(17.4f, 9.6f)
        lineTo(17.6f, 9.6f)
    }

    val Screen = lineIcon("Display") {
        moveTo(4f, 4f)
        lineTo(20f, 4f)
        curveTo(21f, 4f, 22f, 5f, 22f, 6f)
        lineTo(22f, 15f)
        curveTo(22f, 16f, 21f, 17f, 20f, 17f)
        lineTo(4f, 17f)
        curveTo(3f, 17f, 2f, 16f, 2f, 15f)
        lineTo(2f, 6f)
        curveTo(2f, 5f, 3f, 4f, 4f, 4f)
        close()
        moveTo(12f, 17f)
        lineTo(12f, 20.5f)
        moveTo(8f, 20.5f)
        lineTo(16f, 20.5f)
    }

    val Layout = lineIcon("Layout") {
        moveTo(3f, 3f)
        lineTo(21f, 3f)
        lineTo(21f, 14f)
        lineTo(3f, 14f)
        close()
        moveTo(4f, 19f)
        lineTo(9f, 19f)
        moveTo(6.5f, 16.5f)
        lineTo(6.5f, 21.5f)
        moveTo(15f, 20f)
        lineTo(15f, 20.5f)
        moveTo(20f, 18f)
        lineTo(20f, 18.5f)
    }

    private fun PathBuilder.speaker() {
        moveTo(3f, 9f)
        lineTo(7f, 9f)
        lineTo(12f, 5f)
        lineTo(12f, 19f)
        lineTo(7f, 15f)
        lineTo(3f, 15f)
        close()
    }

    val Muted = lineIcon("Muted") {
        speaker()
        moveTo(16f, 10f)
        lineTo(21f, 15f)
        moveTo(16f, 15f)
        lineTo(21f, 10f)
    }

    val Sound = lineIcon("Volume") {
        speaker()
        moveTo(16f, 9f)
        curveTo(17.6f, 10.8f, 17.6f, 13.2f, 16f, 15f)
        moveTo(19f, 6f)
        curveTo(22.4f, 9.5f, 22.4f, 14.5f, 19f, 18f)
    }

    val Hardware = lineIcon("Cartridge") {
        moveTo(5f, 3f)
        lineTo(16f, 3f)
        lineTo(20f, 7f)
        lineTo(20f, 21f)
        lineTo(4f, 21f)
        lineTo(4f, 3f)
        close()
        moveTo(8f, 3f)
        lineTo(8f, 10f)
        lineTo(16f, 10f)
        lineTo(16f, 3f)
        moveTo(9f, 21f)
        lineTo(9f, 17f)
        moveTo(12f, 21f)
        lineTo(12f, 17f)
        moveTo(15f, 21f)
        lineTo(15f, 17f)
    }

    val Screenshot = lineIcon("Screenshot") {
        moveTo(3f, 8f)
        lineTo(3f, 3f)
        lineTo(8f, 3f)
        moveTo(16f, 3f)
        lineTo(21f, 3f)
        lineTo(21f, 8f)
        moveTo(21f, 16f)
        lineTo(21f, 21f)
        lineTo(16f, 21f)
        moveTo(8f, 21f)
        lineTo(3f, 21f)
        lineTo(3f, 16f)
        moveTo(12f, 7.5f)
        curveTo(18f, 7.5f, 18f, 16.5f, 12f, 16.5f)
        curveTo(6f, 16.5f, 6f, 7.5f, 12f, 7.5f)
    }
}
