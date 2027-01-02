package com.example.vibeemua

import androidx.compose.foundation.layout.*
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import com.example.vibeemua.ui.theme.VibeEmuATheme
import kotlinx.coroutines.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import java.io.File

/** No network, player credentials or public achievement sets are used here. */
class AchievementsTest {
    @get:Rule val ui = createComposeRule()

    private fun sample() = InstrumentationRegistry.getInstrumentation().context.assets
        .open("achievements.json").bufferedReader().use { it.readText() }

    @Test fun hardcoreIndicatorsAndLeaderboardsUseTheNativeSchema() {
        val data = org.json.JSONObject(sample())
            .put("hardcore", true)
            .put("presence", "Exploring")
            .put("leaderboards", org.json.JSONArray("""[{"title":"Summit","description":"Climb","value":"25"}]"""))
        data.getJSONArray("achievements").getJSONObject(1).put("challenge", true)
        val progress = AchievementProgress.read(data.toString())
        assertTrue(progress.hardcore)
        assertTrue(progress.items[1].challenge)
        ui.setContent {
            VibeEmuATheme { AchievementScreen(progress, { _, _, _ -> }, {}, {}, {}) }
        }
        ui.onNodeWithText("Example · Hardcore").assertIsDisplayed()
        ui.onNodeWithText("Exploring").assertIsDisplayed()
        ui.onNodeWithText("Leaderboards").performClick()
        ui.onNodeWithText("Summit").assertIsDisplayed()
        ui.onNodeWithText("25").assertIsDisplayed()
        ui.onNode(hasText("Achievements") and hasClickAction()).performClick()
        ui.onNodeWithText("Challenge active · 3/5").performScrollTo().assertIsDisplayed()
        assertEquals(AchievementNotice("", null, true),
            AchievementNotice.read("""{"message":"","unlock":null,"indicator":true}"""))
    }

    @Test fun reviewUsesAnIsolatedPackageAndResumeAlwaysSelectsCasualBeforeLogin() {
        val app = InstrumentationRegistry.getInstrumentation().targetContext
        val review = app.packageName.endsWith(".review")
        val root = File(app.cacheDir, "rules-${System.nanoTime()}").apply { check(mkdir()) }
        val bridge = NativeBridge()
        val handle = bridge.create(0)
        try {
            val rom = File(root, "rom.gb").apply { writeBytes(ByteArray(32768)) }
            fun state(op: Int) = org.json.JSONObject(bridge.stateOperation(handle, root.path, op, 11, "")!!).getBoolean("ok")
            assertTrue(bridge.loadRomFile(handle, rom.path, false))
            assertEquals(review, bridge.hardcore(handle))
            bridge.idleAchievements(handle)
            assertTrue(state(1))
            bridge.signOutAchievements(handle)
            bridge.reset(handle)
            assertEquals(!review, state(2))
            assertTrue(bridge.loadRomFile(handle, rom.path, true))
            assertFalse(bridge.hardcore(handle))
            assertTrue(state(2))
            bridge.reset(handle)
            assertFalse(bridge.hardcore(handle))
        } finally {
            bridge.discard(handle)
            root.deleteRecursively()
        }
    }

