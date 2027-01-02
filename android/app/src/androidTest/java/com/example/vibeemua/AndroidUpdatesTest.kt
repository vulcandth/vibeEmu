package com.example.vibeemua

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import com.example.vibeemua.ui.theme.VibeEmuATheme
import kotlinx.coroutines.*
import org.junit.*
import org.junit.Assert.*
import java.io.IOException

class AndroidUpdatesTest {
    @get:Rule val ui = createComposeRule()
    private val app = InstrumentationRegistry.getInstrumentation().targetContext
    private val file = "test-updates-" + System.nanoTime()
    private val prefs: SharedPreferences = app.getSharedPreferences(file, Context.MODE_PRIVATE)
    private val installed = AppVersion.parse("0.0.1-preview.4")!!
    private fun release(
        tag: String, preview: Boolean = true, draft: Boolean = false,
        name: String = if (preview) "vibeEmu-android-preview.apk" else "vibeEmu-android.apk",
        size: Int = 1, state: String = "uploaded",
    ) = """{"tag_name":"$tag","prerelease":$preview,"draft":$draft,"html_url":"https://example.invalid",
        "assets":[{"name":"$name","size":$size,"state":"$state"}]}"""
    private fun feed(vararg tags: String) = tags.joinToString(",", "[", "]") { release("app-v$it") }

    @After fun cleanUp() { app.deleteSharedPreferences(file) }

    @Test fun releaseFilterRejectsUnrelatedAndUnpublishedPackages() {
        val releases = listOf(
            release("app-v0.0.1-preview.9"), release("core-v2.0.0"),
            release("app-v0.0.1-preview.10"), release("app-v0.0.0", false),
            release("app-v1.0.0", false, draft = true),
            release("app-v0.0.1-preview.18", name = "vibeEmu.app.zip"),
            release("app-v0.2.0", name = "unofficial.apk"),
            release("app-v0.0.1-preview.20", state = "starter"),
            release("app-v0.0.1-preview.13", size = 0),
            release("app-v1.0.0+build"), release("app-v0.9.0-preview.7/../../evil"),
            release("app-v2147483648.0.0"), release("app-v01.0.0"), release("app-v0.0.1-preview.0"),
        ).joinToString(",", "[", "]")
        val latest = androidRelease(releases, true)!!
        assertEquals("0.0.1-preview.10", latest.name)
        assertEquals("https://github.com/vulcandth/vibeEmu/releases/tag/app-v0.0.1-preview.10", latest.url)
        assertEquals("0.0.0", androidRelease(releases, false)?.name)
        assertTrue(latest < AppVersion.parse("0.0.1")!!)
        assertTrue(AppVersion.parse("0.10.0")!! > AppVersion.parse("0.9.10")!!)
        assertNull(androidRelease(feed("0.0.2-preview.1"), false))
        assertNull(androidRelease("[]", true))
    }

    @Test fun previewOffersTheFirstStableApkAndStableIgnoresFuturePreviews() = runBlocking {
        val version = "1.0.0"
        val candidate = AppVersion.parse("0.0.1-preview.6")!!
        val stable = AppVersion.parse(version)!!
        val older = release("app-v0.0.1-preview.5")
        val published = release("app-v$version", preview = false)
        var response = "[$older," + release("app-v$version", preview = false, name = "vibeEmu.app.zip") + "]"
        val preview = AndroidUpdates(prefs, candidate) { response }
        preview.enable(true)
        preview.check(manual = true)
        assertNull(preview.newer)
        response = "[$older,$published]"
        preview.check(manual = true)
        assertEquals(stable, preview.notice)
        assertEquals("https://github.com/vulcandth/vibeEmu/releases/tag/app-v$version", preview.newer?.url)
        response = "[" + release("app-v1.1.0-preview.1") + ",$published]"
        val installedStable = AndroidUpdates(prefs, stable) { response }
        installedStable.check(manual = true)
        assertEquals(stable, installedStable.latest)
        assertNull(installedStable.notice)
    }

    @Test fun stablePatchSurvivesRestartAndSkipsMissingAndWithdrawnPackages() = runBlocking {
        val stable = AppVersion.parse("1.0.0")!!
        val patch = AppVersion.parse("1.0.1")!!
        val newerPreview = release("app-v1.2.0-preview.1")
        val desktopOnly = release("app-v1.1.0", false, name = "vibeEmu.dmg")
        val published = release("app-v1.0.1", false)
        var response = "[$newerPreview,$desktopOnly,$published]"
        fun player(version: AppVersion = stable) = AndroidUpdates(prefs, version) { response }
        val first = player()
        first.enable(true)
        first.check()
        assertEquals(patch, first.notice)
        assertEquals("https://github.com/vulcandth/vibeEmu/releases/tag/app-v1.0.1", player().notice?.url)
        assertNull(player(patch).notice)
        first.dismiss(patch)
        assertNull(player().notice)
        val retry = player()
        retry.check(manual = true)
        assertEquals(patch, retry.newer)
        response = "[$newerPreview,$desktopOnly]"
        retry.check(manual = true)
        assertNull(retry.newer)
        assertNull(player().latest)
        response = "[" + release("app-v1.0.2", false) + "]"
        retry.check(manual = true)
        assertEquals("1.0.2", retry.notice?.name)
    }

