package com.example.vibeemua

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp

@Composable
internal fun StateConfirmationDialog(session: SaveStateSession, quick: Boolean = false) {
    val choice = session.confirmation ?: return
    val saving = choice.operation == 1
    val title = when {
        saving -> "Replace ${choice.slot.title}?"
        choice.slot.id == 12 -> "Undo last load?"
        else -> "Load ${choice.slot.title}?"
    }
    Prompt(title,
        if (saving) "This replaces the save from ${choice.slot.date.ifEmpty { "this slot" }}. It cannot be undone."
        else "This restores the game and its battery save. Undo load will keep your current progress.",
        if (saving) "Replace save" else "Load state",
        { session.confirmation = null }, modifier = Modifier.testTag("confirm-state"), destructive = saving,
    ) { session.operate(choice.operation, choice.slot.id, quick) }
}

@Composable
private fun SlotSummary(row: StateSlot, modifier: Modifier = Modifier, latest: Boolean = false) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        row.preview?.let {
            Image(it.asImageBitmap(), null, Modifier.width(72.dp).aspectRatio(160f / 144).clip(itemShape),
                filterQuality = FilterQuality.None)
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(row.title, style = MaterialTheme.typography.titleMedium)
            if (latest) Text("Latest save", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary)
            if (row.date.isNotEmpty()) Note(row.date)
            Note(row.description, danger = row.present && !row.available)
        }
    }
}

@Composable
private fun SlotRow(session: SaveStateSession, row: StateSlot, locked: Boolean) {
    @Composable fun save() {
        TextButton({ session.request(1, row) }, Modifier.testTag("save-state-${row.id}"), enabled = !locked) {
            Text(if (row.present) "Replace save" else "Save here")
        }
    }
    if (!row.present) {
        Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 8.dp, top = 6.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically) {
            SlotSummary(row, modifier = Modifier.weight(1f))
            if (row.id != 12) save()
        }
    } else {
        Column(Modifier.fillMaxWidth().padding(16.dp, 14.dp, 12.dp, 6.dp)) {
            SlotSummary(row)
            FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                if (row.id != 12) save()
                FilledTonalButton({ session.request(2, row) }, Modifier.testTag("load-state-${row.id}"),
                    enabled = !locked && row.available, shape = itemShape) {
                    Text(if (row.id == 12) "Undo load" else "Load")
                }
            }
        }
    }
}

@Composable
internal fun SaveStatesScreen(session: SaveStateSession, game: String, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val locked = session.busy || session.document != null
    var confirmImport by rememberSaveable { mutableStateOf(false) }
    val open = rememberOpenFile(session::documentUnavailable) { session.completeDocument(context, it) }
    val export = rememberCreateFile(session::documentUnavailable) { session.completeDocument(context, it) }
    // Pause has just read the slots. Re-reading on rotation used to clear
    // picker feedback and can race with delivery of the document result.
    LaunchedEffect(session) { if (!locked && session.rows.isEmpty()) session.refresh() }
    Page("Save states", { if (!locked) onDismiss() }, {
        TextButton(onDismiss, enabled = !locked) { Text("Done") }
    }) {
        if (locked) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (session.message.isNotEmpty()) {
            Note(session.message, Modifier.padding(16.dp, 6.dp).testTag("state-message").semantics {
                liveRegion = LiveRegionMode.Polite
            })
        }
        Column(Modifier.verticalScroll(rememberScrollState()).padding(16.dp, 6.dp, 16.dp, 24.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)) {
            val quick = session.rows.firstOrNull { it.id == 11 }
            val undo = session.rows.firstOrNull { it.id == 12 }
            if (quick != null) Panel(color = MaterialTheme.colorScheme.primaryContainer) {
                SlotRow(session, quick, locked)
            }
            if (undo?.present == true) Panel { SlotRow(session, undo, locked) }
            Note("Loading restores the game and its battery save. Undo load brings back the state from just before the last load.")
            SectionTitle("State files")
            Panel {
                ItemRow("Import and load a state", enabled = !locked, action = { confirmImport = true })
                ItemRow("Export current state", enabled = !locked, action = {
                    if (session.beginDocument(false)) export(game.withExtension("vstate"))
                })
            }
            SectionTitle("Numbered slots")
            Panel {
                session.rows.filter { it.id in 1..10 }.forEachIndexed { i, row ->
                    if (i != 0) HorizontalDivider(Modifier.padding(horizontal = 16.dp),
                        color = MaterialTheme.colorScheme.outlineVariant)
                    SlotRow(session, row, locked)
                }
            }
            TextButton({ session.refresh() }, Modifier.fillMaxWidth(), enabled = !locked) { Text("Refresh slots") }
        }
    }
    StateConfirmationDialog(session)
    if (confirmImport) Prompt("Import and load?", "The selected file will replace the current game and battery save. Undo load keeps your progress from before the import.",
        "Choose state file", { confirmImport = false }) {
        confirmImport = false
        if (session.beginDocument(true)) open()
    }
}

@Composable
internal fun ResumeStateDialog(session: SaveStateSession) {
    val next = session.prepared ?: return
    val context = LocalContext.current
    val suggested = suggestedState(next.rows)
    var selected by rememberSaveable(next.instance.id) { mutableIntStateOf(suggested?.id ?: -1) }
    val enabled = !session.busy
    AlertDialog(onDismissRequest = session::cancelLaunch,
        title = { Text("Resume ${next.instance.nickname}?") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (session.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).selectableGroup(),
                    verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Note(session.error ?: "Resuming also restores the battery save from that moment.", danger = session.error != null)
                    next.rows.filter { it.present }.forEach { row ->
                        val chosen = selected == row.id
                        val canLoad = enabled && row.available
                        val colors = MaterialTheme.colorScheme
                        Panel(color = if (chosen) colors.primaryContainer else colors.surface) {
                            Row(Modifier.fillMaxWidth().testTag("resume-slot-${row.id}")
                                .selectable(chosen, canLoad, Role.RadioButton) { selected = row.id }
                                .padding(12.dp), verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                SlotSummary(row, Modifier.weight(1f), row.id == suggested?.id)
                                RadioButton(selected = chosen, enabled = canLoad, onClick = null)
                            }
                        }
                    }
                }
                TextButton(onClick = { session.finishLaunch(context, null) }, enabled = enabled) {
                    Text("Start without loading")
                }
            }
        },
        confirmButton = { TextButton(enabled = enabled && next.rows.any { it.id == selected && it.available },
            onClick = { session.finishLaunch(context, selected) }) { Text("Resume saved game") } },
        dismissButton = { TextButton(onClick = session::cancelLaunch, enabled = enabled) { Text("Cancel") } })
}
