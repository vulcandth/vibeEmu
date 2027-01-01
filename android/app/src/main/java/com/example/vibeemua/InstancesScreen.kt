package com.example.vibeemua

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

@Composable
internal fun LibraryScreen(
    model: LibraryModel,
    onPlay: (GameInstance, GameStart) -> Unit,
    saveSession: Boolean,
    settings: () -> Unit,
    about: () -> Unit,
    notify: (String) -> Unit,
    achievements: (() -> Unit)? = null,
    updates: AndroidUpdates? = null,
    touch: TouchStyle = TouchStyle(),
    applyTouch: (TouchStyle) -> Unit = {},
    prints: () -> Unit = {},
) {
    val browser = rememberSaveableStateHolder()
    val progress = progressActions(model, touch, applyTouch)
    var selectedId by rememberSaveable { mutableStateOf<String?>(null) }
    var pickerId by rememberSaveable { mutableStateOf<String?>(null) }
    var picking by rememberSaveable { mutableStateOf<LibraryAction?>(null) }
    fun pickerFailed(reason: String) {
        picking = null
        pickerId = null
        model.error = reason
    }
    val open = rememberOpenFile(::pickerFailed) { uri ->
        val action = picking
        if (action != null && uri != null) model.picked(action, pickerId, uri)
        picking = null
        pickerId = null
    }
    val art = rememberOpenFile(::pickerFailed, "image/*") { uri ->
        val id = pickerId
        if (id != null && uri != null) model.changeArt(id, uri)
        pickerId = null
    }
    val save = rememberCreateFile(::pickerFailed) { uri ->
        val id = pickerId
        if (id != null && uri != null) model.export(id, uri)
        pickerId = null
    }

    fun choose(action: LibraryAction, game: GameInstance? = null) {
        if (model.busy) return
        picking = action
        pickerId = game?.id
        open()
    }

    fun export(game: GameInstance) {
        if (model.busy) return
        pickerId = game.id
        save(game.nickname.withExtension("sav"))
    }

    // A hardware keyboard or TV remote can activate the focused row even
    // while the touch-blocking progress overlay is up.
    fun play(game: GameInstance, start: GameStart = GameStart.Play) { if (!model.busy) onPlay(game, start) }

    if (LocalPageActive.current) {
        LaunchedEffect(Unit) { if (model.games == null || (picking == null && pickerId == null)) model.refresh() }
        LaunchedEffect(model.message) { model.message?.let { model.message = null; notify(it) } }
    }

    val visit = browserLink(notify)
    val games = model.games
    val details = games?.find { it.game.id == selectedId }
    val input = if (model.showProgress) Modifier.clearAndSetSemantics {} else Modifier
    Box(Modifier.fillMaxSize().onPreviewKeyEvent { model.busy }.then(input), contentAlignment = Alignment.TopCenter) {
        DetailTransition(details, list = {
            if (games != null) {
                browser.SaveableStateProvider("games") {
                    LibraryBrowser(games, model.repository, saveSession, settings, about, prints, achievements,
                        updates, visit, progress, { choose(LibraryAction.Add) }, model::runDemo, { play(it) }, model::favorite) {
                        selectedId = it.id
                    }
                }
            } else if (model.loaded && !model.busy) {
                Button(onClick = model::refresh) { Text("Retry library") }
            }
        }) { entry ->
            val game = entry.game
            GameDetails(entry, model.repository, saveSession, { selectedId = null }, { play(game, it) },
                { model.favorite(game) }, { export(game) },
                chooseArt = { if (!model.busy) { pickerId = game.id; art() } },
                removeArt = { model.changeArt(game.id, null) }) { action ->
                if (model.busy) return@GameDetails
                if (action == LibraryAction.Replace || action == LibraryAction.Import) choose(action, game)
                else model.pending = LibraryRequest(action, game)
            }
        }
    }

    if (model.busy) {
        // Also block back and stray taps until a destructive request has committed.
        BackHandler(LocalPageActive.current) {}
        Box(Modifier.fillMaxSize().clickable(
            interactionSource = remember { androidx.compose.foundation.interaction.MutableInteractionSource() },
            indication = null, onClick = {},
        ), contentAlignment = Alignment.TopCenter) {
            if (model.showProgress) {
                // Block input immediately, but don't flash a bar for a quick refresh.
                var visible by remember { mutableStateOf(false) }
                LaunchedEffect(Unit) { delay(250); visible = true }
                if (visible) LinearProgressIndicator(Modifier.fillMaxWidth())
            }
        }
    }
    model.error?.let { error -> ErrorDialog("Library", error) { model.error = null } }
    model.pending?.let { request ->
        LibraryDialog(request, { model.pending = null }) { name -> model.confirm(request, name) }
    }
}

