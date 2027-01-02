package com.example.vibeemua

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.TextObfuscationMode
import androidx.compose.foundation.text.input.clearText
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

@Composable
internal fun AchievementScreen(
    progress: AchievementProgress,
    signIn: (String, String, Boolean) -> Unit,
    signOut: () -> Unit,
    back: () -> Unit,
    notify: (String) -> Unit,
    retry: (() -> Unit)? = null,
    warning: String? = null,
    hasAccount: Boolean = false,
    hardcore: Boolean = progress.hardcore,
) {
    val mode = if (hardcore) "Hardcore" else "Casual"
    val visit = browserLink(notify)
    Page("Achievements", back, actions = {
        if (!progress.login) TextButton(signOut) { Text(if (progress.pending && !hasAccount) "Cancel" else "Sign out") }
    }) {
        when {
            progress.login -> LoginForm(warning ?: progress.message, mode, signIn) {
                visit("https://retroachievements.org/createaccount.php")
            }
            progress.phase == AchievementPhase.Playing -> AchievementList(progress, mode, warning) {
                visit("https://retroachievements.org/game/${progress.gameId}")
            }
            else -> Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (progress.pending) {
                    LinearProgressIndicator(Modifier.fillMaxWidth())
                    Text(if (progress.phase == AchievementPhase.SigningIn) "Signing in…" else "Loading achievements…")
                } else {
                    SectionTitle("${progress.user.ifEmpty { "RetroAchievements" }} · $mode")
                    Text(progress.message)
                    if (progress.phase == AchievementPhase.Account && retry != null)
                        Button(retry, shape = itemShape) { Text("Retry") }
                }
                if (warning != null) Note(warning, danger = true)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LoginForm(message: String, mode: String, signIn: (String, String, Boolean) -> Unit, register: () -> Unit) {
    // Never save credentials in an instance-state bundle on rotation.
    var user by remember { mutableStateOf("") }
    val password = remember { TextFieldState() }
    var rememberMe by remember { mutableStateOf(false) }
    val ready = user.isNotBlank() && password.text.isNotEmpty()
    val focus = LocalFocusManager.current
    fun submit() {
        if (!ready) return
        focus.clearFocus()
        signIn(user.trim(), password.text.toString(), rememberMe)
        password.clearText()
    }
    Box(Modifier.fillMaxSize().imePadding(), contentAlignment = Alignment.TopCenter) {
        Column(Modifier.widthIn(max = 460.dp).fillMaxWidth().verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Icon(PlayerIcons.Trophy, null, tint = MaterialTheme.colorScheme.primary)
                Text("RetroAchievements", style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
                Note(mode)
            }
            OutlinedTextField(user, { user = it }, Modifier.fillMaxWidth(), label = { Text("Username") },
                singleLine = true, shape = itemShape,
                keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Next),
                keyboardActions = KeyboardActions(onNext = { focus.moveFocus(FocusDirection.Down) }))
            OutlinedSecureTextField(password, Modifier.fillMaxWidth(), label = { Text("Password") },
                shape = itemShape, textObfuscationMode = TextObfuscationMode.Hidden,
                keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Password,
                    imeAction = ImeAction.Done), onKeyboardAction = { submit() })
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp)
                .toggleable(value = rememberMe, role = Role.Checkbox, onValueChange = { rememberMe = it }),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Checkbox(rememberMe, onCheckedChange = null)
                Text("Remember me")
            }
            if (message.isNotEmpty()) Note(message, danger = true)
            Button(::submit, Modifier.fillMaxWidth().heightIn(min = 48.dp), enabled = ready, shape = itemShape) {
                Text("Sign in")
            }
            Note("While signed in, vibeEmu sends each game’s ROM hash and your progress to RetroAchievements.")
            TextButton(register, Modifier.align(Alignment.CenterHorizontally)) { Text("Create account") }
        }
    }
}

private enum class AchievementFilter { All, Locked, Unlocked }

