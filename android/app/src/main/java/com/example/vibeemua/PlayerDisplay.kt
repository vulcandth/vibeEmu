package com.example.vibeemua

import android.content.Context
import android.graphics.Bitmap
import androidx.core.graphics.createBitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.view.View
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import java.util.concurrent.locks.LockSupport
import kotlin.math.roundToInt

internal data class DisplayBounds(val x: Int, val y: Int, val width: Int, val height: Int)

/** A sample belongs to one speed setting. The UI can change that setting
 * before the emulation worker sees it or has timed a full interval. */
internal data class SpeedSample(val target: Int, val measured: Int = 0) {
    fun forTarget(requested: Int) = if (target == requested && measured > 0) measured else requested
}

internal fun FrameSize.fit(w: Int, h: Int, integer: Boolean): DisplayBounds {
    val scale = minOf(w.toDouble() / width, h.toDouble() / height)
    val used = if (integer && scale >= 1) scale.toInt().toDouble() else scale
    val fw = (width * used).roundToInt()
    val fh = (height * used).roundToInt()
    return DisplayBounds((w - fw) / 2, (h - fh) / 2, fw, fh)
}

/** One pending frame at most. The worker never waits on the Android compositor
 * and the main thread never waits for emulation to finish. */
internal class PlayerDisplay {
    // No replay across pause or device changes. A slow vibrator service
    // must never stall emulation or queue old effects.
    val rumble = MutableSharedFlow<Int>(extraBufferCapacity = 1, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    private val frame = IntArray(FrameSize.MAX_PIXELS)
    private var available = false
    var dimensions by mutableStateOf(FrameSize.LCD)
        private set
    var sample by mutableStateOf(SpeedSample(-1))
        private set
    @Volatile var view: View? = null

    private fun present(pixels: IntArray, size: FrameSize) {
        synchronized(frame) {
            pixels.copyInto(frame, endIndex = size.width * size.height)
            if (dimensions != size) dimensions = size
            available = true
        }
        view?.postInvalidateOnAnimation()
    }

    fun read(bitmap: Bitmap?): Bitmap? = synchronized(frame) {
        if (!available) return null
        val (width, height) = dimensions
        val result = bitmap?.takeIf { it.width == width && it.height == height }
            ?: createBitmap(width, height)
        result.setPixels(frame, 0, width, 0, 0, width, height)
        result
    }

    /** Read the current frame on the emulation dispatcher without running the CPU. */
    fun refresh(emulator: Emulator, pixels: IntArray = IntArray(FrameSize.MAX_PIXELS)) {
        emulator.copyFrame(pixels)?.let { present(pixels, it) }
    }

    suspend fun play(emulator: Emulator, room: Boolean = false, buttons: FrameButtons = FrameButtons()) = coroutineScope {
        val pixels = IntArray(FrameSize.MAX_PIXELS)
        refresh(emulator, pixels)
        val hasRumble = emulator.hasRumble()
        val hardcore = emulator.hardcore()
        var deadline = System.nanoTime()
        var sampleStart = deadline
        var frames = 0L
        var nextDisplay = deadline
        var rate = -1
        while (isActive) {
            // Save jobs on this executor must run even during unlimited fast-forward.
            yield()
            if (emulator.isPaused() || !emulator.isReady()) break
            val now = System.nanoTime()
            // Also enforce the floor here if a previous game's rate is
            // still present when the new playback coroutine starts.
            val target = emulator.speedPercent.allowedSpeed(hardcore)
            if (rate != target) {
                rate = target
                deadline = now
                sampleStart = now
                frames = 0
                sample = SpeedSample(rate)
            }
            val interval = if (rate == 0) 0 else emulator.frameDurationNs * 100L / rate
            val wait = deadline - now
            if (wait > 0L) {
                // Keep the worker available for quick actions at slow speeds.
                if (wait > 3_000_000L) delay((wait / 1_000_000L - 1).coerceAtMost(10))
                else LockSupport.parkNanos(wait)
                continue
            }
            val completed = if (rate in 1..100 || now >= nextDisplay) {
                val size = emulator.renderFrame(pixels)
                if (size != null) {
                    present(pixels, size)
                    // One sample covers any frames skipped during fast-forward.
                    if (hasRumble) rumble.tryEmit(emulator.takeRumble())
                    nextDisplay = now + 12_000_000L
                }
                size != null
            } else {
                emulator.advanceFrame()
            }
            // A DMG-07 packet can be late in the middle of a frame.
            // Retry that frame without charging a second display interval.
            if (completed) {
                frames++
                if (buttons.advance(emulator.frameDurationNs)) emulator.updateInput(buttons.mask xor 0xff)
            } else if (room || interval == 0L) delay(1)
            if (completed || !room) deadline += interval
            if (now - deadline > interval * 3L) deadline = now
            val elapsed = now - sampleStart
            if (elapsed >= 750_000_000L) {
                sample = SpeedSample(rate, ((frames * emulator.frameDurationNs * 100 + elapsed / 2) / elapsed).toInt())
                sampleStart = now
                frames = 0
            }
        }
    }
}

/** Bitmap rendering is tied to this view's lifetime. A replaced or detached
 * view cannot leave behind a SurfaceHolder owned by a previous Activity. */
// Created exclusively by AndroidView, never inflated from XML.
@android.annotation.SuppressLint("ViewConstructor")
private class LcdView(context: Context, private val display: PlayerDisplay, options: AppOptions) : View(context) {
    private var bitmap: Bitmap? = null
    private val lcd = LcdPainter()
    var integer = options.integerScale
    var filter = options.screenFilter

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        display.view = this
    }