@Composable
private fun LibraryBrowser(
    games: List<LibraryGame>,
    repository: GameInstancesRepository,
    saveSession: Boolean,
    settings: () -> Unit,
    about: () -> Unit,
    prints: () -> Unit,
    achievements: (() -> Unit)?,
    updates: AndroidUpdates?,
    visit: (String) -> Unit,
    progress: ProgressActions,
    add: () -> Unit,
    demo: () -> Unit,
    play: (GameInstance) -> Unit,
    favorite: (GameInstance) -> Unit,
    details: (GameInstance) -> Unit,
) {
    var searching by rememberSaveable { mutableStateOf(false) }
    var query by rememberSaveable { mutableStateOf("") }
    var order by rememberSaveable { mutableStateOf(LibraryOrder.Played) }
    var stars by rememberSaveable { mutableStateOf(false) }
    val filtered = remember(games, query, order, stars) { games.filtered(query, stars, order) }
    val recent = filtered.firstOrNull()?.takeIf {
        !searching && !stars && order == LibraryOrder.Played && it.game.lastPlayedMillis != null
    }
    fun clearSearch() { query = ""; searching = false }
    BackHandler(searching && LocalPageActive.current) { clearSearch() }

    Column(Modifier.widthIn(max = 880.dp).fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(start = 18.dp, end = 6.dp).heightIn(min = 60.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Image(painterResource(R.mipmap.ic_launcher_foreground), null, Modifier.size(35.dp))
            Text("vibeEmu", Modifier.weight(1f).padding(start = 10.dp),
                style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (achievements != null) ToolButton(PlayerIcons.Trophy, "Achievements", achievements)
            ToolButton(PlayerIcons.Printer, "Print gallery", prints)
            ToolButton(Icons.Default.Info, "Help and about", about)
            ToolButton(Icons.Default.Settings, "Settings", settings)
        }
        if (searching) {
            val focus = remember { FocusRequester() }
            SearchField("Search games", query, { query = it },
                Modifier.padding(horizontal = 16.dp).focusRequester(focus), ::clearSearch)
            if (LocalPageActive.current) LaunchedEffect(Unit) { focus.requestFocus() }
        }
        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (!searching) item("header") {
                Row(Modifier.fillMaxWidth().heightIn(min = 58.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("Library", Modifier.weight(1f).semantics { heading() },
                        style = MaterialTheme.typography.headlineMedium)
                    if (games.isNotEmpty()) ToolButton(Icons.Default.Search, "Search games", { searching = true })
                    if (games.isNotEmpty()) {
                        FilledTonalButton(add, Modifier.heightIn(min = 48.dp), contentPadding = PaddingValues(horizontal = 16.dp)) {
                            Icon(Icons.Default.Add, null, Modifier.size(20.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Add")
                        }
                    }
                    ProgressMenu(progress)
                }
            }
            if (!searching) updates?.notice?.let { version ->
                item("update") { UpdateNotice(version, visit) { updates.dismiss(version) } }
            }
            if (games.isEmpty()) {
                item("empty") {
                    Panel {
                        Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            Button(add, Modifier.fillMaxWidth().heightIn(min = 48.dp), shape = itemShape) {
                                Icon(Icons.Default.Add, null)
                                Spacer(Modifier.width(6.dp))
                                Text("Add game")
                            }
                        }
                    }
                }
                item("demo") { FeaturedGame(null, repository, demo) }
            } else {
                if (recent != null) item("last") {
                    FeaturedGame(recent.game, repository, { play(recent.game) }, { details(recent.game) },
                        resume = saveSession && recent.hasSession)
                }
                if (games.size > 1 || searching || stars) item("sort") {
                    SortControls(order, { order = it }, stars, { stars = !stars })
                }
                if (filtered.isEmpty()) item("no-matches") {
                    Panel {
                        Column(Modifier.padding(16.dp)) {
                            Text(if (stars) "No matching favorites" else "No matching games",
                                style = MaterialTheme.typography.titleMedium)
                            TextButton(onClick = { stars = false; clearSearch() }) { Text("Show all games") }
                        }
                    }
                }
                items(filtered.filter { it.game.id != recent?.game?.id }, key = { it.game.id }) { entry ->
                    val game = entry.game
                    LibraryRow(game, repository, { play(game) }, { favorite(game) }, { details(game) },
                        resume = saveSession && entry.hasSession)
                }
                if (games.none { it.currentDemo } && !searching && !stars) item("try-demo") {
                    TextButton(demo, Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                        Text(if (games.any { it.game.demo }) "Play Cloudrise · Air Mail" else "Try Cloudrise")
                    }
                }
            }
        }
    }
}

@Composable
private fun SortControls(order: LibraryOrder, select: (LibraryOrder) -> Unit, stars: Boolean, favorite: () -> Unit) {
    var showing by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f)) {
            TextButton(onClick = { showing = true }, contentPadding = PaddingValues(horizontal = 4.dp)) {
                Text(order.title, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, false))
                Icon(Icons.Default.ArrowDropDown, null)
            }
            DropdownMenu(showing, { showing = false }) {
                LibraryOrder.entries.forEach { value ->
                    DropdownMenuItem(text = { Text(value.title) }, onClick = { select(value); showing = false },
                        trailingIcon = { if (value == order) Icon(Icons.Default.Check, "Selected") })
                }
            }
        }
        FavoriteButton(stars, "Favorites only", true, favorite)
    }
}