    @Test fun newAndUpgradedLibrariesMakeNoRequestWithoutAnExplicitChoice() = runBlocking {
        var calls = 0
        fun player() = AndroidUpdates(prefs, installed, { 200_000_000L }) {
            calls++
            feed("0.0.1-preview.6")
        }
        val fresh = player()
        assertFalse(fresh.daily)
        fresh.check()
        assertTrue(prefs.all.isEmpty())
        // A previous version checked automatically but the player never
        // touched the switch. That history must not enable future requests.
        prefs.edit().putLong("last_attempt", 1L).putString("latest_preview", "0.0.1-preview.5").apply()
        val before = prefs.all
        val upgraded = player()
        upgraded.check()
        assertFalse(upgraded.daily)
        assertNull(upgraded.notice)
        assertEquals(before, prefs.all)
        assertEquals(0, calls)
        upgraded.check(manual = true)
        assertEquals(1, calls)
        assertEquals("0.0.1-preview.6", upgraded.newer?.name)
        assertFalse(prefs.contains("daily"))
        assertFalse(player().daily)
    }

    @Test fun dailyChecksSurviveRecreationAndOnlySkipOneVersion() = runBlocking {
        var calls = 0
        var time = 1234L
        var body = feed("0.0.1-preview.5")
        fun player() = AndroidUpdates(prefs, installed, { time }) { calls++; body }
        val first = player()
        first.enable(true)
        assertTrue(player().daily)
        first.check()
        val latest = first.notice!!
        first.dismiss(latest)
        val next = player()
        assertNull(next.notice)
        assertEquals(latest, next.newer)
        body = feed("0.0.1-preview.6")
        time += 86_399_999
        next.check()
        assertEquals(1, calls)
        time++
        next.check()
        assertEquals(2, calls)
        assertEquals("0.0.1-preview.6", next.notice?.name)
        next.enable(false)
        time += 86_400_000
        val manual = player()
        assertFalse(manual.daily)
        manual.check()
        assertNull(manual.notice)
        assertEquals(2, calls)
        manual.check(manual = true)
        assertEquals(3, calls)
        assertEquals("0.0.1-preview.6", manual.newer?.name)
        assertNull(manual.notice)
        val separate = AndroidUpdates(prefs, null) { body }
        separate.check(manual = true)
        assertNull(separate.newer)
        assertNull(separate.notice)
    }

    @Test fun failuresCanBeRetriedAndOverlappingChecksShareOneRequest() = runBlocking {
        val gate = CompletableDeferred<Unit>()
        var calls = 0
        val check = AndroidUpdates(prefs, installed) {
            if (++calls == 1) throw IOException()
            gate.await()
            feed("0.0.1-preview.4")
        }
        check.enable(true)
        check.check()
        assertNotNull(check.failure)
        check.check()
        assertEquals(1, calls)
        val retry = launch(start = CoroutineStart.UNDISPATCHED) { check.check(manual = true) }
        check.check(manual = true)
        assertTrue(check.checking)
        gate.complete(Unit)
        retry.join()
        assertEquals(2, calls)
        assertFalse(check.checking)
        assertNull(check.failure)
        assertNull(check.newer)
    }

    @Test fun manualButtonWorksWithDailyOffAndUsesTheOfficialReleasePage() {
        val updates = AndroidUpdates(prefs, AppVersion.parse("1.0.0")!!) {
            "[" + release("app-v1.0.1", preview = false) + "]"
        }
        var visited = ""
        ui.setContent { VibeEmuATheme(true) { UpdatePanel(updates) { visited = it } } }
        val daily = ui.onNodeWithText("Check daily")
        daily.assertIsOff()
        ui.onNodeWithText("Contact GitHub when the library opens").assertIsDisplayed()
        ui.onNodeWithText("Privacy policy").performClick()
        assertEquals("https://vulcandth.github.io/vibeEmu/privacy/", visited)
        daily.assertIsOff()
        assertNull(updates.latest)
        ui.onNodeWithText("Check for updates").performClick()
        ui.waitUntil(5_000) { updates.latest != null }
        daily.assertIsOff()
        ui.onNodeWithText("View release").performClick()
        assertEquals("https://github.com/vulcandth/vibeEmu/releases/tag/app-v1.0.1", visited)
        assertNull(updates.notice)
        daily.performClick().assertIsOn()
        daily.performClick().assertIsOff()
    }
}
