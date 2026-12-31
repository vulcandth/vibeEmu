package com.example.vibeemua

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import android.system.Os
import java.io.File
import java.io.FileOutputStream
import java.io.InputStream

internal const val DEMO_ROM = "Cloudrise.gb"
internal fun Context.openDemo(): InputStream = assets.open("demo/$DEMO_ROM")

// Covers the largest save (2 MiB TPP1 RAM plus its clock).
internal const val SAVE_LIMIT = 2 * 1024 * 1024 + 48
internal const val ROM_LIMIT = 32 * 1024 * 1024

internal fun Context.openDocument(uri: Uri): InputStream =
    contentResolver.openInputStream(uri) ?: error("The selected file could not be opened.")

internal fun Context.documentName(uri: Uri, fallback: String): String = runCatching {
    contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) cursor.getString(0) else null
    }?.substringAfterLast('/')?.substringAfterLast('\\')?.trim()?.takeIf { it.isNotEmpty() }
}.getOrNull() ?: fallback

/** Bound even a provider that doesn't report its file size or never reaches EOF. */
internal fun InputStream.copyLimited(output: java.io.OutputStream, limit: Int): Int {
    val block = ByteArray(DEFAULT_BUFFER_SIZE)
    var remaining = limit
    while (true) {
        val count = read(block, 0, minOf(remaining + 1, block.size))
        if (count < 0) return limit - remaining
        require(count > 0 && count <= remaining) { "The selected file is too large or unreadable." }
        output.write(block, 0, count)
        remaining -= count
    }
}

/** Some MBC6 saves contain only SRAM. Preserve any omitted flash from the same game. */
internal fun File.completePartialSave(current: File, storageSize: Int, validate: (File) -> Unit) {
    val offset = length()
    if (offset >= storageSize || current.length() <= offset) return
    validate(current)
    current.inputStream().use { input ->
        input.channel.position(offset)
        FileOutputStream(this, true).use { output ->
            input.copyLimited(output, storageSize - offset.toInt())
            output.fd.sync()
        }
    }
}

/** Same filesystem throughout. A failed read, validation or sync leaves the live file alone. */
internal inline fun File.replaceContents(
    validate: (File) -> Unit = {},
    write: (FileOutputStream) -> Unit,
) {
    val temporary = File.createTempFile(".import-", ".part", checkNotNull(parentFile))
    try {
        FileOutputStream(temporary).use {
            write(it)
            it.fd.sync()
        }
        validate(temporary)
        Os.rename(temporary.absolutePath, absolutePath)
    } finally {
        temporary.delete()
    }
}

internal fun File.restoreFrom(source: File, limit: Int) {
    replaceContents { output -> source.inputStream().use { it.copyLimited(output, limit) } }
}
