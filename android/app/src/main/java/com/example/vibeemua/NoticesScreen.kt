package com.example.vibeemua

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.IOException

@Composable
internal fun <T> rememberAsset(filename: String, parse: (String) -> T): State<T?> {
    val assets = LocalContext.current.assets
    return produceState<T?>(null, assets, filename) {
        value = withContext(Dispatchers.IO) {
            val text = try {
                assets.open("licenses/$filename").bufferedReader().use { it.readText() }
            } catch (_: IOException) {
                "Couldn’t open the bundled file $filename."
            }
            parse(text)
        }
    }
}

@Composable
internal fun NoticesScreen(back: () -> Unit) {
    val mit by rememberAsset("LICENSE.txt") { it }
    val report by rememberAsset("THIRD_PARTY_LICENSES.md") { noticeIndex(it) }
    var query by rememberSaveable { mutableStateOf("") }
    var selected by rememberSaveable { mutableStateOf<Int?>(null) }
    val list = rememberLazyListState()
    val entries = remember(report, mit) {
        report?.let { listOf(Notice("vibeEmu", listOf("MIT License"), mit ?: "Loading…")) + it }
    }
    val current = selected?.let { entries?.getOrNull(it) }
    LaunchedEffect(query) { list.scrollToItem(0) }
    DetailTransition(current, list = {
        Page("Licenses and credits", back) {
            SearchField("Package or license", query, { query = it }, Modifier.padding(16.dp, 8.dp))
            if (entries == null) LinearProgressIndicator(Modifier.fillMaxWidth())
            else {
                val matches = remember(entries, query) {
                    entries.indices.filter { entries[it].matches(query) }
                }
                LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(bottom = 16.dp)) {
                    if (matches.isEmpty()) item { Note("No matching licenses.", Modifier.padding(16.dp)) }
                    items(matches, key = { it }) { i ->
                        val entry = entries[i]
                        PageLink(entry.title, entry.summary) { selected = i }
                    }
                }
            }
        }
    }) { notice ->
        Page(notice.title, { selected = null }) {
            SelectionContainer(Modifier.verticalScroll(rememberScrollState()).padding(16.dp)) {
                Text(notice.body, style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}
