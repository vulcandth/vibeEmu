package com.example.vibeemua

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

internal class ProgressActions(val save: () -> Unit, val open: () -> Unit)

@Composable
internal fun progressActions(model: LibraryModel, touch: TouchStyle, change: (TouchStyle) -> Unit): ProgressActions {
    var locating by rememberSaveable { mutableStateOf<String?>(null) }
    fun failed(message: String) { locating = null; model.error = message }
    val save = rememberCreateFile(::failed, "application/zip") { uri ->
        if (uri != null) model.backUpProgress(uri, touch)
    }
    val open = rememberOpenFile(::failed) { uri ->
        val key = locating
        locating = null
        if (uri != null) {
            if (key == null) model.previewProgress(uri) else model.locateRom(key, uri)
        }
    }
    model.restore?.let { data ->
        RestoreProgressDialog(data, touch, model.busy, { locating = it; open() }, model::cancelPreview) {
                chosen, prints, controls ->
            model.restoreProgress(chosen, prints, if (controls) change else null)
        }
    }
    return ProgressActions(
        save = {
            val today = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
            save("vibeEmu-$today.zip")
        },
        open = { locating = null; open() },
    )
}

@Composable
internal fun ProgressMenu(actions: ProgressActions) {
    var expanded by remember { mutableStateOf(false) }
    Box {
        ToolButton(Icons.Default.MoreVert, "Library backup", { expanded = true })
        DropdownMenu(expanded, { expanded = false }) {
            DropdownMenuItem(text = { Text("Back up progress…") }, onClick = {
                expanded = false
                actions.save()
            })
            DropdownMenuItem(text = { Text("Restore progress…") }, onClick = {
                expanded = false
                actions.open()
            })
        }
    }
}

@Composable
private fun Choice(checked: Boolean, busy: Boolean, onChange: (Boolean) -> Unit, content: @Composable ColumnScope.() -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp)
        .toggleable(checked, enabled = !busy, role = Role.Checkbox, onValueChange = onChange).padding(vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Checkbox(checked, null, enabled = !busy)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f), content = content)
    }
}

@Composable
internal fun RestoreProgressDialog(
    preview: ProgressRestore, current: TouchStyle, busy: Boolean,
    locate: (String) -> Unit, dismiss: () -> Unit, confirm: (Set<String>, Boolean, Boolean) -> Unit,
) {
    val data = preview.progress
    var skipped by rememberSaveable { mutableStateOf<List<String>>(emptyList()) }
    var prints by rememberSaveable { mutableStateOf(data.prints.isNotEmpty()) }
    var controls by rememberSaveable { mutableStateOf(current == TouchStyle() && current != data.touch) }
    val ready = remember(preview) { preview.available }
    val chosen = remember(ready, skipped) { ready.map { it.game.id }.toSet() - skipped.toSet() }
    val missing = remember(preview) { data.games.filterNot(preview::ready).groupBy { it.digest } }
    AlertDialog(
        onDismissRequest = { if (!busy) dismiss() },
        title = { Text("Restore progress") },
        text = {
            LazyColumn(Modifier.fillMaxWidth().heightIn(max = 390.dp)) {
                if (data.games.isNotEmpty()) item {
                    Text("Selected games become new playthroughs. Existing saves stay unchanged.")
                }
                items(missing.keys.toList(), key = { it }) { digest ->
                    val games = missing.getValue(digest)
                    val row = games.first()
                    Column(Modifier.fillMaxWidth().padding(top = 10.dp).semantics { isTraversalGroup = true }) {
                        val names = games.joinToString(", ", limit = 3, truncated = "…") { it.game.nickname }
                        Text(names, style = MaterialTheme.typography.titleSmall)
                        TextButton({ locate(digest) }, enabled = !busy) { Text("Locate ${row.game.romDisplayName}…") }
                    }
                }
                items(ready, key = { it.game.id }) { row ->
                    val id = row.game.id
                    Choice(id in chosen, busy, { checked ->
                        skipped = if (checked) skipped - id else skipped + id
                    }) {
                        Text(row.game.nickname, style = MaterialTheme.typography.titleSmall)
                        val detail = buildList {
                            if (row.hasBattery) add("In-game save")
                            if (row.hasSession) add("Resume point")
                            if (row.staleSession) add("Older resume point stays in the ZIP")
                            if (row.slots > 0) add(if (row.slots == 1) "1 slot" else "${row.slots} slots")
                        }.joinToString(" · ")
                        Text(detail.ifBlank { row.game.romDisplayName }, style = MaterialTheme.typography.bodySmall)
                    }
                }
                if (data.prints.isNotEmpty()) item {
                    Choice(prints, busy, { prints = it }) { Text("Print gallery (${data.prints.size})") }
                }
                if (current != data.touch) item {
                    Choice(controls, busy, { controls = it }) { Text("Replace button layouts and touch settings") }
                }
                if (data.games.isEmpty() && data.prints.isEmpty() && current == data.touch) item {
                    Text("Your controls already match this backup. It contains no games or prints.")
                }
            }
        },
        confirmButton = {
            Button({ confirm(chosen, prints, controls) },
                enabled = !busy && (chosen.isNotEmpty() || prints || controls)) { Text("Restore") }
        },
        dismissButton = { TextButton(dismiss, enabled = !busy) { Text("Cancel") } },
    )
}
