package com.example.vibeemua

import androidx.activity.compose.LocalActivity
import android.content.res.Configuration
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.window.DialogWindowProvider
import androidx.compose.ui.platform.*
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.example.vibeemua.ui.theme.Shell
import com.example.vibeemua.ui.theme.VibeEmuATheme
import kotlinx.coroutines.*

private class PlayerNotice(val page: Destination, val message: String)

// Play and Pause are each other's Back destination. Keep Pause on top
// regardless of whether it was opened with a swipe or a button.
private fun Destination.depth() = when (this) {
    Destination.Library -> 0
    Destination.Play -> 1
    Destination.Pause -> 2
    Destination.Notices, Destination.Licenses -> 4
    else -> 3
}

private fun Destination.backPage(inGame: Boolean): Destination? = when (this) {
    Destination.Library -> null
    Destination.Play -> Destination.Pause
    Destination.Pause -> Destination.Play
    Destination.Notices, Destination.Licenses -> Destination.About
    else -> if (inGame) Destination.Pause else Destination.Library
}

@Composable
internal fun PlayerApp(
    vm: EmulatorViewModel,
    library: LibraryModel,
    foregroundSession: Int?,
    controllers: List<String>,
    pads: List<Int>,
    rumblePad: Int?,
    keyboard: Int,
    boostKey: Boolean,
    menuRequest: Int,
    enableGameplay: (Boolean) -> Unit,
) {
    val options = vm.options
    val states = vm.states
    val page = vm.page
    val game = vm.game
    var restart by rememberSaveable(game?.id) { mutableStateOf(false) }
    val playing = page == Destination.Play && game != null
    val ready = !restart && !vm.busy && !states.busy && states.prepared == null && states.document == null && vm.closeGame == null
    val localActive = playing && foregroundSession != null && ready && vm.error == null && states.error == null &&
        library.incoming == null && library.play == null
    val link = vm.link
    val active = localActive && !link.status.peerPaused
    SideEffect { link.localPaused = !localActive }
    // Keep each notification on its originating screen. The transition after
    // a quick save can change page and post a notice in a single frame.
    var notice by remember { mutableStateOf<PlayerNotice?>(null) }
    val snackbar = remember(page) { SnackbarHostState() }
    fun notify(message: String) { notice = PlayerNotice(vm.page, message) }
    // Only the foreground library may initiate an automatic check. A
    // development build needs no network access for routine UI tests.
    val updates = vm.updates
    if (!BuildConfig.DEBUG && page == Destination.Library && foregroundSession != null && ready && updates.daily) {
        LaunchedEffect(updates) { updates.check() }
    }
    val achievements = vm.achievements
    if (game != null && foregroundSession != null && achievements.polling) {
        LaunchedEffect(game.id, foregroundSession, page, achievements.connection) {
            achievements.observe(page) { message ->
                if (page == Destination.Play || page == Destination.Pause) notify(message)
            }
        }
    }
    LaunchedEffect(achievements.warning) {
        if (page != Destination.Achievements) achievements.warning?.let(::notify)
    }
    LaunchedEffect(achievements.progress.phase) {
        if (page == Destination.Play && achievements.progress.phase in
            listOf(AchievementPhase.Expired, AchievementPhase.Account, AchievementPhase.Failed)) {
            notify(achievements.progress.message)
        }
    }
    var printRevision by remember { mutableLongStateOf(0) }
    if (game != null && options.serialPeripheral == SerialPeripheral.Printer && foregroundSession != null) {
        LaunchedEffect(game.id, foregroundSession) {
            while (isActive) {
                delay(400)
                val error = withContext(vm.emuDispatcher) { vm.emulator.pollPrinter() } ?: continue
                if (error.isEmpty()) {
                    printRevision++
                    if (vm.page == Destination.Play) notify("Print saved")
                } else vm.error = "Could not save print. $error"
            }
        }
    }
    LaunchedEffect(link.notice) {
        link.notice?.let {
            if (vm.page == Destination.Play || vm.page == Destination.Pause) notify(it)
            link.notice = null
        }
    }
    LaunchedEffect(page, notice) {
        val current = notice ?: return@LaunchedEffect
        if (current.page == page) snackbar.showSnackbar(current.message, duration = SnackbarDuration.Short)
        if (notice === current) notice = null
    }
    fun parent() { vm.page = if (game == null) Destination.Library else Destination.Pause }
    fun pause() { if (ready) vm.page = Destination.Pause }
    fun resume() {
        if (ready) {
            states.clearMessage()
            vm.page = Destination.Play
        }
    }

    val touch = remember(foregroundSession) { TouchInput() }
    val tv = LocalConfiguration.current.uiMode and Configuration.UI_MODE_TYPE_MASK == Configuration.UI_MODE_TYPE_TELEVISION
    val controls = options.showTouch && !tv &&
        !(options.hideTouchWithController && controllers.any { it != "No controller" })
    val boost = playing && (vm.boost || boostKey)
    val targetSpeed = options.playbackSpeed(boost, touch.slow, states.hardcore)
    Playback(vm, active, touch, pads, rumblePad, keyboard, targetSpeed, enableGameplay)

    var handled by remember { mutableIntStateOf(0) }
    LaunchedEffect(menuRequest) {
        if (menuRequest == handled) return@LaunchedEffect
        handled = menuRequest
        if (states.confirmation == null) when (vm.page) {
            Destination.Play -> pause()
            Destination.Pause -> resume()
            else -> Unit
        }
    }
    LaunchedEffect(states.launched) { states.launched?.let(vm::started) }
    if (ready && states.launched == null && library.play != null) {
        LaunchedEffect(library.play) {
            val selected = library.play ?: return@LaunchedEffect
            library.play = null
            if (selected.id == vm.game?.id) vm.page = Destination.Play else vm.open(selected)
        }
    }
    LaunchedEffect(states.instanceId) {
        if (states.instanceId == null && vm.game != null) vm.closed()
    }

    var loads by rememberSaveable { mutableIntStateOf(0) }
    var saves by rememberSaveable { mutableIntStateOf(0) }
    LaunchedEffect(states.completedLoad, states.completedQuickSave) {
        if (states.completedLoad != loads || states.completedQuickSave != saves) {
            loads = states.completedLoad
            saves = states.completedQuickSave
            vm.page = Destination.Play
            notify(states.message)
            states.clearMessage()
        }
    }

    val dark = playing || when (options.theme) {
        ThemeChoice.System -> isSystemInDarkTheme()
        ThemeChoice.Dark -> true
        ThemeChoice.Light -> false
    }
    VibeEmuATheme(darkTheme = dark) {
        val badges = remember(achievements.connection) {
            if (achievements.connection == null) null else BadgeImages()
        }
        CompositionLocalProvider(LocalBadgeImages provides badges) {
            PlayerSurface(playing && options.immersive, if (playing) Shell else MaterialTheme.colorScheme.background) {
                ScreenTransition(page, { it.backPage(game != null) }, depth = Destination::depth, onBack = {
                    when (vm.page) {
                        Destination.Play -> pause()
                        Destination.Pause -> resume()
                        else -> Unit // Each menu handles its own Back action.
                    }
                }) { shown ->
                    when (shown) {
                        Destination.Library -> LibraryScreen(library, vm::open, options.saveSession,
                            vm::showSettings, { vm.page = Destination.About }, ::notify,
                            updates = updates,
                            touch = options.touch,
                            applyTouch = { vm.changeOptions(vm.options.copy(touch = it)) },
                            achievements = if (achievements.hasAccount) ({ vm.page = Destination.Achievements }) else null
                        ) { vm.page = Destination.Prints }
                        Destination.Play -> if (game != null) {
                            PlayerLayout(game.nickname, vm.display.dimensions, touch, options.touch, controls, active,
                                ::pause, boost, { vm.boost = it },
                                if (options.showSpeed || boost || touch.slow) vm.display.sample.forTarget(targetSpeed) else null,
                                unlock = achievements.unlock,
                                indicator = achievements.indicator,
                                hardcore = states.hardcore,
                                soundEnabled = options.soundEnabled,
                                quickSave = vm.canQuickSave, quickLoad = vm.canQuickLoad, onShortcut = { key ->
                                    if (active && vm.page == Destination.Play) when (key) {
                                        Control.Mute -> vm.toggleSound()
                                        Control.Restart -> restart = true
                                        Control.Screenshot -> vm.page = Destination.Screenshot
                                        else -> vm.requestQuick(key)
                                    }
                                }) {
                                if (link.status.peerPaused) {
                                    Box(it, contentAlignment = Alignment.Center) {
                                        Lcd(vm.display, options, Modifier.fillMaxSize())
                                        Button(::pause, Modifier.padding(8.dp).heightIn(min = 48.dp),
                                            enabled = ready, shape = itemShape) { Text("${link.status.pausedLabel} · Menu") }
                                    }
                                } else Lcd(vm.display, options, it)
                            }
                        }
                        Destination.Pause -> if (game != null) PauseScreen(vm, game, ::resume) { restart = true }
                        Destination.States -> SaveStatesScreen(states, game?.nickname ?: "game") { vm.page = Destination.Pause }
                        Destination.Cheats -> CheatScreen(vm.cheats, game?.nickname.orEmpty(), ::parent)
                        Destination.Screenshot -> CaptureScreen(vm, ::parent, ::notify)
                        Destination.Achievements -> AchievementScreen(
                            achievements.progress, achievements::signIn, {
                                achievements.signOut()
                                if (game == null) parent()
                            }, ::parent, ::notify,
                            retry = if (game == null) null else achievements::retry,
                            warning = achievements.warning, hasAccount = achievements.hasAccount, hardcore = states.hardcore)
                        Destination.Prints -> PrintGallery(vm, printRevision, ::parent, ::notify)
                        Destination.Settings -> {
                            OptionsScreen(options, vm::changeOptions, ::parent, controllers, game != null && ready,
                                onReload = { game?.let { vm.open(it, GameStart.Boot) } }, mobilePhoneNumber = vm.emulator::mobilePhoneNumber,
                                link = LinkControls(link.status, game != null, ready, vm::startLink, vm::disconnectLink),
                                pendingMachineChanges = vm.machine.pending,
                                onDiscardMachineChanges = vm::discardSettings,
                                playerFrame = if (game != null) vm.display.dimensions else null,
                                hardcore = states.hardcore,
                                bootRomFiles = vm.machine.files,
                                onImportBootRom = vm::importBoot)
                        }
                        Destination.About -> AboutMenuScreen(::parent, ::notify, { vm.page = Destination.Licenses },
                            { vm.page = Destination.Notices }, vm.emulator::troubleshooting, updates)
                        Destination.Licenses -> LicensesScreen { vm.page = Destination.About }
                        Destination.Notices -> NoticesScreen { vm.page = Destination.About }
                    }
                }
                // The standard Surface consumes touches across the entire
                // banner. These messages have no actions, so let taps through.
                SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter)) { item ->
                    Text(item.visuals.message, Modifier.padding(12.dp).widthIn(max = 440.dp)
                        .background(MaterialTheme.colorScheme.inverseSurface, itemShape)
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                        color = MaterialTheme.colorScheme.inverseOnSurface, style = MaterialTheme.typography.bodyMedium)
                }
            }
        }
        if (ready && states.launched == null && states.confirmation == null && vm.error == null &&
            states.error == null && !vm.showRecovery && library.pending == null && library.play == null) {
            OpenRomDialog(library, vm)
        }
        if (restart && game != null) Prompt("Restart ${game.nickname}?", "Unsaved progress will be lost." +
            if (link.status.active) " Restarting disconnects the cable." else "",
            "Restart", { restart = false }, destructive = true) { restart = false; vm.reset() }
        vm.closeGame?.let { choice ->
            Prompt(if (choice.next == null) "Close game?" else "Switch games?",
                "${choice.reason} Any unsaved progress will be lost.",
                if (choice.next == null) "Close game" else "Switch games",
                { vm.closeGame = null }, destructive = true) { vm.confirmClose(choice) }
        }
        if (states.prepared != null && !states.busy) LaunchChoice(states)
        else if (states.preparing || states.prepared != null) {
            AlertDialog(onDismissRequest = {}, confirmButton = {},
                title = { Text("Opening game") }, text = { LinearProgressIndicator(Modifier.fillMaxWidth()) })
        } else states.error?.let { message -> ErrorDialog("Unable to open game", message) { states.error = null } }
        if (vm.showRecovery) Prompt(
            "Recover startup settings?",
            "The hardware settings could not be read. Keep a backup and restore the last working settings, " +
                "or use automatic hardware if those are unreadable too. Your games, saves and boot files stay in place.",
            "Recover", { vm.showRecovery = false }, onConfirm = vm::recoverSettings,
        )
        vm.error?.let { message -> ErrorDialog("vibeEmu", message) { vm.error = null } }
    }
}

