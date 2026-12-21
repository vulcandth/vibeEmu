package com.example.vibeemua

/** One report section. Keep the original grant, attribution, URLs and package versions together. */
internal data class Notice(val title: String, val packages: List<String>, val body: String) {
    val summary = packages.take(3).joinToString().let {
        if (packages.size <= 3) it else "$it and ${packages.size - 3} more"
    }

    fun matches(query: String) = query.trim().split(Regex("\\s+")).all { word ->
        title.contains(word, true) || packages.any { it.contains(word, true) }
    }
}

internal fun noticeIndex(report: String): List<Notice> = buildList {
    val packageLink = Regex("""^- \[([^]]+)]\(https?://""")
    val header = Regex("""^#{2,3} (.+)""")
    val packages = mutableListOf<String>()
    var title = "Third-party licenses"
    val body = StringBuilder()
    var code = false
    fun finish() {
        if (body.isNotBlank()) add(Notice(title, packages.toList(), body.toString().trim('\n')))
        packages.clear()
        body.clear()
    }
    for (line in report.lineSequence()) {
        if (line.startsWith("```")) {
            code = !code
            continue
        }
        if (!code) {
            val heading = header.matchEntire(line)
            if (heading != null) {
                finish()
                title = heading.groupValues[1]
                continue
            }
            // Skip only generated navigation. Fenced legal texts stay verbatim.
            if (line.startsWith("# ") || line.startsWith("<!--") || line.startsWith("<a id=") ||
                line.startsWith("[SameBoy](#") || line.startsWith("- [") && "](#" in line) continue
            packageLink.find(line)?.let { packages.add(it.groupValues[1]) }
        }
        body.appendLine(line)
    }
    finish()
}
