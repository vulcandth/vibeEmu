package com.example.vibeemua

import androidx.test.platform.app.InstrumentationRegistry
import java.net.InetAddress
import java.net.ServerSocket
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** Two independent native handles on the same test device, using loopback. */
class LinkSessionTest {
    @Test fun startsAreExplicitAndPausedPartnersResumeIndependently() {
        val bridge = NativeBridge()
        val rom = ByteArray(0x8000).apply {
            // Start an internal transfer and wait in a stable loop.
            byteArrayOf(0x3e, 0x81.toByte(), 0xe0.toByte(), 0x02, 0x18, 0xfe.toByte())
                .copyInto(this, 0x100)
        }
        val a = bridge.create(0)
        val b = bridge.create(0)
        val root = InstrumentationRegistry.getInstrumentation().targetContext.cacheDir.resolve("link-state-tests")
        fun status(id: Long, paused: Boolean = false) = checkNotNull(bridge.pollLink(id, paused))
        fun await(id: Long, paused: Boolean = false, ready: (LinkStatus) -> Boolean): LinkStatus {
            val until = android.os.SystemClock.elapsedRealtime() + 10_000
            while (true) {
                val state = status(id, paused)
                if (ready(state)) return state
                check(android.os.SystemClock.elapsedRealtime() < until) { "Expected a link transition, got $state" }
                Thread.sleep(10)
            }
        }
        try {
            assertNotEquals(0L, a)
            assertNotEquals(0L, b)
            for (id in listOf(a, b)) {
                assertFalse(bridge.startLink(id, true, "", 5000))
                assertTrue(bridge.loadRom(id, rom))
                assertEquals(LinkStatus(), status(id))
            }
            for (port in listOf(-1, 0, 65536, 65537)) assertFalse(bridge.startLink(a, true, "", port))
            assertFalse(bridge.startLink(a, false, " ", 5000))
            val port = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")).use { it.localPort }
            assertTrue(bridge.startLink(a, true, "", port))
            assertFalse(bridge.startLink(a, true, "", port))
            await(a) { it.listeningPort == port }
            assertFalse(JSONObject(bridge.stateOperation(a, root.path, 1, 11, "")!!).getBoolean("ok"))
            assertTrue(bridge.startLink(b, false, "127.0.0.1", port))
            await(b, paused = true) { it.connected }
            await(a) { it.peerPaused }
            assertFalse(status(b, true).peerPaused)
            status(a, true)
            await(b) { it.peerPaused }
            // Hold the outgoing byte while the network is suspended. An
            // already scheduled frame can finish, then both paths report
            // no progress and keep the last image available for redraw.
            assertTrue(bridge.advanceFrame(a))
            assertFalse(bridge.advanceFrame(a))
            val pixels = IntArray(FrameSize.MAX_PIXELS) { 42 }
            assertEquals(0, bridge.runFrame(a, pixels))
            assertTrue(pixels.all { it == 42 })
            assertEquals(FrameSize(160, 144), FrameSize.fromPacked(bridge.copyFrame(a, pixels)))
            await(a, true) { it.connected && !it.peerPaused }
            status(a)
            await(b) { it.connected && !it.peerPaused }
            assertTrue(bridge.saveRam(b))
            assertFalse(bridge.enableMobileAdapter(a, root.path, MobileSettings().json()))
            assertFalse(JSONObject(bridge.stateOperation(b, root.path, 1, 11, "")!!).getBoolean("ok"))
            bridge.disconnectLink(b)
            assertEquals(LinkStatus(), status(b))
            await(a) { !it.active }
            assertTrue(JSONObject(bridge.stateOperation(a, root.path, 0, 11, "")!!).getBoolean("ok"))
            assertTrue(bridge.startLink(a, false, "127.0.0.1", port))
            bridge.reset(a)
            assertEquals(LinkStatus(), status(a))
        } finally {
            bridge.discard(a)
            bridge.discard(b)
        }
        assertNull(bridge.pollLink(a, false))
    }

    /** Opt in with scripts/check_link_cable.py --android emulator-5554.
     * Connect only to the emulator's host-loopback alias. Verify the actual
     * battery save without exposing memory inspection in the Android app. */
    @Test fun pairedDesktopCartridge() {
        val args = InstrumentationRegistry.getArguments()
        org.junit.Assume.assumeTrue("Requires the RGBDS desktop probe", args.containsKey("linkRom"))
        val port = checkNotNull(args.getString("linkPort")?.toIntOrNull()).also { require(it in 1..65535) }
        val expected = checkNotNull(args.getString("linkExpected"))
        val image = android.util.Base64.decode(args.getString("linkRom"), android.util.Base64.URL_SAFE)
        require(image.size in 0x200..0x8000)
        val root = InstrumentationRegistry.getInstrumentation().targetContext.cacheDir
        val rom = java.io.File.createTempFile("link-", ".gb", root)
        val battery = root.resolve(rom.nameWithoutExtension + ".sav")
        val native = NativeBridge()
        val handle = native.create(EmulationMode.Auto.nativeId)
        try {
            rom.writeBytes(image.copyOf(0x8000))
            assertTrue(native.loadRomFile(handle, rom.path, restoring = false))
            val room = args.getString("linkRoom") == "yes"
            assertTrue(native.startLink(handle, false, "10.0.2.2", port, room))
            val end = android.os.SystemClock.elapsedRealtime() + 12_000
            var frames = 0
            while (android.os.SystemClock.elapsedRealtime() < end) {
                val state = checkNotNull(native.pollLink(handle, false))
                if (!state.active) break
                if (state.connected && !state.peerPaused) {
                    assertEquals(room, state.room)
                    if (native.advanceFrame(handle)) ++frames
                }
                Thread.sleep(if (state.connected) 15L else 5L)
            }
            assertTrue("No connected frames", frames > 0)
            assertTrue(native.saveRam(handle))
            assertTrue("No cartridge result after $frames frames", battery.isFile)
            val result = battery.readBytes().take(9).joinToString("") { "%02x".format(it.toInt() and 255) }
            InstrumentationRegistry.getInstrumentation().sendStatus(0, android.os.Bundle().apply {
                putString("linkResult", result)
            })
            assertEquals(expected, result)
        } finally {
            native.discard(handle)
            battery.delete()
            rom.delete()
        }
    }

    @Test fun aBusyAddressReportsAnErrorAndCanBeReleased() {
        val native = NativeBridge()
        val handle = native.create(0)
        try {
            assertTrue(native.loadRom(handle, ByteArray(32768)))
            ServerSocket(0, 1, InetAddress.getByName("0.0.0.0")).use { socket ->
                assertTrue(native.startLink(handle, true, "", socket.localPort))
                val until = android.os.SystemClock.elapsedRealtime() + 10_000
                while (true) {
                    val status = checkNotNull(native.pollLink(handle, false))
                    if (!status.active) {
                        assertTrue(status.problem, status.problem.contains(socket.localPort.toString()))
                        break
                    }
                    check(android.os.SystemClock.elapsedRealtime() < until)
                    Thread.sleep(10)
                }
                native.disconnectLink(handle)
                assertEquals(LinkStatus(), native.pollLink(handle, false))
            }
        } finally { native.discard(handle) }
    }
}
