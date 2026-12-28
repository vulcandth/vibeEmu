package com.example.vibeemua

import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.security.DigestInputStream
import java.security.MessageDigest
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream
import org.json.JSONArray
import org.json.JSONObject

// Match the limits in the cartridge, state and printer readers. Apply the
// total to expanded data as well as the document supplied by the picker.
private const val MIB = 1024 * 1024
private const val TOTAL = 1024 * MIB
// The document also carries the manifest, entry headers and deflate overhead.
private const val DOCUMENT = TOTAL + 16 * MIB
private const val COUNT = 16_384
internal const val PROGRESS_NAME_LIMIT = 1024
private const val MANIFEST = "progress.json"
private const val FORMAT = "vibeEmu-progress"
private val cartridge = Regex("[a-f0-9]{64}")
private val state = Regex("""states/[a-f0-9]{64}/(quick|recovery|slot-([1-9]|10))\.vstate""")
private val gamePath = Regex("""games/(0|[1-9][0-9]{0,4})/(.+)""")
private val printPath = Regex("""prints/print-([0-9]{20})\.png""")

internal fun progressLimit(name: String): Int {
    if (name == MANIFEST) return 4 * MIB
    if (printPath.matches(name)) return 2 * MIB
    val item = gamePath.matchEntire(name)?.groupValues?.get(2)
    return when {
        item == "rom.sav" || item == "previous.sav" -> SAVE_LIMIT
        item == "rom.rtc" -> 4096
        item == ART_NAME -> ART_LIMIT
        item == "session/current" -> 128
        item == "session/a.vstate" || item == "session/b.vstate" ||
            (item != null && state.matches(item)) -> 16 * MIB
        else -> error("Unexpected file in the backup.")
    }
}

private fun MessageDigest.hex() = digest().joinToString("") { (it.toInt() and 255).toString(16).padStart(2, '0') }

internal fun File.romKey(): String {
    require(isFile && length() in 1..ROM_LIMIT.toLong()) { "Cannot read a game in the library." }
    val hash = MessageDigest.getInstance("SHA-256")
    inputStream().buffered().use { source ->
        val block = ByteArray(DEFAULT_BUFFER_SIZE)
        var remaining = ROM_LIMIT
        while (true) {
            val count = source.read(block)
            if (count < 0) break
            require(count in 1..remaining)
            remaining -= count
            hash.update(block, 0, count)
        }
    }
    return hash.hex()
}

/** Only known, durable player files. A new preference, temporary file or
 * cartridge in a game directory must never silently join an export. */
private fun GameInstancesRepository.payload(id: String): List<File> = buildList {
    for (file in listOf(savFile(id), backupFile(id), rtcFile(id), boxArt(id))) {
        if (file.exists()) add(file)
    }
    val states = stateDirectory(id)
    if (states.exists()) {
        val entries = checkNotNull(states.listFiles()) { "Cannot read the save slots." }
        for (folder in entries.filter { it.isDirectory && cartridge.matches(it.name) }) {
            val files = checkNotNull(folder.listFiles()) { "Cannot read the save slots." }
            for (file in files) if (state.matches("states/${folder.name}/${file.name}")) add(file)
        }
    }
    val last = lastSession(id)
    if (last.present) {
        val point = last.checkpoint()
        add(point.record)
        add(point.state)
    }
}

private class Contents {
    val checksums = JSONObject()
    private var remaining = TOTAL

    fun copy(path: String, source: InputStream, target: OutputStream) {
        check(checksums.length() < COUNT && !checksums.has(path)) { "Too many files or a duplicate in the backup." }
        val digest = MessageDigest.getInstance("SHA-256")
        val input = DigestInputStream(source, digest)
        val bound = minOf(progressLimit(path), remaining)
        val size = input.copyLimited(target, bound)
        require(size > 0) { "An empty file cannot be restored." }
        remaining -= size
        checksums.put(path, digest.hex())
    }
}

internal fun GameInstancesRepository.writeProgress(files: File, touch: TouchStyle, output: OutputStream) {
    val content = Contents()
    val games = JSONArray()
    val prints = JSONObject()
    ZipOutputStream(output.buffered()).use { zip ->
        fun store(name: String, file: File) {
            zip.putNextEntry(ZipEntry(name))
            file.inputStream().use { content.copy(name, it, zip) }
            zip.closeEntry()
        }
        for (game in list()) {
            require(games.length() < COUNT) { "Too many games in this backup." }
            require(game.nickname.length in 1..PROGRESS_NAME_LIMIT && game.romDisplayName.length in 1..PROGRESS_NAME_LIMIT) {
                "A game name or filename is too long for the backup."
            }
            val prefix = "games/${games.length()}/"
            games.put(JSONObject().apply {
                put("name", game.nickname)
                put("rom", game.romDisplayName)
                put("digest", romFile(game.id).romKey())
                put("favorite", game.favorite)
                put("demo", game.demo)
                put("created", game.createdAtMillis)
                put("played", game.lastPlayedMillis)
                put("exported", game.lastSavExportMillis)
            })
            for (file in payload(game.id)) {
                store(prefix + file.relativeTo(instanceDir(game.id)).invariantSeparatorsPath, file)
            }
        }
        val album = printDirectory(files)
        if (album.exists()) {
            for (file in checkNotNull(album.listFiles()) { "Cannot read the print gallery." }) {
                val name = "prints/${file.name}"
                if (!printPath.matches(name)) continue
                store(name, file)
                prints.put(file.name, File(album, "${file.nameWithoutExtension}.favorite").isFile)
            }
        }
        val metadata = JSONObject().apply {
            put("format", FORMAT)
            put("version", 1)
            put("games", games)
            put("prints", prints)
            put("controls", touch.backup())
            put("files", content.checksums)
        }.toString().toByteArray()
        require(metadata.size <= progressLimit(MANIFEST)) { "Too many games in this backup." }
        zip.putNextEntry(ZipEntry(MANIFEST))
        zip.write(metadata)
        zip.closeEntry()
    }
}

