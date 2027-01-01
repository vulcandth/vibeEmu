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

internal fun Bitmap.writePng(output: OutputStream, bytes: ByteArray? = null) {
    // Printer PNGs have already been checked by the shared album. Export
    // those exact grayscale bytes, avoiding a second color conversion.
    if (bytes != null) output.write(bytes)
    else check(compress(Bitmap.CompressFormat.PNG, 100, output)) { "Could not encode this image." }
}

internal fun Bitmap.shareUri(context: Context, bytes: ByteArray? = null): Uri {
    val dir = File(context.cacheDir, "screenshots")
    check(dir.isDirectory || dir.mkdirs())
    val now = System.currentTimeMillis()
    dir.listFiles()?.filter { it.isFile && now - it.lastModified() > 86_400_000L }?.forEach { it.delete() }
    val target = File.createTempFile("vibeEmu-", ".png", dir)
    target.replaceContents { writePng(it, bytes) }
    return FileProvider.getUriForFile(context, "${context.packageName}.screenshots", target)
}

@Composable
internal fun CaptureScreen(vm: EmulatorViewModel, back: () -> Unit, notify: (String) -> Unit) {
    val options = vm.options
    var border by rememberSaveable { mutableStateOf(options.showSgbBorder) }
    var filtered by rememberSaveable { mutableStateOf(false) }
    val images by produceState<Pair<Bitmap, Bitmap>?>(null, vm.game?.id, options.cgbColors, options.dmgPalette) {
        value = withContext(vm.emuDispatcher) {
            vm.emulator.setShowBorder(true)
            try {
                val source = vm.emulator.snapshot(CgbColors.Unfiltered) ?: return@withContext null
                val display = if (options.cgbColors == CgbColors.Unfiltered) source
                    else vm.emulator.snapshot(options.cgbColors) ?: source
                source to display
            } finally {
                vm.emulator.setShowBorder(options.showSgbBorder)
            }
        }
    }
    val full = if (filtered) images?.second else images?.first
    val picture = remember(full, border, filtered, options.screenFilter) {
        full?.let { screenshot(it, border, filtered, options.screenFilter) }
    }
    ImagePage(vm, "Screenshot", picture, back, notify, settings = { locked ->
        Panel {
            if (full?.width == 256) ToggleRow("Include border", border, enabled = !locked) { border = it }
            ToggleRow("Apply display settings", filtered, "4× · ${options.screenFilter.label}", !locked) { filtered = it }
        }
    })
}

internal fun Bitmap.previewStrips(): List<Bitmap> {
    val limit = 2048
    if (height <= limit) return listOf(this)
    return (0 until height step limit).map { y ->
        Bitmap.createBitmap(this, 0, y, width, minOf(limit, height - y))
    }
}

/** Shared picker, preview, clipboard and share sheet for screenshots and prints. */
@Composable
internal fun ImagePage(
    vm: EmulatorViewModel,
    title: String,
    picture: Bitmap?,
    back: () -> Unit,
    notify: (String) -> Unit,
    bytes: ByteArray? = null,
    fileName: String? = null,
    unavailable: Boolean = false,
    working: Boolean = false,
    actions: @Composable RowScope.(Boolean) -> Unit = {},
    settings: @Composable (Boolean) -> Unit = {},
) {
    val context = LocalContext.current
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
                context.contentResolver.openOutputStream(uri, "wt")?.use { png.writePng(it, bytes) }
                    ?: error("The destination could not be opened.")
            }
            destination = null
            notify("$title saved.")
        } catch (cancel: CancellationException) { throw cancel }
        catch (e: Exception) { destination = null; vm.error = e.message ?: "Could not save the image." }
    }

    fun share(copy: Boolean) {
        val png = picture ?: return
        busy = true
        scope.launch {
            try {
                val uri = withContext(Dispatchers.IO) { png.shareUri(context, bytes) }
                val clip = ClipData.newUri(context.contentResolver, "vibeEmu $title", uri)
                if (copy) {
                    context.getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
                    notify("$title copied.")
                } else {
                    val intent = Intent(Intent.ACTION_SEND).apply {
                        type = "image/png"
                        putExtra(Intent.EXTRA_STREAM, uri)
                        clipData = clip
                        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    }
                    context.startActivity(Intent.createChooser(intent, "Share image"))
                }
            } catch (cancel: CancellationException) { throw cancel }
            catch (_: Exception) { vm.error = "Could not share the image. Try saving it to a file." }
            finally { busy = false }
        }
    }

    val locked = working || busy || choosing || destination != null && !unavailable
    Page(title, { if (!locked) back() }, { actions(locked) }) {
        if (unavailable) {
            Note("Could not read this image.", Modifier.padding(16.dp), danger = true)
        } else if (picture == null) LinearProgressIndicator(Modifier.fillMaxWidth())
        else Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp)) {
            val preview: @Composable () -> Unit = {
                // Keep every texture within the limits of older phone GPUs.
                // The exported PNG always contains the original, uncut image.
                val strips = remember(picture) { picture.previewStrips() }
                Column(Modifier.widthIn(max = 380.dp).fillMaxWidth()) {
                    strips.forEachIndexed { index, strip ->
                        Image(strip.asImageBitmap(), if (index == 0) "$title preview" else null,
                            Modifier.fillMaxWidth().aspectRatio(strip.width.toFloat() / strip.height),
                            filterQuality = FilterQuality.None)
                    }
                }
            }
            // Keep actions in reach on long rolls. Scroll the complete print below.
            val longRoll = picture.height > picture.width * 2
            if (!longRoll) preview()
            Note("PNG · ${picture.width} × ${picture.height} px")
            settings(locked)
            Button(onClick = {
                choosing = true
                picker(fileName ?: "vibeEmu-${System.currentTimeMillis()}.png")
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
            if (longRoll) preview()
        }
    }
}
