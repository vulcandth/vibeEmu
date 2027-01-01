package com.example.vibeemua

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

@Composable
internal fun CheatScreen(session: CheatSession, game: String, back: () -> Unit) {
    DetailTransition(session.draft, list = { CheatList(session, game, back) }) { draft ->
        CheatEditor(session, draft)
    }
}

@Composable
private fun CheatList(session: CheatSession, game: String, back: () -> Unit) {
    val ready = !session.busy && session.problem == null
    Page("Cheats", { if (!session.busy) back() }, {
        if (session.problem != null) {
            TextButton(session::reload, enabled = !session.busy) { Text("Reload") }
        } else if (session.entries.isNotEmpty()) {
            ToolButton(Icons.Default.Add, "Add cheat", { session.edit(null) }, enabled = ready)
        }
    }) {
        if (session.busy && session.entries.isEmpty()) LinearProgressIndicator(Modifier.fillMaxWidth())
        session.problem?.let { Message(it) }
        LazyColumn(contentPadding = PaddingValues(16.dp, 6.dp, 16.dp, 24.dp),
            verticalArrangement = panelSpacing) {
            item { SectionTitle(game) }
            if (session.entries.isNotEmpty() || !session.enabled) {
                item { Panel { ToggleRow("Enable cheats", session.enabled, enabled = ready, changed = session::master) } }
            }
            if (session.entries.isEmpty() && ready) {
                item {
                    Button({ session.edit(null) }, Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                        Icon(Icons.Default.Add, null)
                        Spacer(Modifier.width(8.dp))
                        Text("Add cheat")
                    }
                }
            }
            itemsIndexed(session.entries) { index, entry ->
                Panel {
                    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(end = 6.dp)) {
                        val available = ready && session.enabled
                        Box(Modifier.weight(1f)) {
                            ToggleRow(entry.title, entry.enabled, entry.caption, enabled = available) {
                                session.toggle(index, it)
                            }
                        }
                        ToolButton(Icons.Default.Edit, "Edit ${entry.title}", { session.edit(index) }, enabled = ready)
                    }
                }
            }
        }
    }
}

@Composable
private fun Message(text: String) {
    Note(text, Modifier.padding(horizontal = 16.dp, vertical = 6.dp)
        .semantics { liveRegion = LiveRegionMode.Polite }, danger = true)
}

private enum class DurationMode(val label: String) {
    Continuous("Until turned off"), Once("Once (1 frame)"), Custom("Set frame count")
}

@Composable
private fun CheatDuration(entry: CheatEntry, enabled: Boolean, change: (CheatEntry) -> Unit) {
    // Typing the first "1" of "120" must not switch to the one-shot mode.
    var mode by rememberSaveable {
        mutableStateOf(when (entry.frames) {
            null -> DurationMode.Continuous
            1 -> DurationMode.Once
            else -> DurationMode.Custom
        })
    }
    var count by rememberSaveable { mutableStateOf(entry.frames?.takeIf { it > 1 }?.toString() ?: "60") }
    fun update(text: String) {
        count = text
        change(entry.copy(frames = text.toIntOrNull() ?: 0))
    }
    ChoiceRow("Duration", mode, DurationMode.entries, { it.label }, enabled) {
        mode = it
        when (it) {
            DurationMode.Continuous -> change(entry.copy(frames = null))
            DurationMode.Once -> change(entry.copy(frames = 1))
            DurationMode.Custom -> update(count)
        }
    }
    if (mode == DurationMode.Custom) {
        OutlinedTextField(count, { text -> if (text.all { it in '0'..'9' }) update(text) },
            Modifier.fillMaxWidth().padding(16.dp, 0.dp, 16.dp, 12.dp).testTag("cheat-frames"),
            label = { Text("Frames") }, singleLine = true, enabled = enabled,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            isError = !entry.validDuration, supportingText = if (entry.validDuration) null else {
                { Text("Enter 1 to 999999 frames.") }
            })
    }
}

@Composable
private fun CheatEditor(session: CheatSession, draft: CheatDraft) {
    var deleting by rememberSaveable { mutableStateOf(false) }
    val entry = draft.entry
    val enabled = !session.busy
    val check = session.check
    Page(if (draft.index == null) "Add cheat" else "Edit cheat", session::leaveEditor, {
        TextButton(session::save, enabled = enabled && entry.validDuration && entry.codes.isNotBlank() &&
            check.error == null && check.summary.isNotEmpty()) { Text("Save") }
    }) {
        session.problem?.let { Message(it) }
        Column(Modifier.fillMaxWidth().imePadding().verticalScroll(rememberScrollState())
            .padding(16.dp, 6.dp, 16.dp, 24.dp), verticalArrangement = panelSpacing) {
            OutlinedTextField(entry.codes, { session.change(entry.copy(codes = it)) },
                Modifier.fillMaxWidth().testTag("cheat-codes"),
                label = { Text("Codes") }, placeholder = { Text("Game Genie or GameShark") },
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters,
                    autoCorrectEnabled = false),
                textStyle = TextStyle(fontFamily = FontFamily.Monospace, fontSize = MaterialTheme.typography.bodyLarge.fontSize),
                enabled = enabled, minLines = 2, maxLines = 6, isError = check.error != null,
                // Only reserve the validation line once typing starts. Keep it
                // while checking the next character so the form stays still.
                supportingText = if (entry.codes.isBlank()) null else {
                    { Text(check.error ?: check.summary, Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
                })
            check.warning?.let { Note(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
            OutlinedTextField(entry.name, { session.change(entry.copy(name = it)) },
                Modifier.fillMaxWidth().testTag("cheat-name"), label = { Text("Name (optional)") },
                singleLine = true, enabled = enabled)
            Panel {
                ToggleRow("Enabled", entry.enabled,
                    detail = if (session.enabled) null else "All cheats are off.",
                    enabled = enabled) { session.change(entry.copy(enabled = it)) }
                HorizontalDivider()
                CheatDuration(entry, enabled, session::change)
                HorizontalDivider()
                Disclosure("Code formats", "") {
                    Column(Modifier.padding(16.dp, 0.dp, 16.dp, 16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text("Game Genie", style = MaterialTheme.typography.titleSmall)
                        Text("99E-3BE  /  99E-3BE-2AA", fontFamily = FontFamily.Monospace)
                        Note("Replaces a ROM byte. The nine-digit form checks the original value.")
                        Text("GameShark", style = MaterialTheme.typography.titleSmall)
                        Text("01596DD8", fontFamily = FontFamily.Monospace)
                        Note("Writes to RAM each frame. Turning it off stops future writes.")
                        Note("For a group, put each code on a new line or separate them with +.")
                    }
                }
            }
            if (draft.index != null) {
                TextButton({ deleting = true }, Modifier.align(Alignment.CenterHorizontally), enabled = enabled) {
                    Text("Delete cheat", color = MaterialTheme.colorScheme.error)
                }
            }
        }
    }
    if (deleting && draft.index != null) {
        Prompt("Delete cheat?", session.entries[draft.index].title, "Delete",
            cancel = { deleting = false }, destructive = true, enabled = enabled) {
            deleting = false
            session.delete()
        }
    }
}