@Composable
private fun AchievementList(progress: AchievementProgress, mode: String, warning: String?, gamePage: () -> Unit) {
    var boards by remember(progress.gameId) { mutableStateOf(false) }
    var filter by rememberSaveable(progress.gameId) { mutableStateOf(AchievementFilter.All) }
    var search by rememberSaveable(progress.gameId) { mutableStateOf(false) }
    var query by rememberSaveable(progress.gameId) { mutableStateOf("") }
    val items = progress.items
    val visible = remember(items, filter, query) {
        items.filter {
            (filter == AchievementFilter.All || it.earned == (filter == AchievementFilter.Unlocked)) &&
                (it.title.contains(query.trim(), ignoreCase = true) ||
                    it.description.contains(query.trim(), ignoreCase = true))
        }
    }
    val list = rememberLazyListState()
    LaunchedEffect(filter, query) { list.scrollToItem(0) }
    LazyColumn(Modifier.fillMaxSize().imePadding(), state = list, contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item("summary") {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Note("${progress.user} · $mode")
                if (progress.presence.isNotBlank()) Note(progress.presence)
                Text(progress.game, Modifier.semantics { heading() }.clickable(onClickLabel = "Open game page",
                    onClick = gamePage), style = MaterialTheme.typography.titleLarge, color = MaterialTheme.colorScheme.primary)
                if (items.isNotEmpty()) {
                    val earned = items.filter { it.earned }
                    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        Text("${earned.size} of ${items.size} unlocked", style = MaterialTheme.typography.titleSmall)
                        Note("${earned.sumOf { it.points }} / ${items.sumOf { it.points }} pts")
                    }
                    LinearProgressIndicator(progress = { earned.size.toFloat() / items.size }, Modifier.fillMaxWidth())
                }
                if (warning != null) Note(warning, danger = true)
                if (progress.message.isNotEmpty()) Note(progress.message, danger = true)
                if (progress.disconnected) Note("Offline. Retrying…", danger = true)
            }
        }
        if (progress.leaderboards.isNotEmpty()) {
            item("switch") {
                TextButton({ boards = !boards }) { Text(if (boards) "Achievements" else "Leaderboards") }
            }
            if (boards) {
                items(progress.leaderboards) { board ->
                    Panel {
                        Column(Modifier.padding(12.dp)) {
                            Text(board.title, style = MaterialTheme.typography.titleMedium)
                            if (board.description.isNotBlank()) Text(board.description, style = MaterialTheme.typography.bodyMedium)
                            if (board.value.isNotBlank()) Note(board.value)
                        }
                    }
                }
                return@LazyColumn
            }
        }
        if (items.isEmpty()) {
            if (progress.message.isEmpty()) item { Note("No achievements for this game.") }
            return@LazyColumn
        }
        item("filters") {
            Column {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    AchievementFilter.entries.forEach {
                        FilterChip(filter == it, { filter = it }, label = { Text(it.name) })
                    }
                    if (!search) ToolButton(Icons.Default.Search, "Find an achievement", { search = true })
                }
                if (search) SearchField("Find an achievement", query, { query = it }) {
                    query = ""
                    search = false
                }
            }
        }
        if (visible.isEmpty()) item { Note("No matching achievements.") }
        items(visible, key = { it.id }) { item ->
            Panel {
                Row(Modifier.padding(horizontal = 12.dp, vertical = 10.dp).semantics(mergeDescendants = true) {},
                    horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    AchievementBadge(item.badge, item.earned, Modifier.size(46.dp))
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(item.title, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
                            Note("${item.points} pts")
                        }
                        Text(item.description, style = MaterialTheme.typography.bodyMedium)
                        when {
                            item.unsynced -> Note("Waiting to sync", danger = true)
                            item.earned -> Row(horizontalArrangement = Arrangement.spacedBy(6.dp),
                                verticalAlignment = Alignment.CenterVertically) {
                                Icon(PlayerIcons.Trophy, null, Modifier.size(16.dp), tint = MaterialTheme.colorScheme.primary)
                                Text("Unlocked", color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge)
                            }
                            item.unsupported -> Note("Unsupported")
                            item.challenge -> Note(if (item.measured.isEmpty()) "Challenge active" else "Challenge active · ${item.measured}")
                            else -> Note(item.measured.ifEmpty { "Locked" })
                        }
                    }
                }
            }
        }
    }
}
