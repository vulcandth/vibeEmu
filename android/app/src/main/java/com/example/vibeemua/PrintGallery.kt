package com.example.vibeemua

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.*

@Composable
internal fun PrintGallery(
    vm: EmulatorViewModel,
    revision: Long,
    back: () -> Unit,
    notify: (String) -> Unit,
) {
    val folder = LocalContext.current.filesDir
    val album = remember(folder) { PrintAlbum(folder) }
    val scope = rememberCoroutineScope()
    var papers by remember { mutableStateOf<List<Paper>?>(null) }
    var stars by rememberSaveable { mutableStateOf(false) }
    var selected by rememberSaveable { mutableStateOf<Long?>(null) }
    var confirm by rememberSaveable { mutableStateOf(false) }
    var writing by remember { mutableStateOf(false) }
    var failure by remember { mutableStateOf<String?>(null) }
    var refresh by remember { mutableIntStateOf(0) }
    val position = rememberLazyGridState()

    LaunchedEffect(revision, refresh, writing) {
        if (writing) return@LaunchedEffect
        try {
            val list = album.entries()
            papers = list
            if (list.none { it.id == selected }) {
                selected = null
                confirm = false
            }
            failure = null
        } catch (cancel: CancellationException) { throw cancel }
        catch (e: Exception) { failure = e.message ?: "Could not open the gallery." }
    }

    fun change(paper: Paper, remove: Boolean) {
        if (writing) return
        writing = true
        scope.launch {
            try {
                papers = if (remove) album.delete(paper) else album.favorite(paper)
                if (remove) selected = null
            } catch (cancel: CancellationException) { throw cancel }
            catch (e: Exception) { vm.error = e.message ?: "Could not update the gallery." }
            finally { writing = false }
        }
    }

    DetailTransition(papers?.firstOrNull { it.id == selected }, list = {
        Page("Print gallery", { if (!writing) back() }, actions = {
            FavoriteButton(stars, "Favorites only", !writing) { stars = !stars }
            ToolButton(Icons.Default.Refresh, "Refresh", { refresh++ }, enabled = !writing)
        }) {
            val device = vm.options.serialPeripheral
            val blocked = device == SerialPeripheral.MobileAdapterGb || vm.link.status.active
            ToggleRow("Game Boy Printer", device == SerialPeripheral.Printer,
                if (blocked) "Disconnect ${device.label} first." else null, !blocked && !vm.busy) {
                vm.changeOptions(vm.options.copy(serialPeripheral = if (it) SerialPeripheral.Printer else SerialPeripheral.None))
            }
            HorizontalDivider()
            failure?.let { Note(it, Modifier.padding(16.dp), danger = true) }
            val list = papers
            val visible = remember(list, stars) { list?.filter { !stars || it.favorite } }
            if (visible == null) {
                if (failure == null) LinearProgressIndicator(Modifier.fillMaxWidth())
            } else if (visible.isEmpty()) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Text(if (stars) "No favorites yet" else "No prints yet",
                        style = MaterialTheme.typography.titleMedium)
                }
            } else {
                LazyVerticalGrid(GridCells.Adaptive(148.dp), state = position,
                    contentPadding = PaddingValues(12.dp), horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(visible, key = { it.id }) { paper ->
                        PrintCard(album, paper, revision, !writing, { selected = paper.id }) { change(paper, false) }
                    }
                }
            }
        }
    }) { item ->
        key(item.id) {
            var unreadable by remember { mutableStateOf(false) }
            val picture by produceState<PrintPicture?>(null, item.bytes, revision) {
                value = album.picture(item.id)
                unreadable = value == null
            }
            ImagePage(vm, "Print", picture?.pixels, { selected = null }, notify, bytes = picture?.png,
                fileName = "vibeEmu-print-${item.id}.png", unavailable = unreadable, working = writing,
                actions = { locked ->
                    FavoriteButton(item.favorite, "Favorite", !locked) { change(item, false) }
                    ToolButton(Icons.Default.Delete, "Delete print", { confirm = true }, enabled = !locked)
                }, settings = { Note(item.date) })
        }
        if (confirm) Prompt("Delete this print?", "Exported copies will be kept.", "Delete",
            { confirm = false }, destructive = true) {
            confirm = false
            change(item, true)
        }
    }
}

@Composable
private fun PrintCard(album: PrintAlbum, paper: Paper, revision: Long, enabled: Boolean,
                      open: () -> Unit, favorite: () -> Unit) {
    val image by produceState<PrintPicture?>(null, paper.id, paper.bytes, revision) {
        value = album.picture(paper.id, thumbnail = true)
    }
    Card(onClick = open, enabled = enabled, shape = itemShape) {
        Box(Modifier.fillMaxWidth().aspectRatio(1.1f).padding(6.dp), contentAlignment = Alignment.Center) {
            val print = image
            if (print == null) Icon(PlayerIcons.Printer, null)
            else Image(print.pixels.asImageBitmap(), "Open print", Modifier.fillMaxSize(),
                contentScale = ContentScale.Fit, filterQuality = FilterQuality.None)
        }
        Row(Modifier.fillMaxWidth().padding(start = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(paper.date, Modifier.weight(1f), style = MaterialTheme.typography.labelMedium)
            FavoriteButton(paper.favorite, "Favorite", enabled, favorite)
        }
    }
}
