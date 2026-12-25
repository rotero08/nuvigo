package com.nuvio.tv.nuvigo

/**
 * The texts of styled subtitles (ASS). libass draws them as pictures, so Nuvio knows no text for them. Its reader of
 * MKV files hands every line over to [add] on the way to libass.
 */
internal object StudyLines {
    private class Line(val start: Long, val end: Long, val text: String)

    private const val MOST = 6000
    private val tracks = HashMap<String, LinkedHashMap<String, Line>>()

    /** `data` is what a line of the file has after its times: Layer or ReadOrder, Style, Name, margins, Effect, Text. */
    @JvmStatic
    fun add(track: String?, start: Long, duration: Long, data: ByteArray) {
        runCatching {
            val text = plain(data.decodeToString().trimEnd('\u0000', '\r', '\n')) ?: return
            synchronized(tracks) {
                val lines = tracks.getOrPut(track.orEmpty()) { LinkedHashMap() }
                lines["$start $text"] = Line(start, start + duration, text)
                if (lines.size > MOST) lines.remove(lines.keys.first())
            }
        }
    }

    /** What a person reads of it, or null for drawings and empty lines. */
    fun plain(line: String): String? {
        val fields = line.split(',', limit = 9)
        if (fields.size < 9) return null
        val raw = fields[8]
        if (Regex("""\{[^}]*\\p[1-9]""").containsMatchIn(raw)) return null
        return raw.replace(Regex("""\{[^}]*\}"""), "")
            .replace("\\N", "\n").replace("\\n", "\n").replace("\\h", " ")
            .lines().joinToString("\n") { it.trim() }.trim().ifEmpty { null }
    }

    /** The lines at this time, the lowest last. `track` is the player's name for it, which may have a number before it. */
    fun at(track: String?, ms: Long): String {
        val now = synchronized(tracks) {
            val lines = tracks[track.orEmpty()] ?: tracks.entries.firstOrNull { track?.endsWith(":${it.key}") == true }?.value
            lines?.values?.filter { ms >= it.start && ms < it.end }.orEmpty()
        }
        return now.sortedBy { it.start }.map { it.text }.distinct().joinToString("\n")
    }

    fun clear() = synchronized(tracks) { tracks.clear() }
}
