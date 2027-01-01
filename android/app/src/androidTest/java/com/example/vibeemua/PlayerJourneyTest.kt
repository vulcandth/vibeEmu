package com.example.vibeemua

import android.app.UiAutomation
import android.content.res.Configuration
import android.graphics.BitmapFactory
import android.view.KeyEvent
import android.view.accessibility.AccessibilityNodeInfo
import androidx.activity.BackEventCompat
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import java.io.File

/** Exercise the bundled cartridge through the actual Activity. Set the gallery
 * argument only on a clean, disposable emulator to capture the documentation. */
class PlayerJourneyTest {
    @get:Rule val ui = createEmptyComposeRule()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val automation = instrumentation.uiAutomation
    private val gallery = galleryEnabled

    private fun await(matcher: SemanticsMatcher) {
        ui.waitUntil(30_000) { ui.onAllNodes(matcher).hasMatch() }
    }
    private fun tap(label: String) {
        await(hasText(label) and isEnabled())
        val target = ui.onNodeWithText(label)
        if (hasAnyAncestor(hasScrollAction()).matches(target.fetchSemanticsNode())) target.performScrollTo()
        target.performClick()
    }
    private fun control(name: String): AccessibilityNodeInfo? {
        val root = automation.rootInActiveWindow ?: return null
        if (root.packageName?.toString() != context.packageName) return null
        // Compose exposes its controls as virtual children. Android's text
        // search may only index the host View, so walk the active root.
        fun find(node: AccessibilityNodeInfo): AccessibilityNodeInfo? {
            if (node.contentDescription?.toString() == name && node.isVisibleToUser) return node
            for (i in 0 until node.childCount) {
                val child = node.getChild(i) ?: continue
                find(child)?.let { return it }
            }
            return null
        }
        return find(root)
    }

    private fun liveButton(name: String): AccessibilityNodeInfo {
        var button: AccessibilityNodeInfo? = null
        ui.waitUntil(15_000) {
            button = control(name)
            button != null
        }
        return checkNotNull(button)
    }

    private fun openMenu() {
        assertTrue(liveButton("Menu").performAction(AccessibilityNodeInfo.ACTION_CLICK))
        await(hasText("Resume") and isEnabled())
    }

    // Waiting for the old Compose root to go idle while Android tears it down
    // on rotation can hang Espresso. Check the new display and toolbar directly.
    private fun rotate(vm: EmulatorViewModel, rotation: Int, portrait: Boolean) {
        val previous = vm.display.view
        check(automation.setRotation(rotation))
        ui.waitUntil(20_000) {
            val view = vm.display.view
            val window = view?.rootView
            view != null && view !== previous && window != null && window.width > 0 && window.height > 0 &&
                window.hasWindowFocus() && (window.height > window.width) == portrait &&
                !vm.emulator.isPaused() && control("Menu") != null
        }
    }

    private fun capture(name: String) = ui.captureGallery(name, ::fullscreenHint) { bitmap ->
        if (name == "wide" || name == "play") {
            val readable = bitmap.copy(android.graphics.Bitmap.Config.ARGB_8888, false)
            try { checkToolbar(readable) } finally { readable.recycle() }
        }
    }