    @Test fun credentialsAreTemporaryAndResultsAreSearchable() {
        val state = mutableStateOf(AchievementProgress())
        val sample = AchievementProgress.read(sample())
        assertEquals(AchievementPhase.Playing, sample.phase)
        assertEquals("flight.png", sample.items.first().badge)
        val images = BadgeImages { file ->
            val assets = InstrumentationRegistry.getInstrumentation().context.assets
            val bitmap = assets.open(file).use { android.graphics.BitmapFactory.decodeStream(it) }
            IntArray(2 + bitmap.width * bitmap.height).also {
                it[0] = bitmap.width
                it[1] = bitmap.height
                bitmap.getPixels(it, 2, bitmap.width, 0, 0, bitmap.width, bitmap.height)
            }
        }
        runBlocking { sample.items.forEach { assertNotNull(images.load(it.badge)) } }
        val restoration = StateRestorationTester(ui)
        var submitted = false
        restoration.setContent {
            VibeEmuATheme {
                PlayerSurface {
                    CompositionLocalProvider(LocalBadgeImages provides images) {
                        AchievementScreen(state.value, { name, pass, remember ->
                            assertTrue(remember)
                            assertEquals("local", name)
                            assertEquals("fixture", pass)
                            submitted = true
                            state.value = sample
                        }, { state.value = AchievementProgress() }, {}, {})
                    }
                }
            }
        }
        fun enter() {
            ui.onNode(hasText("Username") and hasSetTextAction()).performTextInput("local")
            ui.onNode(hasText("Password") and hasSetTextAction()).performTextInput("fixture")
            ui.onNodeWithText("Sign in").assertIsEnabled()
            // Text matchers also inspect raw InputText inside the test process.
            // Check the transformed value and actions exposed to the player.
            val field = ui.onNode(SemanticsMatcher.keyIsDefined(SemanticsProperties.Password))
            val data = field.fetchSemanticsNode().config
            val layouts = mutableListOf<TextLayoutResult>()
            field.performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
            assertTrue("Password layout must contain only masked glyphs",
                layouts.any { it.layoutInput.text.text == "•••••••" })
            assertFalse(SemanticsActions.CopyText in data)
            assertFalse(SemanticsActions.CutText in data)
        }
        ui.onNodeWithText("Sign in").assertIsNotEnabled()
        enter()
        ui.onNodeWithText("Remember me").assertIsOff().performScrollTo().performClick().assertIsOn()
        restoration.emulateSavedInstanceStateRestore()
        ui.onNodeWithText("Sign in").assertIsNotEnabled()
        ui.onNodeWithText("Remember me").assertIsOff()
        enter()
        ui.onNodeWithText("Remember me").performScrollTo().performClick()
        ui.onNodeWithText("Sign in").performScrollTo().performClick()
        ui.onNodeWithText("2 of 6 unlocked").assertExists()
        assertTrue(submitted)
        ui.onNodeWithText("10 / 45 pts").assertExists()
        ui.captureGallery("achievement-list")
        fun filter(name: String) = ui.onNode(hasText(name) and hasClickAction()).performClick()
        filter("Unlocked")
        ui.onNodeWithText("Round trip").assertExists()
        ui.onNodeWithText("Postcard collection").assertDoesNotExist()
        filter("Locked")
        ui.onNodeWithText("3/5").assertExists()
        ui.onNodeWithContentDescription("Find an achievement").performClick()
        ui.onNode(hasSetTextAction()).performTextInput("LIGHTHOUSE")
        ui.onNodeWithText("Light keeper").assertExists()
        ui.onNodeWithText("Postcard collection").assertDoesNotExist()
        ui.onNode(hasSetTextAction()).performTextReplacement("missing")
        ui.onNodeWithText("No matching achievements.").assertExists()
        ui.onNodeWithText("Sign out").performClick()
        ui.onNodeWithText("Sign in").assertIsNotEnabled()
    }

