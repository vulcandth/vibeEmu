package com.example.vibeemua

import android.content.Context
import java.io.Closeable
import java.io.File
import java.io.InputStream
import java.util.UUID

/** Own the staging directory until the user confirms or cancels the preview.
 * All game IDs are freshly generated, even when a library already matches. */
@ConsistentCopyVisibility
internal data class ProgressRestore private constructor(
    private val stage: File,
    val progress: Progress,
    private val sources: Map<String, File>,
) : Closeable {
    override fun close() { stage.deleteRecursively() }

    fun ready(item: ArchivedGame) = sources.containsKey(item.digest)
    val available get() = progress.games.filter(::ready)

    fun attach(digest: String, input: InputStream): ProgressRestore {
        require(progress.games.any { it.digest == digest } && digest !in sources)
        val file = File(stage, "$digest.gb")
        file.replaceContents(validate = {
            require(it.romKey() == digest) { "The ROM differs from the backup. Choose the same revision and patch." }
        }) { input.copyLimited(it, ROM_LIMIT) }
        return copy(sources = sources + (digest to file))
    }

    fun populate(row: ArchivedGame, destination: File) {
        val rom = File(destination, "rom.gb")
        rom.restoreFrom(sources.getValue(row.digest), ROM_LIMIT)
        require(rom.romKey() == row.digest) { "The selected ROM changed. Open the backup again." }
        if (row.folder.exists()) {
            // Archive paths were checked on input. Check again before copying
            // and require all expected files, even if Android reclaimed cache.
            for (file in row.files) {
                val part = file.relativeTo(row.folder).invariantSeparatorsPath
                val to = File(destination, part)
                val parent = checkNotNull(to.parentFile)
                check(parent.isDirectory || parent.mkdirs())
                to.restoreFrom(file, progressLimit("games/0/$part"))
            }
        } else check(row.files.isEmpty()) { "Open the backup again." }
    }

    fun addPrints(files: File, created: MutableList<File>) {
        val album = printDirectory(files)
        check(album.isDirectory || album.mkdirs()) { "Cannot open the print gallery." }
        for (print in progress.prints) {
            var id = print.file.nameWithoutExtension.removePrefix("print-").toLong()
            while (true) {
                val name = "print-" + id.toString().padStart(20, '0')
                val image = File(album, "$name.png")
                val star = File(album, "$name.favorite")
                if (image.isFile && sameContents(print.file, image) && (!print.favorite || star.isFile)) break
                if (!star.exists() && image.createNewFile()) {
                    created.add(image)
                    image.restoreFrom(print.file, progressLimit("prints/${print.file.name}"))
                    if (print.favorite) {
                        check(star.createNewFile()) { "Could not favorite a restored print." }
                        created.add(star)
                    }
                    break
                }
                check(id < Long.MAX_VALUE) { "No room in the print gallery." }
                id++
            }
        }
    }

    companion object {
        private val process = UUID.randomUUID().toString()

        // A killed process cannot close its preview. Reap only abandoned
        // scratch directories under our own cache, never a library directory.
        @Synchronized private fun stage(context: Context): File {
            val cache = File(context.cacheDir, "progress-imports")
            val current = File(cache, process)
            if (!current.isDirectory) {
                check(current.mkdirs()) { "Cannot prepare the backup." }
                cache.listFiles()?.filter { it != current }?.forEach { it.deleteRecursively() }
            }
            return File(current, UUID.randomUUID().toString()).also {
                check(it.mkdir()) { "Cannot prepare the backup." }
            }
        }

        fun prepare(context: Context, repository: GameInstancesRepository, input: InputStream): ProgressRestore {
            val stage = stage(context)
            try {
                val data = readProgress(stage, input)
                val originals = repository.list()
                val names = originals.mapTo(mutableSetOf()) { it.nickname.lowercase() }
                val nextCopy = mutableMapOf<String, Int>()
                val rows = data.games.map { row ->
                    val base = row.game.nickname
                    val key = base.lowercase()
                    var name = base
                    var count = nextCopy[key] ?: 1
                    while (!names.add(name.lowercase())) {
                        // Reserve room for the suffix so a restored library can
                        // be backed up again. Keep supplementary characters intact.
                        val suffix = if (count == 1) " (restored)" else " (restored $count)"
                        val prefix = base.take(PROGRESS_NAME_LIMIT - suffix.length)
                        name = prefix.dropLastWhile { it.isHighSurrogate() }.trimEnd() + suffix
                        count++
                    }
                    nextCopy[key] = count
                    row.copy(game = row.game.copy(nickname = name))
                }
                val wanted = rows.mapTo(mutableSetOf()) { it.digest }
                val matching = mutableMapOf<String, File>()
                for (game in originals) {
                    if (wanted.isEmpty()) break
                    val file = repository.romFile(game.id)
                    if (!file.isFile) continue
                    val digest = file.romKey()
                    if (wanted.remove(digest)) matching[digest] = file
                }
                if (wanted.isNotEmpty()) {
                    val demo = File(stage, "demo.gb")
                    demo.outputStream().use { out -> context.openDemo().use { it.copyLimited(out, ROM_LIMIT) } }
                    val key = demo.romKey()
                    if (key in wanted) matching[key] = demo
                }
                return ProgressRestore(stage, data.copy(games = rows), matching)
            } catch (error: Exception) {
                stage.deleteRecursively()
                throw error
            }
        }
    }
}
