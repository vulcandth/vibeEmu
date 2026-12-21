package com.example.vibeemua

import android.util.AtomicFile
import java.io.File
import java.security.MessageDigest
import java.util.Properties

/** A single consistent read for the player and System & Boot page. */
internal data class MachineProfile(
    val options: AppOptions,
    val pending: Boolean = false,
    val files: Map<BootRomMode, File> = emptyMap(),
    val unreadable: Boolean = false,
)

/** Machine changes are durable drafts. Existing boot files and battery saves stay in place. */
class MachineSettingsStore(private val directory: File) {
    private val committed = AtomicFile(File(directory, "machine-settings.properties"))
    private val draft = AtomicFile(File(directory, "machine-settings-pending.properties"))

    private fun read(file: AtomicFile): Properties? = try {
        file.openRead().use { stream ->
            Properties().apply {
                load(stream)
                require(getProperty("version") == "1") { "Unsupported machine settings version" }
            }
        }
    } catch (error: java.io.FileNotFoundException) {
        if (file.baseFile.exists()) throw error
        null
    }

    private fun write(file: AtomicFile, properties: Properties) {
        val stream = file.startWrite()
        try {
            properties.store(stream, "vibeEmu machine settings")
            file.finishWrite(stream)
        } catch (error: Exception) {
            file.failWrite(stream)
            throw error
        }
    }

    private fun properties(options: AppOptions) = Properties().apply {
        setProperty("version", "1")
        setProperty("model", options.emulationMode.nativeId.toString())
        setProperty("builtInBoot", options.builtInBoot.toString())
        setProperty("enabled", options.enabledBootRoms.sortedBy { it.nativeId }.joinToString(",") { it.nativeId.toString() })
    }

    private fun selected(options: AppOptions) = read(draft) ?: read(committed) ?: properties(options)

    private fun apply(properties: Properties?, options: AppOptions): AppOptions {
        if (properties == null) return options
        val model = EmulationMode.entries.firstOrNull { it.nativeId.toString() == properties.getProperty("model") }
            ?: error("Invalid hardware model in machine settings")
        val enabled = properties.getProperty("enabled", "").split(",").filter { it.isNotEmpty() }.map { id ->
            BootRomMode.entries.firstOrNull { it.nativeId.toString() == id } ?: error("Invalid boot ROM slot")
        }.toSet()
        val builtIn = properties.getProperty("builtInBoot", "false").toBooleanStrict()
        return options.copy(emulationMode = model, enabledBootRoms = enabled, builtInBoot = builtIn)
    }

    private fun profile(base: AppOptions, data: Properties?, pending: Boolean): MachineProfile {
        val options = apply(data, base)
        val files = BootRomMode.entries.mapNotNull { mode ->
            resolve(data, mode)?.let { mode to it }
        }.toMap()
        return MachineProfile(options, pending, files)
    }

    internal fun profile(options: AppOptions): MachineProfile {
        val changes = read(draft)
        return profile(options, changes ?: read(committed), changes != null)
    }

    fun load(options: AppOptions): AppOptions = profile(options).options
    fun hasPendingChanges(): Boolean = read(draft) != null

    private fun preserveCommitted(options: AppOptions) {
        if (read(committed) == null) write(committed, properties(options))
    }

    fun stage(before: AppOptions, after: AppOptions): Boolean {
        if (before.emulationMode == after.emulationMode &&
            before.enabledBootRoms == after.enabledBootRoms && before.builtInBoot == after.builtInBoot
        ) return false
        preserveCommitted(before)
        val next = selected(before)
        next.putAll(properties(after))
        write(draft, next)
        return true
    }

    /** Immutable, content-addressed imports let Discard recover even a replaced boot image. */
    fun stageBoot(options: AppOptions, mode: BootRomMode, bytes: ByteArray?): AppOptions {
        require(bytes == null || mode.acceptsSize(bytes.size)) { "Invalid ${mode.label} boot ROM size" }
        preserveCommitted(options)
        val next = selected(options)
        val name = if (bytes == null) "cleared" else {
            val hash = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
            val name = "boot-$hash.bin"
            val blob = AtomicFile(File(directory, name))
            val stream = blob.startWrite()
            try { stream.write(bytes); blob.finishWrite(stream) }
            catch (error: Exception) { blob.failWrite(stream); throw error }
            name
        }
        next.setProperty("boot.${mode.nativeId}", name)
        val updated = options.copy(enabledBootRoms = if (bytes == null) options.enabledBootRoms - mode else options.enabledBootRoms + mode)
        next.putAll(properties(updated))
        write(draft, next)
        return updated
    }

    fun bootFile(options: AppOptions, mode: BootRomMode): File? = resolve(selected(options), mode)

    private fun resolve(data: Properties?, mode: BootRomMode): File? {
        val name = data?.getProperty("boot.${mode.nativeId}") ?: mode.fileName
        if (name == "cleared") return null
        require(name == mode.fileName || Regex("boot-[0-9a-f]{64}\\.bin").matches(name)) { "Invalid boot ROM reference" }
        return File(directory, name).takeIf { it.isFile }
    }

    fun readBootRoms(options: AppOptions): Map<BootRomMode, ByteArray> = options.enabledBootRoms.associateWith { mode ->
        val bytes = bootFile(options, mode)?.readBytes() ?: error("${mode.label} boot ROM is missing")
        require(mode.acceptsSize(bytes.size)) { "Invalid ${mode.label} boot ROM size" }
        bytes
    }

    fun discard(options: AppOptions): AppOptions {
        val restored = profile(options, read(committed), false).options
        draft.delete()
        return restored
    }

    /** Called only on explicit confirmation. Keep unreadable settings and every
     * boot blob, including ones in a newer format. Prefer the last usable profile. */
    internal fun recover(options: AppOptions): MachineProfile {
        val defaults = options.copy(emulationMode = EmulationMode.Auto, enabledBootRoms = emptySet())
        val previous = try { profile(defaults, read(committed), false) }
        catch (_: IllegalArgumentException) { null }
        catch (_: IllegalStateException) { null }
        fun preserve(file: AtomicFile) {
            val source = file.baseFile
            if (!source.isFile) return
            val copy = File.createTempFile("unreadable-", ".properties", directory)
            copy.replaceContents { output -> file.openRead().use { it.copyTo(output) } }
        }
        preserve(draft)
        if (previous == null) {
            preserve(committed)
            write(committed, properties(defaults))
        }
        draft.delete()
        return profile(defaults)
    }

    /** Called only after a replacement machine has successfully loaded. */
    fun commit() {
        read(draft)?.let { write(committed, it) }
        draft.delete()
    }
}