    @Test fun nativeRequestsStayWithTheOriginalCartridge() {
        val bridge = NativeBridge()
        val handle = bridge.create(0)
        val rom = ByteArray(0x8000)
        fun progress() = AchievementProgress.read(bridge.achievements(handle))
        val empty = AchievementProgress(hardcore = BuildConfig.APPLICATION_ID.endsWith(".review"))
        try {
            assertTrue(bridge.loadRom(handle, rom))
            assertEquals(empty, progress())
            assertFalse(bridge.resumeAchievements(handle, "malformed".toByteArray()))
            assertNull(bridge.takeAchievementToken(handle))
            assertTrue(bridge.signInAchievements(handle, "", "local-only"))
            assertEquals(AchievementPhase.Failed, progress().phase)
            assertFalse(bridge.achievements(handle)!!.contains("local-only"))
            assertNull(bridge.pollAchievementNotice(handle))
            bridge.reset(handle)
            assertEquals(AchievementPhase.Failed, progress().phase)
            assertTrue(bridge.loadRom(handle, rom))
            assertEquals(empty, progress())
            assertTrue(bridge.signInAchievements(handle, "", ""))
            bridge.signOutAchievements(handle)
            assertEquals(empty, progress())
        } finally {
            bridge.discard(handle)
        }
        assertFalse(bridge.signInAchievements(handle, "", ""))
        assertFalse(bridge.resumeAchievements(handle, byteArrayOf()))
        assertNull(bridge.takeAchievementToken(handle))
        assertNull(bridge.achievements(handle))
        assertNull(bridge.pollAchievementNotice(handle))
        bridge.signOutAchievements(handle)
    }

    @Test fun leavingTheListStopsFullSnapshotsAndKeepsTheSession() = runBlocking {
        val data = sample()
        var lists = 0
        var closed = false
        val port = object : AchievementPort {
            override fun signIn(user: String, password: String) = true
            override fun resume(token: ByteArray) = false
            override fun takeToken(): ByteArray? = null
            override fun signOut() { closed = true }
            override fun progress(): String {
                lists++
                return data
            }
            override fun notice() = """{"message":"Unlocked","unlock":null}"""
        }
        val session = AchievementSession({ port }, Dispatchers.Unconfined, this)
        session.signIn("test", "local")
        yield()
        val notice = CompletableDeferred<String>()
        val observe = launch { session.observe(Destination.Play) { notice.complete(it) } }
        assertEquals("Unlocked", withTimeout(5000) { notice.await() })
        observe.cancelAndJoin()
        assertEquals(1, lists)
        assertEquals(AchievementPhase.Playing, session.progress.phase)
        val visible = launch { session.observe(Destination.Achievements) {} }
        yield()
        visible.cancelAndJoin()
        assertTrue(lists > 1)
        session.signOut()
        assertTrue(closed)
        assertEquals(AchievementProgress(), session.progress)
        assertFalse(session.polling)
    }

    @Test fun unlockUsesOnlyTheHeaderOrFreeSideRail() {
        val wide = mutableStateOf(false)
        val touch = mutableStateOf(true)
        val unlock = mutableStateOf<AchievementUnlock?>(null)
        val buttons = TouchInput()
        var pause = false
        ui.setContent {
            VibeEmuATheme {
                Box(Modifier.size(360.dp, if (wide.value) 192.dp else 418.dp)) {
                    PlayerLayout("Test", FrameSize(256, 224), buttons, TouchStyle(), touch.value, true,
                        { pause = true }, false, {}, 100, unlock = unlock.value) { Box(it) }
                }
            }
        }
        for (landscape in listOf(false, true)) for (controls in listOf(true, false)) {
            ui.runOnIdle { wide.value = landscape; touch.value = controls; unlock.value = null }
            val tag = if (!controls) "controller-game" else if (landscape) "landscape-game" else "portrait-game"
            fun bounds(id: String) = ui.onNodeWithTag(id).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            val game = bounds(tag)
            ui.runOnIdle { unlock.value = AchievementUnlock("A long title that must fit", 10, "") }
            val banner = bounds("achievement-unlock")
            assertEquals(game, bounds(tag))
            assertFalse(banner.overlaps(game))
            if (controls) for (group in listOf("touch-dpad", "touch-actions", "touch-start-select")) {
                assertFalse("overlap with $group", banner.overlaps(bounds(group)))
            }
            for (action in listOf("Menu", "Fast-forward")) {
                val rect = ui.onNodeWithContentDescription(action).fetchSemanticsNode().boundsInRoot
                assertFalse("overlap with $action", banner.overlaps(rect))
            }
            ui.runOnIdle { pause = false }
            ui.onNodeWithContentDescription("Menu").performClick()
            ui.runOnIdle { assertTrue(pause) }
        }
    }

