package com.example.vibeemua

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import androidx.core.graphics.createBitmap
import android.graphics.Canvas
import android.net.Uri
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import kotlinx.coroutines.*
import java.io.File
import java.io.OutputStream

/** Original LCD pixels or a four-times rendering with the active display effect. */
internal fun screenshot(full: Bitmap, border: Boolean, filtered: Boolean, filter: ScreenFilter): Bitmap {
    val source = if (full.width == 256 && !border) Bitmap.createBitmap(full, 48, 40, 160, 144) else full
    if (!filtered) return source
    return createBitmap(source.width * 4, source.height * 4).also {
        LcdPainter().draw(Canvas(it), source, true, filter)
    }
}

internal fun Bitmap.writePng(output: OutputStream) =
    check(compress(Bitmap.CompressFormat.PNG, 100, output)) { "Could not encode this screenshot." }

internal fun Bitmap.shareUri(context: Context): Uri {
    val dir = File(context.cacheDir, "screenshots")
    check(dir.isDirectory || dir.mkdirs())
    val now = System.currentTimeMillis()
    dir.listFiles()?.filter { it.isFile && now - it.lastModified() > 86_400_000L }?.forEach { it.delete() }
    val target = File(dir, "vibeEmu-$now.png")
    target.replaceContents { writePng(it) }
    return FileProvider.getUriForFile(context, "${context.packageName}.screenshots", target)
}

@Composable
internal fun CaptureScreen(vm: EmulatorViewModel, back: () -> Unit, notify: (String) -> Unit) {
    val context = LocalContext.current
    val options = vm.options
    var border by rememberSaveable { mutableStateOf(options.showSgbBorder) }
    var filtered by rememberSaveable { mutableStateOf(false) }
    val full by produceState<Bitmap?>(null, vm.game?.id) {
        value = withContext(vm.emuDispatcher) {
            vm.emulator.setShowBorder(true)
            try { vm.emulator.snapshot() } finally { vm.emulator.setShowBorder(options.showSgbBorder) }
        }
    }
    val picture = remember(full, border, filtered, options.screenFilter) {
        full?.let { screenshot(it, border, filtered, options.screenFilter) }
    }
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var destination by rememberSaveable { mutableStateOf<Uri?>(null) }
    var choosing by rememberSaveable { mutableStateOf(false) }
    val picker = rememberCreateFile({ reason ->
        choosing = false
        vm.error = "$reason Try Share instead."
    }, "image/png") { uri ->
        choosing = false
        destination = uri
    }

    LaunchedEffect(destination, picture) {
        val uri = destination ?: return@LaunchedEffect
        val png = picture ?: return@LaunchedEffect
        try {
            withContext(Dispatchers.IO) {
                context.contentResolver.openOutputStream(uri, "wt")?.use { png.writePng(it) }
                    ?: error("The destination could not be opened.")
            }
            destination = null
            notify("Screenshot saved.")
        } catch (cancel: CancellationException) { throw cancel }
        catch (e: Exception) { destination = null; vm.error = e.message ?: "Could not save the image." }
    }

    fun share(copy: Boolean) {
        val png = picture ?: return
        busy = true
        scope.launch {
            try {
                val uri = withContext(Dispatchers.IO) { png.shareUri(context) }
                val clip = ClipData.newUri(context.contentResolver, "vibeEmu screenshot", uri)
                if (copy) {
                    context.getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
                    notify("Screenshot copied.")
                } else {
                    val intent = Intent(Intent.ACTION_SEND).apply {
                        type = "image/png"
                        putExtra(Intent.EXTRA_STREAM, uri)
                        clipData = clip
                        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    }
                    context.startActivity(Intent.createChooser(intent, "Share screenshot"))
                }
            } catch (cancel: CancellationException) { throw cancel }
            catch (_: Exception) { vm.error = "Could not share the image. Try saving it to a file." }
            finally { busy = false }
        }
    }

    val locked = busy || choosing || destination != null
    Page("Screenshot", { if (!locked) back() }) {
        if (picture == null) LinearProgressIndicator(Modifier.fillMaxWidth())
        else Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Image(picture.asImageBitmap(), "Screenshot preview", Modifier.widthIn(max = 380.dp).fillMaxWidth()
                .aspectRatio(picture.width.toFloat() / picture.height), filterQuality = FilterQuality.None)
            Note("PNG · ${picture.width} × ${picture.height} px")
            Panel {
                if (full?.width == 256) ToggleRow("Include border", border, enabled = !locked) { border = it }
                ToggleRow("Apply display settings", filtered, "4× · ${options.screenFilter.label}", !locked) { filtered = it }
            }
            Button(onClick = {
                choosing = true
                picker("vibeEmu-${System.currentTimeMillis()}.png")
            }, enabled = !locked, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp), shape = itemShape) {
                Text("Save image")
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                OutlinedButton({ share(true) }, Modifier.weight(1f).heightIn(min = 48.dp), enabled = !locked, shape = itemShape) {
                    Text("Copy")
                }
                OutlinedButton({ share(false) }, Modifier.weight(1f).heightIn(min = 48.dp), enabled = !locked, shape = itemShape) {
                    Icon(Icons.Default.Share, null)
                    Spacer(Modifier.width(6.dp))
                    Text("Share")
                }
            }
        }
    }
}