/** Keep system bars and safe areas identical in the player, its full-screen editors and gallery. */
@Composable
internal fun PlayerSurface(
    immersive: Boolean = false,
    background: Color = MaterialTheme.colorScheme.background,
    content: @Composable BoxScope.() -> Unit,
) {
    PlayerBars(immersive, background)
    val insets = if (immersive) WindowInsets.displayCutout else WindowInsets.safeDrawing
    Surface(Modifier.fillMaxSize(), color = background) {
        Box(Modifier.fillMaxSize().windowInsetsPadding(insets), contentAlignment = Alignment.TopCenter, content = content)
    }
}

@Composable
private fun PlayerBars(immersive: Boolean, background: Color) {
    val view = LocalView.current
    // Full-screen editors have their own window and may use a different
    // background from the underlying activity (for example, Test layout).
    val window = (view.parent as? DialogWindowProvider)?.window ?: LocalActivity.current?.window ?: return
    val light = background.luminance() > .5f
    DisposableEffect(window, immersive, light) {
        val controller = WindowCompat.getInsetsController(window, view)
        controller.isAppearanceLightStatusBars = light
        controller.isAppearanceLightNavigationBars = light
        val bars = WindowInsetsCompat.Type.systemBars()
        if (immersive) {
            controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            controller.hide(bars)
        } else controller.show(bars)
        onDispose { if (immersive) controller.show(bars) }
    }
}