    @Test fun unlocksDismissInOrderAndDetachClearsPendingBanners() = runBlocking {
        val data = sample()
        val queue = ArrayDeque(listOf("First", "Second"))
        var idleCalls = 0
        val port = object : AchievementPort {
            override fun idle() { idleCalls++ }
            override fun signIn(user: String, password: String) = true
            override fun resume(token: ByteArray) = false
            override fun takeToken(): ByteArray? = null
            override fun signOut() {}
            override fun progress() = data
            override fun notice(): String? {
                val title = queue.removeFirstOrNull() ?: return null
                return """{"message":"Unlocked","unlock":{"title":"$title","points":5,"badge":"0502.png"}}"""
            }
        }
        val session = AchievementSession({ port }, Dispatchers.Unconfined, this)
        session.signIn("test", "local")
        // Pause before the next poll, then again while a banner is visible.
        fun pausing() = launch { session.observe(Destination.Pause) { fail(it) } }
        val paused = pausing()
        withTimeout(2500) { while (idleCalls == 0) delay(50) }
        paused.cancelAndJoin()
        assertNull(session.unlock)
        assertEquals(2, queue.size)
        fun playing() = launch { session.observe(Destination.Play) { fail("Unlock also reached the snackbar") } }
        val first = playing()
        withTimeout(2500) { while (session.unlock == null) delay(50) }
        val expected = AchievementUnlock("First", 5, "0502.png")
        assertEquals(expected, session.unlock)
        delay(400)
        first.cancelAndJoin()
        val secondPause = pausing()
        val prior = idleCalls
        delay(4100)
        secondPause.cancelAndJoin()
        assertTrue(idleCalls >= prior + 2)
        assertEquals(expected, session.unlock)
        assertEquals(1, queue.size)
        val poll = playing()
        delay(300)
        assertEquals(expected, session.unlock)
        withTimeout(5500) { while (session.unlock?.title != "Second") delay(50) }
        session.detach()
        assertNull(session.unlock)
        poll.cancelAndJoin()
    }

    @Test fun badgesKeepLockedAndEarnedArtSeparateAndCacheFailedRequests() = runBlocking {
        var calls = 0
        val cache = BadgeImages { name ->
            calls++
            if (name == "bad") null else intArrayOf(1, 1, -1)
        }
        val locked = cache.load("00123_lock.png")
        assertNotNull(locked)
        assertSame(locked, cache.load("00123_lock.png"))
        assertNotSame(locked, cache.load("00123.png"))
        assertNull(cache.load("bad"))
        assertNull(cache.load("bad"))
        assertNull(cache.load(""))
        assertEquals(3, calls)
        assertNull(NativeBridge().achievementBadge("../test.png"))
        assertNull(AchievementNotice.read("not-json"))
    }

    @Test fun deviceStorageIsEncryptedAndBoundToTheInstallation() {
        val app = InstrumentationRegistry.getInstrumentation().targetContext
        val directory = File(app.noBackupFilesDir, "test-retroachievements").also { it.mkdirs() }
        val store = DeviceAchievementStore(directory, "vibeEmu.Tests.AchievementStore")
        val record = File(directory, "retroachievements.bin")
        val token = "fixture\u0000dummy-login-token".toByteArray()
        try {
            store.clear()
            assertFalse(store.exists())
            store.save(token)
            assertTrue(store.exists())
            val first = record.readBytes()
            assertFalse(first.decodeToString().contains("dummy-login-token"))
            assertArrayEquals(token, store.load())
            store.save(token)
            val second = record.readBytes()
            assertFalse(first.contentEquals(second))
            assertArrayEquals(token, store.load())
            // A corrupted local record must not reach the native client.
            second[second.lastIndex] = (second.last().toInt() xor 1).toByte()
            record.writeBytes(second)
            assertTrue(runCatching { store.load() }.isFailure)
            store.clear()
            assertFalse(store.exists())
            record.writeBytes(first)
            assertTrue(runCatching { store.load() }.isFailure)
        } finally {
            store.clear()
            directory.delete()
        }
    }

