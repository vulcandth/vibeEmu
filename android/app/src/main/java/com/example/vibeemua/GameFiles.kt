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

// TPP1 supports up to 2 MiB of RAM. MBC3's 48-byte footer is the largest clock trailer.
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
