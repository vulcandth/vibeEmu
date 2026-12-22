package com.example.vibeemua

import android.app.Application
import android.content.Context
import android.content.SharedPreferences
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.*
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** Make the race deterministic. The worker cannot finish connecting before
 * the second choice is made. The paused test game never dials a service. */
class SerialChangesTest {
    @Test fun latestAdapterChoiceControlsNativeSaveAvailability() = runBlocking {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val key = "test-adapter-${System.nanoTime()}"
        val directory = File(context.cacheDir, key).apply { check(mkdirs()) }
        val app = object : Application() {
            override fun getFilesDir() = directory
            override fun getNoBackupFilesDir() = File(directory, "no_backup").apply { mkdirs() }
            override fun getSharedPreferences(name: String, mode: Int): SharedPreferences =
                context.getSharedPreferences(key, Context.MODE_PRIVATE)
        }
        val store = ViewModelStore()
        try {
            val vm = withContext(Dispatchers.Main) {
                ViewModelProvider(store, ViewModelProvider.AndroidViewModelFactory(app))[EmulatorViewModel::class.java]
            }
            val game = File(directory, "test.gb")
            val bytes = ByteArray(32768)
            bytes[0x100] = 0x18
            bytes[0x101] = 0xfe.toByte()
            game.writeBytes(bytes)
            withContext(vm.emuDispatcher) {
                vm.emulator.setPaused(true)
                assertTrue(vm.emulator.loadRomFromFile(game.path, EmulationMode.ForceDmg, emptyMap()))
            }
            fun select(enabled: Boolean, settings: MobileSettings = MobileSettings()) {
                val device = if (enabled) SerialPeripheral.MobileAdapterGb else SerialPeripheral.None
                vm.changeOptions(vm.options.copy(serialPeripheral = device, mobile = settings))
            }
            suspend fun queue(choices: () -> Unit) {
                val resume = CountDownLatch(1)
                vm.emuDispatcher.executor.execute { resume.await(15, TimeUnit.SECONDS) }
                try {
                    withContext(Dispatchers.Main) { choices(); assertTrue(vm.busy) }
                } finally { resume.countDown() }
                withTimeout(15_000) {
                    while (withContext(Dispatchers.Main) { vm.busy }) delay(10)
                }
            }
            suspend fun verify(selected: SerialPeripheral) {
                assertNull(vm.error)
                assertEquals(selected, vm.options.serialPeripheral)
                assertEquals(selected, OptionsRepository(app).load().serialPeripheral)
                val reply = withContext(vm.emuDispatcher) {
                    JSONObject(vm.emulator.stateOperation(File(directory, "states").path, 1))
                }
                assertEquals(reply.toString(), vm.options.attachment == null, reply.getBoolean("ok"))
            }
            queue { select(true); select(false) }
            verify(SerialPeripheral.None)
            queue { select(true, MobileSettings(port = 0)); select(true) }
            verify(SerialPeripheral.MobileAdapterGb)
            queue { vm.changeOptions(vm.options.copy(serialPeripheral = SerialPeripheral.Printer)) }
            verify(SerialPeripheral.Printer)
            queue { vm.reset() }
            verify(SerialPeripheral.Printer)
            queue {
                select(false)
                vm.changeOptions(vm.options.copy(serialPeripheral = SerialPeripheral.Printer))
                select(true)
            }
            verify(SerialPeripheral.MobileAdapterGb)
            queue {
                select(false)
                vm.changeOptions(vm.options.copy(serialPeripheral = SerialPeripheral.Printer))
            }
            verify(SerialPeripheral.Printer)
            queue { select(false); select(true); select(false) }
            verify(SerialPeripheral.None)
        } finally {
            withContext(Dispatchers.Main) { store.clear() }
            context.deleteSharedPreferences(key)
            directory.deleteRecursively()
        }
    }
}