internal data class ArchivedGame(
    val game: GameInstance,
    val digest: String,
    val folder: File,
    val files: List<File> = emptyList(),
    val staleSession: Boolean = false,
) {
    val hasBattery get() = files.any { it.name == "rom.sav" }
    val hasSession get() = files.any { it.name == "current" }
    val slots get() = files.count { it.extension == "vstate" && it.parentFile?.name != "session" }
}

internal data class ArchivedPrint(val file: File, val favorite: Boolean)

internal data class Progress(
    val games: List<ArchivedGame>,
    val prints: List<ArchivedPrint>,
    val touch: TouchStyle,
)

private fun File.manifest(archive: ZipFile): JSONObject {
    val entry = checkNotNull(archive.getEntry(MANIFEST)) { "Choose a vibeEmu progress backup." }
    replaceContents { out -> archive.getInputStream(entry).use { it.copyLimited(out, progressLimit(MANIFEST)) } }
    val json = JSONObject(readText())
    require(json.getString("format") == FORMAT && json.getInt("version") == 1) { "Unsupported backup format." }
    return json
}

private fun JSONObject.archivedGames(folder: File): List<ArchivedGame> {
    val items = getJSONArray("games")
    require(items.length() <= COUNT)
    return List(items.length()) { i ->
        val item = items.getJSONObject(i)
        fun time(key: String) = if (item.isNull(key)) null else item.getLong(key)
        fun title(key: String) = item.getString(key).also { require(it.isNotBlank() && it.length <= PROGRESS_NAME_LIMIT) }
        val game = GameInstance(
            nickname = title("name"), romDisplayName = title("rom"),
            favorite = item.getBoolean("favorite"), demo = item.getBoolean("demo"),
            createdAtMillis = item.getLong("created"), lastPlayedMillis = time("played"),
            lastSavExportMillis = time("exported"),
        )
        val digest = item.getString("digest")
        require(cartridge.matches(digest))
        ArchivedGame(game, digest, File(folder, "games/$i"))
    }
}

/** Read into a new private staging directory. The allowlist applies before
 * constructing any destination, including on Android versions without ZIP
 * path checks. No member of the archive can name a live playthrough. */
internal fun readProgress(folder: File, input: InputStream): Progress {
    val document = File(folder, "backup.zip")
    document.outputStream().use { input.copyLimited(it, DOCUMENT) }
    return ZipFile(document).use { archive ->
        require(archive.size() in 1..COUNT + 1) { "Too many files in the backup." }
        val data = File(folder, MANIFEST).manifest(archive)
        val games = data.archivedGames(folder)
        val payloads = List(games.size) { mutableListOf<File>() }
        val prints = data.getJSONObject("prints")
        val archived = mutableListOf<ArchivedPrint>()
        val names = mutableSetOf<String>()
        val listed = data.getJSONObject("files")
        val content = Contents()
        val printer = NativeBridge()
        for (entry in archive.entries()) {
            val path = entry.name
            require(names.add(path) && !entry.isDirectory) { "Duplicate or invalid backup entry." }
            if (path == MANIFEST) continue
            require(entry.size in 1..progressLimit(path).toLong() && listed.has(path)) { "Invalid backup entry." }
            val file = File(folder, path)
            val parent = checkNotNull(file.parentFile)
            check(parent.isDirectory || parent.mkdirs())
            archive.getInputStream(entry).use { source ->
                file.outputStream().use { content.copy(path, source, it) }
            }
            require(content.checksums.getString(path) == listed.getString(path)) { "The backup is damaged." }
            val print = printPath.matchEntire(path)
            if (print != null) {
                val id = print.groupValues[1].toLong()
                require(id > 0 && printer.printPng(parent.absolutePath, id) != null) { "Invalid print in the backup." }
                archived += ArchivedPrint(file, prints.getBoolean(file.name))
            } else {
                val index = requireNotNull(gamePath.matchEntire(path)).groupValues[1].toInt()
                require(index in games.indices)
                if (file.name == ART_NAME) file.checkBoxArt()
                payloads[index].add(file)
            }
        }
        require(content.checksums.length() == listed.length() && prints.length() == archived.size) {
            "The backup is incomplete."
        }
        val rows = games.mapIndexed { i, game ->
            val dir = File(game.folder, "session")
            val stale = if (dir.exists()) {
                val point = LastSession(game.game.id, dir, File(game.folder, "rom.sav")).checkpoint()
                require(point.state.isFile && dir.list()?.size == 2) { "Incomplete session." }
                !point.matchesBattery
            } else false
            // Keep an obsolete .vstate in the ZIP for manual recovery. Never
            // install it as a resume point over the newer in-game save.
            val files = if (stale) payloads[i].filterNot { it.parentFile == dir } else payloads[i]
            game.copy(files = files, staleSession = stale)
        }
        Progress(rows, archived, data.getJSONObject("controls").backedUpControls())
    }.also { document.delete() }
}
