package com.example.vibeemua

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import java.io.File
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject

internal fun printDirectory(files: File) = File(files, "prints")

internal data class Paper(val id: Long, val favorite: Boolean, val bytes: Long) {
    val date: String get() = DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT)
        .format(Date(id / 1_000L))
}

internal data class PrintPicture(val pixels: Bitmap, val png: ByteArray)

/** All changes go through the same album as the background serial writer.
 * Browsing needs no cartridge and never locks the playback thread. */
internal class PrintAlbum(files: File) {
    private val folder = printDirectory(files).absolutePath
    private val native = NativeBridge()

    suspend fun entries() = update(0, 0)
    suspend fun favorite(paper: Paper) = update(if (paper.favorite) 2 else 1, paper.id)
    suspend fun delete(paper: Paper) = update(3, paper.id)

    private suspend fun update(operation: Int, id: Long): List<Paper> = withContext(Dispatchers.IO) {
        val reply = JSONObject(native.printOperation(folder, operation, id) ?: error("Could not open the gallery."))
        if (reply.has("error")) error(reply.getString("error"))
        val items = reply.getJSONArray("items")
        List(items.length()) { index ->
            val entry = items.getJSONObject(index)
            Paper(entry.getLong("id"), entry.getBoolean("favorite"), entry.getLong("bytes"))
        }
    }

    suspend fun picture(id: Long, thumbnail: Boolean = false): PrintPicture? = withContext(Dispatchers.IO) {
        val bytes = native.printPng(folder, id) ?: return@withContext null
        val options = BitmapFactory.Options().apply {
            // Bound memory for long rolls in the scrolling grid. The shared
            // decoder has already limited and validated the original PNG.
            if (thumbnail) {
                inSampleSize = 1
                inJustDecodeBounds = true
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, this)
                while (outHeight / inSampleSize > 384) inSampleSize *= 2
                inJustDecodeBounds = false
            }
        }
        val pixels = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options) ?: return@withContext null
        PrintPicture(pixels, bytes)
    }
}
