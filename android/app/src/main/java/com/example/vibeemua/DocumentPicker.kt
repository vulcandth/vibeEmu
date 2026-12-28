package com.example.vibeemua

import android.content.ActivityNotFoundException
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable

/** Some TV and managed devices do not provide a system document picker.
 * Release the caller's pending request in that case, just as on cancellation. */
private inline fun requestFile(failed: (String) -> Unit, launch: () -> Unit) {
    try {
        launch()
    } catch (_: ActivityNotFoundException) {
        failed("This device has no document picker.")
    } catch (_: SecurityException) {
        failed("This device doesn’t allow access to the document picker.")
    }
}

@Composable
internal fun rememberOpenFile(failed: (String) -> Unit, mime: String = "*/*", receive: (Uri?) -> Unit): () -> Unit {
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument(), receive)
    return { requestFile(failed) { launcher.launch(arrayOf(mime)) } }
}

@Composable
internal fun rememberCreateFile(
    failed: (String) -> Unit,
    mime: String = "application/octet-stream",
    receive: (Uri?) -> Unit,
): (String) -> Unit {
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(mime), receive)
    return { name -> requestFile(failed) { launcher.launch(name) } }
}

internal fun String.withExtension(suffix: String) =
    replace(Regex("[^a-zA-Z0-9 ._-]"), "_").trim(' ', '.').take(80).ifEmpty { "game" } + ".$suffix"