    private class Storage : AchievementStore {
        var record: ByteArray? = null
        var writes = 0
        var reads = 0
        var clears = 0
        var locked = false
        override fun exists() = record != null
        override fun clear() { clears++; record = null }
        override fun save(token: ByteArray) {
            check(!locked)
            writes++
            record = token.copyOf()
        }
        override fun load(): ByteArray {
            check(!locked)
            reads++
            return checkNotNull(record).copyOf()
        }
    }

    private class Cartridge(private val sample: String) : AchievementPort {
        var phase = "Unknown"
        var resumes = 0
        var passwords = 0
        var secret = "local-token"
        override fun signOut() {}
        override fun signIn(user: String, password: String): Boolean { passwords++; return true }
        override fun resume(token: ByteArray): Boolean {
            resumes++
            return token.contentEquals("user\u0000local-token".toByteArray())
        }
        override fun takeToken(): ByteArray? =
            if (phase == "Unknown") "user\u0000$secret".toByteArray() else null
        override fun notice(): String? = null
        override fun progress() = org.json.JSONObject(sample).put("phase", phase).toString()
    }

    @Test fun optionalStorageSurvivesGamesAndExpiresOnlyOnRejection() = runBlocking {
        val game = Cartridge(sample())
        val store = Storage()
        fun open() = AchievementSession({ game }, Dispatchers.Unconfined, this, store, Dispatchers.Unconfined)
        val first = open()
        first.opened()
        assertFalse(first.hasAccount)
        first.signIn("local", "fixture")
        first.observe(Destination.Play) {}
        assertTrue(first.hasAccount)
        first.opened()
        first.observe(Destination.Play) {}
        assertEquals(1, game.passwords)
        assertEquals(1, game.resumes)
        assertEquals(0, store.writes + store.reads + store.clears)
        first.signOut()
        assertFalse(first.hasAccount)
        first.signIn("local", "fixture", true)
        first.observe(Destination.Play) {}
        first.close()
        assertTrue(store.exists())
        assertEquals(1, store.writes)
        val second = open()
        assertTrue(second.hasAccount)
        assertEquals(0, store.reads)
        game.phase = "Failed"
        second.opened()
        second.observe(Destination.Play) {}
        assertEquals(1, store.reads)
        assertTrue(store.exists())
        assertEquals(AchievementPhase.Account, second.progress.phase)
        game.phase = "Unknown"
        second.retry()
        second.observe(Destination.Play) {}
        assertEquals(1, store.writes)
        game.phase = "Expired"
        second.opened()
        second.observe(Destination.Play) {}
        assertFalse(store.exists())
        assertFalse(second.hasAccount)
        assertTrue(second.progress.login)
        assertEquals(1, store.clears)
    }

    @Test fun lockedStoreFallsBackToMemoryAndSignOutPreventsResume() = runBlocking {
        val game = Cartridge(sample())
        val store = Storage().apply { locked = true }
        val session = AchievementSession({ game }, Dispatchers.Unconfined, this, store, Dispatchers.Unconfined)
        session.signIn("local", "fixture", true)
        session.observe(Destination.Play) {}
        assertTrue(session.hasAccount)
        assertNotNull(session.warning)
        assertFalse(store.exists())
        session.opened()
        session.observe(Destination.Play) {}
        assertEquals(1, game.resumes)
        session.detach()
        assertEquals(AchievementPhase.Account, session.progress.phase)
        session.signOut()
        session.opened()
        assertEquals(1, game.resumes)
        assertFalse(session.hasAccount)
        assertFalse(session.polling)
    }
}