    override fun onDetachedFromWindow() {
        if (display.view === this) display.view = null
        super.onDetachedFromWindow()
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        // An embedded AndroidView can share the parent canvas. A drawColor
        // here would erase controls already drawn around the LCD.
        bitmap = display.read(bitmap)
        bitmap?.let { lcd.draw(canvas, it, integer, filter, width, height) }
    }
}

internal class LcdPainter {
    private val paint = Paint()
    private val lines = Paint().apply { color = 0x3B07152A; strokeWidth = 1f }
    private val rect = Rect()
    private val grid = FloatArray((256 + 224) * 4)

    fun draw(canvas: Canvas, bitmap: Bitmap, integer: Boolean, filter: ScreenFilter,
             width: Int = canvas.width, height: Int = canvas.height) {
        val source = FrameSize(bitmap.width, bitmap.height)
        val (x, y, w, h) = source.fit(width, height, integer)
        rect.set(x, y, x + w, y + h)
        paint.isFilterBitmap = filter == ScreenFilter.Smooth
        canvas.drawBitmap(bitmap, null, rect, paint)
        if (filter != ScreenFilter.Scanlines && filter != ScreenFilter.Grid) return
        if (h < bitmap.height * 3) return
        var count = 0
        for (line in 1 until bitmap.height) {
            val at = y + line.toFloat() * h / bitmap.height
            grid[count++] = x.toFloat()
            grid[count++] = at
            grid[count++] = (x + w).toFloat()
            grid[count++] = at
        }
        if (filter == ScreenFilter.Grid) for (line in 1 until bitmap.width) {
            val at = x + line.toFloat() * w / bitmap.width
            grid[count++] = at
            grid[count++] = y.toFloat()
            grid[count++] = at
            grid[count++] = (y + h).toFloat()
        }
        canvas.drawLines(grid, 0, count, lines)
    }
}

@Composable
internal fun Lcd(display: PlayerDisplay, options: AppOptions, modifier: Modifier) {
    key(display) {
        AndroidView(factory = { LcdView(it, display, options).apply { setBackgroundColor(android.graphics.Color.BLACK) } },
            modifier = modifier.clipToBounds()) {
            if (it.integer != options.integerScale || it.filter != options.screenFilter) {
                it.integer = options.integerScale
                it.filter = options.screenFilter
                it.invalidate()
            }
        }
    }
}
