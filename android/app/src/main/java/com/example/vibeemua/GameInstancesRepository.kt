package com.example.vibeemua

import android.content.Context
import android.net.Uri
import org.json.JSONObject
import java.io.File
import java.io.InputStream

/** Blocking storage operations. Call on the library or emulation dispatcher. */
class GameInstancesRepository(
    private val context: Context,
    private val rootDir: File = File(context.filesDir, "instances"),
) {
    private val index = LibraryIndex(rootDir)

    fun list(): List<GameInstance> = synchronized(lock) { index.read().sortedByDescending { it.createdAtMillis } }
    fun get(id: String) = list().firstOrNull { it.id == id }

    private fun change(id: String, update: (GameInstance) -> GameInstance) = synchronized(lock) {
        val games = index.read().toMutableList()
        val position = games.indexOfFirst { it.id == id }
        check(position >= 0) { "This game is no longer in your library." }
        games[position] = update(games[position])
        index.write(games)
        games[position]
    }

    fun toggleFavorite(id: String) = change(id) { it.copy(favorite = !it.favorite) }
    fun markPlayed(id: String) = change(id) { it.copy(lastPlayedMillis = System.currentTimeMillis()) }
    fun rename(id: String, nickname: String) = change(id) {
        require(nickname.isNotBlank()) { "Choose a name for this game." }
        it.copy(nickname = nickname.trim())
    }

    fun instanceDir(id: String): File {
        require(LibraryIndex.validId(id)) { "Invalid game identifier." }
        return File(rootDir, id)
    }

    fun romFile(id: String) = File(instanceDir(id), "rom.gb")
    fun savFile(id: String) = File(instanceDir(id), "rom.sav")
    fun rtcFile(id: String) = File(instanceDir(id), "rom.rtc")
    fun backupFile(id: String) = File(instanceDir(id), "previous.sav")
    fun previewFile(id: String) = File(instanceDir(id), "preview.png")
    internal fun boxArt(id: String) = File(instanceDir(id), ART_NAME)

    internal fun setBoxArt(id: String, uri: Uri?) {
        val picture = uri?.let { context.readBoxArt(it) }
        synchronized(lock) {
            checkNotNull(get(id)) { "This game is no longer in your library." }
            val file = boxArt(id)
            if (picture != null) file.saveBoxArt(picture)
            else check(!file.exists() || file.delete()) { "Could not remove the box art." }
        }
    }

    internal fun lastSession(id: String) = LastSession(id, File(instanceDir(id), "session"), savFile(id))
    internal fun stateDirectory(id: String) = File(instanceDir(id), "states")
    fun ensureRoot() = check(rootDir.isDirectory || rootDir.mkdirs()) { "Could not open library storage." }

    private fun inspect(rom: File, save: File? = null): CartridgeFeatures {
        require(rom.length() in 1..ROM_LIMIT.toLong()) { "Choose a readable Game Boy ROM up to 32 MiB." }
        if (save != null) require(save.length() in 1..SAVE_LIMIT.toLong()) { "Invalid battery save size." }
        val reply = NativeBridge().inspectCartridge(rom.absolutePath, save?.absolutePath.orEmpty())
            ?: error("Could not inspect this cartridge.")
        val data = JSONObject(reply)
        if (data.has("error")) error(data.getString("error"))
        return LibraryIndex.features(data)
    }

    fun features(game: GameInstance) = game.features ?: inspect(romFile(game.id))

    private fun add(game: GameInstance, open: () -> InputStream): GameInstance = synchronized(lock) {
        val games = index.read()
        ensureRoot()
        val directory = instanceDir(game.id)
        check(directory.mkdir()) { "Could not create game storage." }
        try {
            val file = romFile(game.id)
            file.replaceContents { output -> open().use { it.copyLimited(output, ROM_LIMIT) } }
            val stored = game.copy(features = inspect(file))
            index.write(games + stored)
            stored
        } catch (error: Exception) {
            directory.deleteRecursively()
            throw error
        }
    }

    fun createFromRomUri(uri: Uri, romDisplayName: String, nickname: String): GameInstance {
        val game = GameInstance(nickname = nickname.trim().ifEmpty { romDisplayName }, romDisplayName = romDisplayName)
        return add(game) { context.openDocument(uri) }
    }

    /** Read the provider once. Compare complete files so a different build of
     * a game can never inherit a save just because its name or header matches. */
    internal fun prepareOpen(request: ViewRom.Read): ViewRom.Choose {
        val uri = context.grantedRom(request.uri)
        val name = context.romDisplayName(uri, request.type)
        val file = File.createTempFile("incoming-", ".gb", context.cacheDir)
        try {
            file.outputStream().use { output -> context.openDocument(uri).use { it.copyLimited(output, ROM_LIMIT) } }
            val matches = synchronized(lock) {
                index.read().filter { sameContents(file, romFile(it.id)) }
                    .sortedByDescending { it.lastPlayedMillis }
            }
            if (matches.isEmpty()) inspect(file)
            // The file can be unlinked immediately. An open descriptor keeps
            // the validated bytes available until Add or Cancel, even on rotation.
            return ViewRom.Choose(name, matches, if (matches.isEmpty()) file.inputStream() else null)
        } finally {
            file.delete()
        }
    }

    internal fun addPrepared(rom: ViewRom.Choose, nickname: String): GameInstance {
        check(rom.matches.isEmpty() && rom.source != null)
        return add(GameInstance(nickname = nickname.trim().ifBlank { rom.name }, romDisplayName = rom.name)) {
            rom.source
        }
    }

    // Existing copies can have save states bound to the old ROM. Never replace
    // one in place when an update ships a new game, even if the title matches.
    internal fun isCurrentDemo(game: GameInstance): Boolean {
        if (!game.demo) return false
        val rom = romFile(game.id)
        if (!rom.isFile) return false
        val bundled = context.openDemo().use { it.readBytes() }
        return rom.length() == bundled.size.toLong() && rom.readBytes().contentEquals(bundled)
    }

    fun demo(): GameInstance = synchronized(lock) {
        val copies = list().filter { it.demo }
        copies.firstOrNull(::isCurrentDemo) ?: add(
            GameInstance(
                nickname = if (copies.isEmpty()) "Cloudrise" else "Cloudrise · Air Mail",
                romDisplayName = DEMO_ROM, demo = true,
            ),
        ) { context.openDemo() }
    }

    /** Keep the previous ROM until both the validated replacement and the index are durable. */
    fun replaceRomFromUri(id: String, uri: Uri, romDisplayName: String) = synchronized(lock) {
        checkNotNull(get(id)) { "This game is no longer in your library." }
        val rom = romFile(id)
        val previous = File(instanceDir(id), "previous.gb")
        val save = savFile(id).takeIf { it.exists() }
        lateinit var features: CartridgeFeatures
        lastSession(id).replacing {
            rom.replaceContents(validate = { staged ->
                features = inspect(staged, save)
                previous.restoreFrom(rom, ROM_LIMIT)
            }) { output -> context.openDocument(uri).use { it.copyLimited(output, ROM_LIMIT) } }
            try {
                change(id) { it.copy(romDisplayName = romDisplayName, demo = false, features = features) }
            } catch (error: Exception) {
                android.system.Os.rename(previous.absolutePath, rom.absolutePath)
                throw error
            }
        }
        // Manual slots are already keyed by ROM content. Keep them available
        // if the player later switches back to that exact version.
        previous.delete()
        previewFile(id).delete()
        Unit
    }

    fun importSavFromUri(id: String, uri: Uri): Boolean = synchronized(lock) {
        checkNotNull(get(id)) { "This game is no longer in your library." }
        val current = savFile(id)
        lastSession(id).replacing {
            current.replaceContents(validate = { staged ->
                val rom = romFile(id)
                val features = inspect(rom, staged)
                if (current.exists()) {
                    staged.completePartialSave(current, features.ramBytes) { inspect(rom, it) }
                    backupFile(id).restoreFrom(current, SAVE_LIMIT)
                }
            }) { output -> context.openDocument(uri).use { it.copyLimited(output, SAVE_LIMIT) } }
        }
        previewFile(id).delete()
        true
    }

    fun restoreBackup(id: String) = synchronized(lock) {
        checkNotNull(get(id)) { "This game is no longer in your library." }
        val source = backupFile(id)
        inspect(romFile(id), source)
        lastSession(id).replacing { savFile(id).restoreFrom(source, SAVE_LIMIT) }
        previewFile(id).delete()
        Unit
    }

    fun exportSavToUri(id: String, uri: Uri) = synchronized(lock) {
        val save = savFile(id)
        check(save.isFile) { "Save in the game first." }
        save.inputStream().use { input ->
            context.contentResolver.openOutputStream(uri, "wt")?.use { output -> input.copyTo(output) }
                ?: error("Could not write to the selected destination.")
        }
        change(id) { it.copy(lastSavExportMillis = System.currentTimeMillis()) }
    }

    /** Create separate playthroughs. Nothing is visible in the library until
     * the complete batch has been validated and the new index is durable. */
    internal fun restore(request: ProgressRestore, chosen: Set<String>, prints: Boolean) = synchronized(lock) {
        val before = index.read()
        val rows = request.available.filter { it.game.id in chosen }
        require(rows.size == chosen.size) { "Choose the matching ROM first." }
        val names = before.mapTo(mutableSetOf()) { it.nickname.lowercase() }
        val created = mutableListOf<File>()
        ensureRoot()
        try {
            val games = rows.map { row ->
                val game = row.game
                check(names.add(game.nickname.lowercase())) { "The library changed. Open the backup again." }
                val directory = instanceDir(game.id)
                check(directory.mkdir()) { "Cannot create a new playthrough." }
                created.add(directory)
                request.populate(row, directory)
                val rom = romFile(game.id)
                val save = savFile(game.id).takeIf(File::exists)
                game.copy(features = inspect(rom, save))
            }
            if (prints) request.addPrints(context.filesDir, created)
            if (games.isNotEmpty()) index.write(before + games)
        } catch (failure: Exception) {
            // Every path here was exclusively created by this attempt.
            created.asReversed().forEach { it.deleteRecursively() }
            throw failure
        }
    }

    fun deleteInstance(id: String) = synchronized(lock) {
        val games = index.read()
        check(games.any { it.id == id }) { "This game is no longer in your library." }
        val directory = instanceDir(id)
        index.write(games.filterNot { it.id == id })
        if (!directory.deleteRecursively()) {
            index.write(games)
            error("Could not remove all files for this game.")
        }
    }

    private companion object {
        // ViewModel and save session use separate repository objects.
        val lock = Any()
    }
}