@Composable
private fun Playback(
    vm: EmulatorViewModel,
    active: Boolean,
    touch: TouchInput,
    pads: List<Int>,
    rumblePad: Int?,
    keyboard: Int,
    targetSpeed: Int,
    enableGameplay: (Boolean) -> Unit,
) {
    val emulator = vm.emulator
    val options = vm.options
    SideEffect { emulator.speedPercent = targetSpeed }
    // The touch session changes even if focus returns before the next frame.
    // Restart just the player effects. A movable group keyed by nullable
    // window focus can change the saveable keys of the screens that follow.
    DisposableEffect(active, touch) {
        emulator.setPaused(!active)
        enableGameplay(active)
        if (!active) {
            touch.release()
            vm.releaseButtons()
        }
        onDispose {
            emulator.setPaused(true)
            enableGameplay(false)
        }
    }
    if (!active) return
    emulator.tilt?.let { ListenForTilt(it) }
    if (options.cartridgeRumble) PlayRumble(vm.display.rumble, rumblePad, touch)
    val buttons = remember(touch) { FrameButtons() }
    val input = touch.mask or keyboard
    val turboA = touch.turboA
    val turboB = touch.turboB
    LaunchedEffect(touch, input, turboA, turboB, pads, emulator.isSgbHost) {
        withContext(vm.emuDispatcher) {
            val sgb = emulator.isSgbHost
            val first = if (sgb) pads[0] else pads.fold(0, Int::or)
            buttons.set(input or first, turboA, turboB)
            emulator.updateInput(buttons.mask xor 0xff)
            for (player in 1..3) {
                emulator.updateInput(if (sgb) playableMask(pads[player]) xor 0xff else 0xff, player)
            }
        }
    }
    val room = vm.link.status.room
    LaunchedEffect(vm, touch, room) { withContext(vm.emuDispatcher) { vm.display.play(emulator, room, buttons) } }
    LaunchedEffect(vm, touch) {
        while (isActive) {
            delay(30_000)
            vm.flush(preview = false)
        }
    }
    LaunchedEffect(vm, touch, options.soundEnabled) {
        if (options.soundEnabled) {
            try { AudioPlayer(emulator).play() }
            catch (cancel: CancellationException) { throw cancel }
            catch (_: Exception) {
                vm.changeOptions(vm.options.copy(soundEnabled = false))
                vm.error = "Couldn't start audio. Playback is muted. You can try again in Audio settings."
            }
        } else withContext(Dispatchers.Default) {
            val scratch = ShortArray(4096)
            while (isActive) {
                emulator.drainAudio(scratch)
                delay(15)
            }
        }
    }
}
