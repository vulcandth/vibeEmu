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
        else "Loading replaces in-game save data. You can undo this load.",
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
            if (latest) Text("Latest state", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary)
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
                    enabled = !session.hardcore && !locked && row.available, shape = itemShape) {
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
            SectionTitle("State files")
            Panel {
                ItemRow("Import and load a state", enabled = !session.hardcore && !locked, action = { confirmImport = true })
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
    if (confirmImport) Prompt("Import and load?", "Importing replaces in-game save data. You can undo this load.",
        "Choose state file", { confirmImport = false }) {
        confirmImport = false
        if (session.beginDocument(true)) open()
    }
}

@Composable
internal fun LaunchChoice(session: SaveStateSession) {
    val next = session.prepared ?: return
    val context = LocalContext.current
    if (next.resumeError != null) {
        Prompt("Can’t resume ${next.instance.nickname}", "${next.resumeError} Start from the title screen instead?",
            "Start game", session::cancelLaunch) { session.finishLaunch(context, null) }
        return
    }
    if (next.rows.none { it.present }) {
        ErrorDialog("No states for this ROM", "To load an older state, open the ROM version it was made with.", session::cancelLaunch)
        return
    }
    val suggested = suggestedState(next.rows)
    var selected by rememberSaveable(next.instance.id) { mutableIntStateOf(suggested?.id ?: -1) }
    val enabled = !session.busy
    AlertDialog(onDismissRequest = session::cancelLaunch,
        title = { Text("Load state for ${next.instance.nickname}?") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (session.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).selectableGroup(),
                    verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    val warning = when {
                        next.instance.features?.battery != false -> "Loading a state replaces the in-game save. You can undo this load."
                        next.resumed -> "Undo load returns to your last session."
                        else -> null
                    }
                    (session.error ?: warning)?.let { Note(it, danger = session.error != null) }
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
            }
        },
        confirmButton = { TextButton(enabled = enabled && next.rows.any { it.id == selected && it.available },
            onClick = { session.finishLaunch(context, selected) }) { Text("Load state") } },
        dismissButton = { TextButton(onClick = session::cancelLaunch, enabled = enabled) { Text("Cancel") } })
}
