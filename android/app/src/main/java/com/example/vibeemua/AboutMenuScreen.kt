package com.example.vibeemua

import android.content.ClipData
import android.content.ClipboardManager
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp

@Composable
internal fun AboutMenuScreen(
    back: () -> Unit,
    notify: (String) -> Unit,
    androidLicenses: () -> Unit,
    notices: () -> Unit,
    troubleshooting: () -> String?,
    updates: AndroidUpdates? = null,
) {
    val visit = browserLink(notify)
    val context = LocalContext.current
    var report by rememberSaveable { mutableStateOf<String?>(null) }
    report?.let { preview ->
        AlertDialog(
            onDismissRequest = { report = null },
            title = { Text("Troubleshooting") },
            text = {
                SelectionContainer {
                    Text(preview, Modifier.verticalScroll(rememberScrollState()), fontFamily = FontFamily.Monospace)
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    val clip = ClipData.newPlainText("vibeEmu", preview)
                    context.getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
                    report = null
                    if (android.os.Build.VERSION.SDK_INT < 33) notify("Copied")
                }) { Text("Copy") }
            },
            dismissButton = { TextButton(onClick = { report = null }) { Text("Cancel") } },
        )
    }
    var expanded by rememberSaveable { mutableStateOf(false) }
    Page("Help and about", back) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                Image(painterResource(R.mipmap.ic_launcher_foreground), null, Modifier.size(60.dp))
                Column {
                    Text("vibeEmu ${BuildConfig.VERSION_NAME}", style = MaterialTheme.typography.headlineSmall)
                }
            }
            if (updates != null) UpdatePanel(updates, visit)
            SectionTitle("A note from Vulcandth")
            Panel {
                Column(Modifier.padding(16.dp, 14.dp, 16.dp, 0.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (expanded) {
                        val note by rememberAsset("author.txt") { it }
                        SelectionContainer { Text(note ?: "Loading…", style = MaterialTheme.typography.bodyMedium) }
                    } else {
                        Text("I started vibeEmu for fun, to learn Rust and to see how far I could get with vibe coding. I described what I wanted and an AI agent wrote much of the code.",
                            style = MaterialTheme.typography.bodyMedium)
                        Text("SameBoy and BGB inspired me. I hope you’ll try them both. Their authors put years of research and a lot of heart into understanding the Game Boy. Passing a test doesn’t make vibeEmu a better emulator.",
                            style = MaterialTheme.typography.bodyMedium)
                    }
                }
                TextButton({ expanded = !expanded }, Modifier.padding(horizontal = 6.dp)) {
                    Text(if (expanded) "Show less" else "Read the full author’s note")
                }
                HorizontalDivider()
                PageLink("SameBoy", "By Lior Halphon") { visit("https://sameboy.github.io/") }
                PageLink("BGB", "By beware") { visit("https://bgb.bircd.org/") }
            }
            SectionTitle("Playing a game")
            Panel {
                ItemRow("Library", detail = "Tap Add game or open a .gb or .gbc file in your file manager. Manage saves in Game details.")
                ItemRow("Controls", detail = "Adjust the layout and test buttons in Settings → Controls.")
                ItemRow("Speed buttons", detail = "Tap Fast-forward or Slow down to toggle. Hold either button for a temporary change.")
                ItemRow("Pause", detail = "Press Back to pause. Choose Resume in the library to pick up where you left off.")
                ItemRow("In-game saves", detail = "Use the game’s Save command before exporting a .sav file from Game details.")
                ItemRow("Library backup", detail = "Open ⋮ beside Library to back up or restore progress. Keep your ROMs separately.")
                ItemRow("Printing", detail = "Turn on Game Boy Printer in Print gallery, then print from the game. In Cloudrise, press A at the title, in free flight or after a win.")
            }
            SectionTitle("Community")
            Panel {
                PageLink("vibeEmu website") { visit("https://vulcandth.github.io/vibeEmu/") }
                PageLink("Join the Discord") { visit("https://discord.gg/nPUXg3PdcX") }
                PageLink("Source code on GitHub") { visit("https://github.com/vulcandth/vibeEmu") }
                PageLink("Copy troubleshooting info…") {
                    report = troubleshooting()
                    if (report == null) notify("Could not read system information.")
                }
                PageLink("Report a problem") { visit("https://github.com/vulcandth/vibeEmu/issues") }
            }
            SectionTitle("Offline licenses")
            Panel {
                PageLink("Licenses and credits", "vibeEmu, emulation sources and Rust packages", action = notices)
                PageLink("Android libraries", "Android and Kotlin dependencies", action = androidLicenses)
            }
        }
    }
}
