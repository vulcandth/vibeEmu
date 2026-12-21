package com.example.vibeemua

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp

@Composable
internal fun AboutMenuScreen(
    back: () -> Unit,
    notify: (String) -> Unit,
    androidLicenses: () -> Unit,
    notices: () -> Unit,
) {
    val uri = LocalUriHandler.current
    fun visit(url: String) {
        try {
            uri.openUri(url)
        } catch (_: IllegalArgumentException) {
            notify("No browser available to open $url")
        }
    }
    var expanded by rememberSaveable { mutableStateOf(false) }
    Page("Help and about", back) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                Image(painterResource(R.mipmap.ic_launcher_foreground), null, Modifier.size(60.dp))
                Column {
                    Text("vibeEmu ${BuildConfig.VERSION_NAME}", style = MaterialTheme.typography.headlineSmall)
                    Note("Game Boy and Game Boy Color for Android")
                }
            }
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
                ItemRow("Library", detail = "Add a .gb or .gbc file or try Cloudrise. Open a game’s details to rename it, move a battery save or change the ROM.")
                ItemRow("Controls", detail = "Slide between directions or press two buttons at once. Adjust the layout and test your controls in Settings.")
                ItemRow("Fast-forward", detail = "Hold the speed button for a burst, or tap it to stay in fast-forward. Tap again to return to normal speed.")
                ItemRow("Pause", detail = "Tap pause or press Back for save states, screenshots and settings. Returning to the library ends the session.")
                ItemRow("Saves", detail = "Each game has its own battery save. Save states are separate snapshots. Use an in-game save before changing hardware or connecting an accessory.")
            }
            SectionTitle("Community")
            Panel {
                PageLink("vibeEmu website") { visit("https://vulcandth.github.io/vibeEmu/") }
                PageLink("Join the Discord") { visit("https://discord.gg/nPUXg3PdcX") }
                PageLink("Source code on GitHub") { visit("https://github.com/vulcandth/vibeEmu") }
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
