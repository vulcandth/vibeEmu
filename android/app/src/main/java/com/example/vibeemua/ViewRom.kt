package com.example.vibeemua

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Process
import java.io.DataInputStream
import java.io.File
import java.io.InputStream

/** Only the library retains an incoming document. Never store the provider URI
 * as a game ID, a file path, or a source of future writes. */
internal sealed interface ViewRom {
    class Read(val uri: Uri?, val type: String?) : ViewRom
    class Choose(val name: String, val matches: List<GameInstance>, val source: InputStream?) : ViewRom
    class Adding : ViewRom
    class Failure(val message: String) : ViewRom
}

internal fun Context.grantedRom(uri: Uri?): Uri {
    // Explicit intents can bypass every manifest filter. Accept only a document
    // for which the sender has granted read access, never our own private data.
    require(uri != null && uri.scheme == ContentResolver.SCHEME_CONTENT &&
        !uri.authority.isNullOrBlank() && uri.userInfo == null && uri.authority != "$packageName.screenshots" &&
        checkUriPermission(uri, Process.myPid(), Process.myUid(), Intent.FLAG_GRANT_READ_URI_PERMISSION) ==
            PackageManager.PERMISSION_GRANTED
    ) { "No access to this file. Select it with Add game in the library." }
    return uri
}

internal fun Context.romDisplayName(uri: Uri, type: String?): String {
    // Downloads may expose only a numeric document ID and application/octet-stream.
    val pathName = uri.lastPathSegment?.substringAfterLast('/')
    val fallback = when {
        pathName != null && '.' in pathName -> pathName
        type == "application/x-gameboy-color-rom" || type == "application/x-gbc-rom" -> "game.gbc"
        type == "application/x-gameboy-rom" || type == "application/x-gb-rom" -> "game.gb"
        else -> ""
    }
    val name = documentName(uri, fallback)
    require(name.length <= 512 && name.none { it.isISOControl() } &&
        (name.endsWith(".gb", true) || name.endsWith(".gbc", true))) {
        "Choose a Game Boy (.gb) or Game Boy Color (.gbc) file."
    }
    return name
}

/** Fixed memory use even for large multicarts. Most comparisons finish in the first block. */
internal fun sameContents(incoming: File, existing: File): Boolean {
    val length = incoming.length()
    if (length == 0L || existing.length() != length || !existing.isFile) return false
    val left = ByteArray(DEFAULT_BUFFER_SIZE)
    val right = ByteArray(DEFAULT_BUFFER_SIZE)
    DataInputStream(incoming.inputStream()).use { a ->
        DataInputStream(existing.inputStream()).use { b ->
            var remaining = length
            while (remaining > 0) {
                val n = minOf(remaining, left.size.toLong()).toInt()
                a.readFully(left, 0, n)
                b.readFully(right, 0, n)
                if (!left.contentEquals(right)) return false
                remaining -= n
            }
        }
    }
    return true
}
