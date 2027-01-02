package com.example.vibeemua

import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun UpdatePanel(updates: AndroidUpdates, visit: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    Panel {
        ToggleRow("Check daily", updates.daily, "Contact GitHub when the library opens", changed = updates::enable)
        val latest = updates.latest
        val status = when {
            updates.checking -> "Checking GitHub…"
            updates.failure != null -> updates.failure
            latest == null -> null
            updates.localBuild -> "Public version ${latest.name} installs separately."
            updates.newer != null -> "Version ${latest.name} is available."
            else -> "You’re up to date."
        }
        status?.let {
            Text(it, Modifier.padding(horizontal = 16.dp).padding(top = 6.dp).semantics {
                liveRegion = LiveRegionMode.Polite
            }, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        }
        FlowRow(Modifier.fillMaxWidth().padding(horizontal = 6.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                TextButton({ scope.launch { updates.check(manual = true) } }, enabled = !updates.checking) {
                    Text("Check for updates")
                }
                if (updates.checking) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
            }
            TextButton({ visit("https://vulcandth.github.io/vibeEmu/privacy/") }) {
                Text("Privacy policy")
            }
        }
        if (latest != null && !updates.checking && (updates.newer != null || updates.localBuild)) {
            PageLink("View release") { visit(latest.url) }
        }
    }
}

@Composable
internal fun UpdateNotice(version: AppVersion, visit: (String) -> Unit, dismiss: () -> Unit) {
    Panel(color = MaterialTheme.colorScheme.primaryContainer) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton({ visit(version.url) }, Modifier.weight(1f)) {
                Text("vibeEmu ${version.name} available")
            }
            ToolButton(Icons.Default.Close, "Dismiss this update", dismiss)
        }
    }
}