    /** Android pauses the game while its first-run immersive navigation
     * hint owns focus. Only the isolated gallery AVD opts into acknowledging it. */
    private fun fullscreenHint() {
        if (!gallery) return
        val root = automation.rootInActiveWindow ?: return
        if (root.packageName?.toString() !in listOf("android", "com.android.systemui")) return
        val swipe = root.findAccessibilityNodeInfosByText("swipe")
        val accept = root.findAccessibilityNodeInfosByText("Got it").singleOrNull()
        if (swipe.isEmpty() || accept == null) return
        val button = if (accept.isClickable) accept else accept.parent
        if (button?.isClickable == true) button.performAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK)
    }

    // Semantics alone missed an AndroidView drawing over visible buttons.
    // On the opt-in full-screen AVD, check both icons in the composed window.
    private fun checkToolbar(image: android.graphics.Bitmap) {
        for (name in listOf("Menu", "Fast-forward")) {
            val box = android.graphics.Rect().also(liveButton(name)::getBoundsInScreen)
            val pixels = image
            var highlights = 0
            for (y in box.top until box.bottom) {
                for (x in box.left until box.right) {
                    val pixel = pixels.getPixel(x, y)
                    if (android.graphics.Color.red(pixel) > 175 && android.graphics.Color.blue(pixel) > 175) highlights++
                }
            }
            assertTrue("$name was painted over", highlights > 6)
        }
    }

    private fun linkGame(scenario: ActivityScenario<MainActivity>, vm: EmulatorViewModel) {
        val saved = vm.options.link
        val savedRoom = vm.options.room
        val original = vm.options.serialPeripheral
        val bridge = NativeBridge()
        val partner = bridge.create(0)
        fun peer(paused: Boolean) = checkNotNull(bridge.pollLink(partner, paused))
        fun field(name: String) = ui.onNode(hasText(name) and hasSetTextAction()).performScrollTo()
        fun back() = ui.onNodeWithContentDescription("Back").performClick()
        fun freePort() = java.net.ServerSocket(0).use { it.localPort }
        try {
            assertTrue(bridge.loadRom(partner, ByteArray(32768)))
            tap("Peripherals")
            tap("Serial device")
            tap("Mobile Adapter GB")
            ui.onNodeWithText("P2P port").assertDoesNotExist()
            tap("Adapter settings")
            field("P2P port").performTextReplacement("70000")
            ui.onNodeWithText("Apply adapter settings").assertIsNotEnabled()
            tap("Adapter settings")
            ui.onNodeWithText("P2P port").assertDoesNotExist()
            tap("Serial device")
            tap("Link cable")
            await(hasText("Listen") and isEnabled())
            if (saved.host.isNotEmpty()) field("Host or IP address").performTextReplacement("")
            ui.onNodeWithText("Connect").assertIsNotEnabled()
            capture("cable")
            // An invalid paste must never be truncated to a different valid port.
            field("Port").performTextReplacement("655360")
            ui.onNodeWithText("Listen").assertIsNotEnabled()
            val port = freePort()
            field("Port").performTextReplacement(port.toString())
            tap("Listen")
            await(hasText("Listening on port $port"))
            ui.onNodeWithText("Serial device").assertIsNotEnabled()
            assertEquals(port, OptionsRepository(context).load().link.port)
            scenario.recreate()
            await(hasText("Listening on port $port"))
            assertTrue(bridge.startLink(partner, false, "127.0.0.1", port))
            ui.waitUntil(15_000) { peer(true).peerPaused && vm.link.status.peerPaused }
            back()
            back()
            await(hasText("Disconnect"))
            ui.onNodeWithText("Quick save").assertDoesNotExist()
            tap("Resume")
            await(hasText("Partner paused · Menu"))
            ui.waitUntil(10_000) { !peer(true).peerPaused }
            assertTrue(vm.emulator.isPaused())
            peer(false)
            ui.waitUntil(10_000) { !vm.emulator.isPaused() }
            peer(true)
            tap("Partner paused · Menu")
            ui.waitUntil(10_000) { peer(false).peerPaused && !vm.link.status.peerPaused }
            assertTrue(vm.emulator.isPaused())
            tap("Disconnect")
            await(hasText("Quick save") and isEnabled())
            ui.waitUntil(10_000) { !peer(false).active }

            // Swap roles and let the other device end this connection.
            val hostPort = freePort()
            assertTrue(bridge.startLink(partner, true, "", hostPort))
            ui.waitUntil(10_000) { peer(false).listeningPort == hostPort }
            tap("Settings")
            tap("Peripherals")
            field("Port").performTextReplacement(hostPort.toString())
            field("Host or IP address").performTextReplacement("bad address")
            ui.onNodeWithText("Connect").assertIsNotEnabled()
            field("Host or IP address").performTextReplacement(" 127.0.0.1 ")
            tap("Connect")
            await(hasText("Connected"))
            assertEquals(LinkEndpoint("127.0.0.1", hostPort), OptionsRepository(context).load().link)
            ui.waitUntil(10_000) { peer(false).peerPaused }
            bridge.disconnectLink(partner)
            await(hasText("Connect") and isEnabled())

            tap("Serial device")
            tap("Four Player Adapter")
            await(hasText("Host room") and isEnabled())
            val roomPort = freePort()
            field("Port").performTextReplacement(roomPort.toString())
            tap("Host room")
            await(hasText("Player 1 (you)"))
            await(hasText("Close room"))
            assertEquals(roomPort, OptionsRepository(context).load().room.port)
            assertEquals(hostPort, OptionsRepository(context).load().link.port)
            assertTrue(bridge.startLink(partner, false, "127.0.0.1", roomPort, true))
            ui.waitUntil(10_000) { peer(true).player == 2 && vm.link.status.peerPaused }
            scenario.recreate()
            await(hasText("Player 1 (you)"))
            assertEquals(listOf("Paused", "Paused", "Open", "Open"), vm.link.status.seats.lines())
            tap("Close room")
            ui.waitUntil(10_000) { !peer(false).active && !vm.link.status.active }

            val guestPort = freePort()
            assertTrue(bridge.startLink(partner, true, "", guestPort, true))
            ui.waitUntil(10_000) { peer(false).player == 1 }
            field("Host or IP address").performTextReplacement("127.0.0.1")
            field("Port").performTextReplacement(guestPort.toString())
            tap("Join room")
            await(hasText("Player 2 (you)"))
            await(hasText("Leave room"))
            // A guest's roster has no private host address or dynamic port.
            capture("room")
            back()
            back()
            await(hasText("Leave room"))
            ui.onNodeWithText("Quick save").assertDoesNotExist()
            peer(true)
            ui.waitUntil(10_000) { vm.link.status.peerPaused }
            tap("Resume")
            await(hasText("Room paused · Menu"))
            ui.waitUntil(10_000) { !peer(true).peerPaused }
            tap("Room paused · Menu")
            tap("Leave room")
            ui.waitUntil(10_000) { peer(false).seats.lines()[1] == "Open" }
            await(hasText("Quick save") and isEnabled())
            assertTrue(vm.emulator.isPaused())
        } finally {
            bridge.discard(partner)
            scenario.onActivity { vm.changeOptions(vm.options.copy(link = saved, room = savedRoom, serialPeripheral = original)) }
        }
    }

    /** Exercise the serial port, not a seeded bitmap. Only touch this test's private prints. */
    private fun printPostcards(scenario: ActivityScenario<MainActivity>, vm: EmulatorViewModel) {
        val album = PrintAlbum(context.filesDir)
        fun entries() = runBlocking { album.entries() }
        check(entries().isEmpty()) { "The print test requires an empty gallery." }
        val original = vm.options.serialPeripheral
        val created = mutableListOf<Paper>()
        fun back() = ui.onNodeWithContentDescription("Back").performClick()
        fun press(action: InputAction, millis: Long) {
            val key = directions.singleOrNull { it.action == action }
            val pad = if (key == null) ui.onNodeWithText(action.label) else ui.onNodeWithTag("touch-dpad")
            pad.performTouchInput { down(if (key == null) center else Offset(width * key.x, height * key.y)) }
            try { Thread.sleep(millis) } finally { pad.performTouchInput { up() } }
        }
        try {
            tap("Print gallery")
            await(hasText("No prints yet"))
            tap("Game Boy Printer")
            ui.waitUntil(15_000) { vm.options.attachment == Attachment.Printer && !vm.busy }
            back()
            await(hasText("Print gallery"))
            ui.onNodeWithText("Quick save").assertDoesNotExist()
            tap("Resume")
            ui.waitUntil(15_000) { !vm.emulator.isPaused() }
            // Fill the documentation gallery with different views of the demo.
            val moves = if (gallery) listOf(
                InputAction.Left to 4100L, InputAction.Down to 2800L,
                InputAction.Right to 2200L, InputAction.Up to 2600L,
            ) else listOf(InputAction.Left to 800L, InputAction.Right to 800L)
            for ((direction, duration) in moves) {
                press(direction, duration)
                press(InputAction.A, 240)
                ui.waitUntil(50_000) { entries().size > created.size }
                val latest = entries().first()
                created.add(latest)
                val picture = checkNotNull(runBlocking { album.picture(latest.id) })
                assertEquals(160, picture.pixels.width)
                assertEquals(144, picture.pixels.height)
                val uri = picture.pixels.shareUri(context, picture.png)
                try {
                    assertArrayEquals(picture.png, context.openDocument(uri).use { it.readBytes() })
                } finally { context.contentResolver.delete(uri, null, null) }
            }
            openMenu()
            tap("Print gallery")
            await(hasContentDescription("Open print"))
            ui.waitUntil(15_000) { ui.onAllNodesWithContentDescription("Open print").fetchSemanticsNodes().size == moves.size }
            ui.onAllNodesWithContentDescription("Open print")[0].performClick()
            await(hasContentDescription("Print preview"))
            ui.onNodeWithContentDescription("Favorite").performClick()
            ui.waitUntil(10_000) { entries().first().favorite }
            scenario.recreate()
            await(hasContentDescription("Print preview"))
            ui.onNodeWithContentDescription("Favorite").assertIsOn()
            capture("print")
            back()
            await(hasText("Print gallery"))
            capture("prints")
            ui.onNodeWithContentDescription("Favorites only").performClick()
            ui.onAllNodesWithContentDescription("Open print").assertCountEquals(1)
            ui.onNodeWithContentDescription("Open print").performClick()
            ui.onNodeWithContentDescription("Delete print").performClick()
            tap("Cancel")
            assertEquals(moves.size, entries().size)
            ui.onNodeWithContentDescription("Delete print").performClick()
            tap("Delete")
            await(hasText("No favorites yet"))
            assertEquals(created.dropLast(1).map { it.id }.reversed(), entries().map { it.id })
            tap("Game Boy Printer")
            ui.waitUntil(15_000) { vm.options.attachment == null && !vm.busy }
            back()
            await(hasText("Quick save") and isEnabled())
        } finally {
            scenario.onActivity { vm.changeOptions(vm.options.copy(serialPeripheral = original)) }
            for (entry in entries()) if (created.any { it.id == entry.id }) runBlocking { album.delete(entry) }
        }
    }

    private fun leavePaletteEditor() {
        val back = hasContentDescription("Back") and hasAnyAncestor(isDialog())
        ui.onNode(back).assertIsDisplayed().performClick()
        ui.waitUntil(15_000) {
            ui.onAllNodes(back).fetchSemanticsNodes(atLeastOneRootRequired = false).isEmpty()
        }
        ui.onNodeWithContentDescription("Back").performClick()
    }

    private fun editPalette(scenario: ActivityScenario<MainActivity>) {
        tap("Video & Colors")
        await(hasText("CGB colors"))
        capture("video")
        val original = OptionsRepository(context).load().cgbColors
        for (mode in listOf(CgbColors.Lcd, CgbColors.DmgPalette, original)) {
            if (OptionsRepository(context).load().cgbColors == mode) continue
            tap("CGB colors")
            tap(mode.label)
            ui.waitUntil(5_000) { OptionsRepository(context).load().cgbColors == mode }
        }
        tap("Edit colors")
        await(hasContentDescription("Cloudrise preview"))
        // Use the real editor without committing the gallery's sunset colors.
        DmgPalette(PaletteChoice.Sunset).colors().forEachIndexed { index, color ->
            val swatch = ui.onNodeWithTag("shade-$index")
            swatch.activateEditorControl().assertIsSelected()
            ui.onNodeWithTag("shade-hex").performTextReplacement(DmgPalette.hex(color))
            swatch.assertContentDescriptionEquals("Shade ${index + 1}, #${DmgPalette.hex(color)}")
        }
        ui.onNodeWithTag("shade-1").activateEditorControl().assertIsSelected()
        ui.onNodeWithTag("shade-hex").assertTextContains("F48B79")
        capture("palette")
        // Activity recreation must preserve both the draft and the selected
        // swatch. Back should discard it without touching the live game.
        scenario.recreate()
        await(hasContentDescription("Cloudrise preview"))
        ui.onNodeWithTag("shade-1").assertIsSelected()
        ui.onNodeWithTag("shade-hex").assertTextContains("F48B79")
        leavePaletteEditor()
        ui.onNodeWithTag("shade-hex").assertDoesNotExist()
    }

    private fun editControls() {
        tap("Controls")
        await(hasText("Cartridge rumble"))
        capture("controls")
        ui.onNodeWithContentDescription("Back").performClick()
        tap("Layout")
        await(hasTestTag("move-FastForward"))
        val boost = ui.onNodeWithTag("move-FastForward")
        val original = boost.fetchSemanticsNode().boundsInRoot
        val a = ui.onNodeWithTag("move-A").fetchSemanticsNode().boundsInRoot
        val b = ui.onNodeWithTag("move-B").fetchSemanticsNode().boundsInRoot
        val destination = Offset(a.center.x, b.bottom + original.height * .6f)
        boost.performTouchInput { swipe(center, center + destination - original.center, 315) }
        boost.assertIsSelected()
        assertTrue("Fast-forward should move below its starting position",
            boost.fetchSemanticsNode().boundsInRoot.top >= original.bottom - 1f)
        capture("arrange")
        val button = ui.onNodeWithTag("move-A")
        button.performTouchInput { swipe(center, center - Offset(0f, height * .45f), 250) }
        button.assertIsSelected()
        assertTrue(button.fetchSemanticsNode().boundsInRoot.center.y < a.center.y)
        capture("unlink")
        ui.onNodeWithContentDescription("Snap to grid").performClick()
        ui.onNodeWithContentDescription("Add button").performClick()
        ui.onNodeWithText("Turbo A").activateEditorControl()
        ui.onNodeWithTag("move-TurboA").assertIsSelected()
        capture("turbo")
        // The editor can recompose before the Add button dialog releases
        // its input window. Send Back only once the editor has focus again.
        liveButton("Test layout")
        instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        await(hasText("Discard"))
        ui.onNodeWithText("Discard").performClick()
        ui.waitUntil(15_000) { ui.onAllNodes(hasTestTag("layout-stage")).fetchSemanticsNodes().isEmpty() }
        await(hasText("Layout"))
    }

    private fun resumeOnSuperGameBoy(
        scenario: ActivityScenario<MainActivity>,
        vm: EmulatorViewModel,
        repo: GameInstancesRepository,
        id: String,
    ) {
        // Use the normal candidate/restore path. This test has no business
        // committing draft hardware preferences on the installation.
        val game = checkNotNull(repo.get(id))
        val state = repo.instanceDir(id).walkTopDown().single { it.name == "quick.vstate" }
        val colorSave = state.readBytes()
        val settings = MachineSettingsStore(File(context.cacheDir, "sgb-test-${System.nanoTime()}"))
        scenario.onActivity {
            vm.states.prepare(context, game,
                AppOptions(emulationMode = EmulationMode.ForceSgb, builtInBoot = true), settings, GameStart.ChooseState)
        }
        await(hasText("Load state for Cloudrise?"))
        ui.onNodeWithTag("resume-slot-11").assertIsNotEnabled()
        ui.onNodeWithText("Load state").assertIsNotEnabled()
        tap("Cancel")
        scenario.onActivity {
            vm.states.prepare(context, game,
                AppOptions(emulationMode = EmulationMode.ForceSgb, builtInBoot = true), settings)
        }
        await(hasText("Can’t resume Cloudrise"))
        tap("Start game")
        ui.waitUntil(30_000) {
            fullscreenHint()
            !vm.emulator.isPaused() && vm.emulator.isSgbHost && vm.display.dimensions == FrameSize(256, 224)
        }
        if (gallery) {
            // Let the game upload the border palettes, tiles and map.
            Thread.sleep(4200)
            capture("sgb")
        }
        openMenu()
        // Changing the border in Settings must update the editor even if
        // we go straight to Layout without ever resuming the game.
        val options = vm.options
        try {
            scenario.onActivity { vm.changeOptions(options.copy(showSgbBorder = false)) }
            ui.waitUntil(10_000) { vm.display.dimensions == FrameSize(160, 144) }
            assertTrue(vm.emulator.isPaused())
        } finally {
            scenario.onActivity { vm.changeOptions(options) }
        }
        ui.waitUntil(10_000) { vm.display.dimensions == FrameSize(256, 224) }
        assertTrue(vm.emulator.isPaused())
        tap("Return to library")
        ui.waitUntil(20_000) { vm.states.instanceId == null && !vm.emulator.isReady() }
        assertArrayEquals("Changing models must preserve the CGB slot", colorSave, state.readBytes())
    }

    @Test fun playPauseBoostAndReturnThroughRealControls() {
        val repo = GameInstancesRepository(context)
        check(repo.list().isEmpty()) { "Run on an empty test installation." }
        var gameId: String? = null
        try {
            ActivityScenario.launch(MainActivity::class.java).use { scenario ->
                lateinit var vm: EmulatorViewModel
                scenario.onActivity { vm = ViewModelProvider(it)[EmulatorViewModel::class.java] }
                try {
                    await(hasText("Play demo"))
                    capture("library")
                    ui.onNodeWithContentDescription("Print gallery").performClick()
                    await(hasText("No prints yet"))
                    ui.onNodeWithContentDescription("Back").performClick()
                    tap("Play demo")
                    ui.waitUntil(30_000) { vm.game != null }
                    if (gallery) {
                        Thread.sleep(1600)
                        fullscreenHint()
                    }
                    ui.waitUntil(30_000) { fullscreenHint(); !vm.emulator.isPaused() }
                    gameId = vm.game!!.id
                    val portrait = context.resources.configuration.orientation == Configuration.ORIENTATION_PORTRAIT
                    await(hasTestTag("touch-dpad"))
                    ui.waitUntil(30_000) { fullscreenHint(); vm.display.sample.measured > 0 }
                    Thread.sleep(3500)
                    capture(if (portrait) "play" else "wide")
                    val pad = ui.onNodeWithTag("touch-dpad")
                    val actions = ui.onNodeWithTag("touch-actions")
                    val face = actions.fetchSemanticsNode().boundsInRoot.center - pad.fetchSemanticsNode().boundsInRoot.topLeft
                    pad.performTouchInput {
                        down(0, Offset(width * .82f, height * .18f))
                        down(1, face)
                    }
                    ui.waitForIdle()
                    assertEquals("D-pad", "Pressed", ui.onNodeWithContentDescription("Up").fetchSemanticsNode()
                        .config[androidx.compose.ui.semantics.SemanticsProperties.StateDescription])
                    ui.onAllNodes(hasStateDescription("Pressed")).assertCountEquals(4)
                    capture("held")
                    pad.performTouchInput { up(0); up(1) }
                    ui.onAllNodes(hasStateDescription("Pressed")).assertCountEquals(0)
                    ui.onNodeWithContentDescription("Fast-forward").performTouchInput { click() }
                    ui.waitUntil(10_000) { vm.emulator.speedPercent == vm.options.fastForward }
                    ui.onNodeWithContentDescription("Fast-forward").performTouchInput { click() }
                    ui.waitUntil(10_000) { vm.emulator.speedPercent == vm.options.speedPercent }
                    // A retained window can already have focus on recreation.
                    val oldLcd = vm.display.view
                    scenario.recreate()
                    ui.waitUntil(15_000) {
                        vm.display.view != null && vm.display.view !== oldLcd &&
                            vm.display.view?.hasWindowFocus() == true && !vm.emulator.isPaused()
                    }
                    // A transient focus handoff can be shorter than a single Compose
                    // frame. Let the emulator observe the loss before the UI redraws.
                    scenario.onActivity {
                        it.onWindowFocusChanged(false)
                        Thread.sleep(80)
                        it.onWindowFocusChanged(true)
                    }
                    ui.waitForIdle()
                    scenario.onActivity {
                        assertTrue("Keyboard input should resume after brief focus loss",
                            it.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_TAB)))
                    }
                    ui.waitUntil(10_000) {
                        vm.emulator.speedPercent == vm.options.fastForward &&
                            vm.display.sample.target == vm.options.fastForward && vm.display.sample.measured > 0
                    }
                    scenario.onActivity { it.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_TAB)) }
                    ui.waitUntil(10_000) { vm.emulator.speedPercent == vm.options.speedPercent }
                    instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_ESCAPE)
                    await(hasText("Resume") and isEnabled())
                    instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_ESCAPE)
                    ui.waitUntil(10_000) { vm.page == Destination.Play && !vm.emulator.isPaused() }
                    instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
                    await(hasText("Resume") and isEnabled())
                    ui.waitUntil(30_000) { vm.emulator.isPaused() && !vm.states.busy }
                    capture("pause")
                    scenario.onActivity {
                        it.onBackPressedDispatcher.dispatchOnBackStarted(BackEventCompat(0f, 100f, 0f, BackEventCompat.EDGE_LEFT))
                        it.onBackPressedDispatcher.dispatchOnBackProgressed(BackEventCompat(150f, 100f, .65f, BackEventCompat.EDGE_LEFT))
                    }
                    ui.waitForIdle()
                    assertEquals(Destination.Pause, vm.page)
                    assertTrue(vm.emulator.isPaused())
                    scenario.onActivity { it.onBackPressedDispatcher.dispatchOnBackCancelled() }
                    await(hasText("Resume") and isEnabled())
                    assertTrue(vm.emulator.isPaused())
                    tap("Cheats")
                    tap("Add cheat")
                    ui.onNodeWithTag("cheat-codes").performTextReplacement("01596DD8")
                    await(hasText("Save") and isEnabled())
                    assertTrue(vm.emulator.isPaused())
                    ui.onNodeWithContentDescription("Back").performClick()
                    await(hasText("Add cheat"))
                    ui.onNodeWithContentDescription("Back").performClick()
                    await(hasText("Resume") and isEnabled())
                    assertTrue(vm.cheats.entries.isEmpty())
                    assertTrue(vm.emulator.isPaused())
                    tap("Achievements")
                    await(hasText("RetroAchievements"))
                    ui.onNodeWithText("Sign in").assertIsNotEnabled()
                    capture("achievements")
                    ui.onNodeWithContentDescription("Back").performClick()
                    await(hasText("Resume") and isEnabled())
                    assertTrue(vm.emulator.isPaused())
                    tap("Settings")
                    await(hasText("Audio"))
                    capture("settings")
                    tap("Audio")
                    await(hasText("Fast-forward"))
                    capture("audio")
                    val originalAudio = vm.options.fastForwardAudio
                    for (mode in listOf(FastForwardAudio.Mute, FastForwardAudio.SpeedUp, originalAudio)) {
                        if (mode == vm.options.fastForwardAudio) continue
                        tap("Fast-forward")
                        tap(mode.label)
                        ui.waitUntil(5_000) { vm.options.fastForwardAudio == mode }
                        assertEquals(mode, OptionsRepository(context).load().fastForwardAudio)
                    }
                    ui.onNodeWithContentDescription("Back").performClick()
                    editControls()
                    val original = vm.options.dmgPalette
                    editPalette(scenario)
                    assertEquals(original, vm.options.dmgPalette)
                    tap("System & Boot")
                    await(hasText("Hardware mode"))
                    capture("hardware")
                    ui.onNodeWithContentDescription("Back").performClick()
                    linkGame(scenario, vm)
                    await(hasText("Resume") and isEnabled())
                    printPostcards(scenario, vm)
                    assertTrue(vm.emulator.isPaused())
                    tap("Screenshot")
                    await(hasText("Save image"))
                    capture("capture")
                    ui.onNodeWithContentDescription("Back").performClick()
                    tap("Save states")
                    await(hasTestTag("save-state-11") and isEnabled())
                    ui.onNodeWithTag("save-state-11").performScrollTo().performClick()
                    await(hasTestTag("load-state-11") and isEnabled())
                    capture("slots")
                    tap("Done")
                    tap("Resume")
                    ui.waitUntil(20_000) { !vm.emulator.isPaused() }
                    rotate(vm, UiAutomation.ROTATION_FREEZE_90, !portrait)
                    capture(if (portrait) "wide" else "play")
                    rotate(vm, UiAutomation.ROTATION_FREEZE_0, portrait)
                    openMenu()
                    ui.waitUntil(15_000) { vm.emulator.isPaused() }
                    val originalColors = vm.options.cgbColors
                    try {
                        scenario.onActivity { vm.changeOptions(vm.options.copy(cgbColors = CgbColors.Lcd)) }
                        val expected = checkNotNull(vm.emulator.snapshot(CgbColors.Lcd))
                        assertFalse(expected.sameAs(vm.emulator.snapshot(CgbColors.Unfiltered)))
                        tap("Return to library")
                        // The game name is also visible while the pause menu saves.
                        await(hasContentDescription("Search games"))
                        val saved = BitmapFactory.decodeFile(repo.previewFile(checkNotNull(gameId)).absolutePath)
                        assertTrue("Library thumbnail should match the last displayed colors", expected.sameAs(saved))
                    } finally {
                        scenario.onActivity { vm.changeOptions(vm.options.copy(cgbColors = originalColors)) }
                    }
                    await(hasText("Resume") and isEnabled())
                    ui.onNodeWithText("Cloudrise").assertExists()
                    assertTrue(repo.previewFile(checkNotNull(gameId)).length() > 100)
                    capture("recent")
                    ui.onNodeWithContentDescription("Search games").performClick()
                    ui.onNode(hasSetTextAction()).performTextInput("cloud")
                    ui.onNodeWithContentDescription("Details for Cloudrise").performClick()
                    await(hasText("Game details"))
                    for ((action, favorite) in listOf("Add to favorites" to true, "Remove from favorites" to false)) {
                        ui.onNodeWithContentDescription(action).performClick()
                        val label = if (favorite) "Remove from favorites" else "Add to favorites"
                        await(hasContentDescription(label))
                        assertEquals(favorite, repo.get(checkNotNull(gameId))?.favorite)
                        ui.onNodeWithText("Resume").assertIsEnabled()
                    }
                    ui.onNodeWithContentDescription("Back").performClick()
                    ui.onNode(hasSetTextAction()).assertTextContains("cloud")
                    ui.onNodeWithContentDescription("Close search").performClick()
                    ui.onNodeWithContentDescription("Details for Cloudrise").performClick()
                    await(hasText("Game details"))
                    capture("details")
                    ui.onNodeWithText("Resume").assertExists()
                    tap("Load save state…")
                    await(hasText("Load state for Cloudrise?"))
                    capture("resume")
                    tap("Cancel")
                    assertFalse(vm.emulator.isReady())
                    resumeOnSuperGameBoy(scenario, vm, repo, checkNotNull(gameId))
                } catch (error: Throwable) {
                    val root = automation.rootInActiveWindow
                    println("Player failure on ${vm.page}, focused app=${root?.packageName}, " +
                        "paused=${vm.emulator.isPaused()}, busy=${vm.busy || vm.states.busy}")
                    runCatching { capture("failure") }
                    throw error
                }
            }
        } finally {
            automation.setRotation(UiAutomation.ROTATION_UNFREEZE)
            val only = repo.list().singleOrNull()
            if (only != null && only.demo && (only.id == gameId || gameId == null)) repo.deleteInstance(only.id)
        }
    }
}
