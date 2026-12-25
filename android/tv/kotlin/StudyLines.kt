package com.nuvio.tv.nuvigo

/**
 * The texts of the subtitles, by track. Nuvio's reader of MKV files goes through all tracks along with the video and
 * hands every line over: to [add] those of styled subtitles (ASS), for which Nuvio knows no text as libass draws them as
 * pictures, and to [plain] the others. So a second subtitle costs no request. [put] takes a whole file of an addon.
 */
internal object StudyLines {
    private class Line(val start: Long, val end: Long, val text: String)

    /** The styled file of an addon that a phone shows. */
    const val STYLED = "styled"
    private const val MOST = 6000
    private val tracks = HashMap<String, LinkedHashMap<String, Line>>()

    /** A track that begins. What was there under this name belongs to another video. */
    @JvmStatic
    fun open(track: String?) = synchronized(tracks) {
        tracks[track.orEmpty()] = LinkedHashMap()
    }

    /** `data` is what a line of the file has after its times: Layer or ReadOrder, Style, Name, margins, Effect, Text. */
    @JvmStatic
    fun add(track: String?, start: Long, duration: Long, data: ByteArray) {
        runCatching { keep(track.orEmpty(), start, start + duration, styled(data.decodeToString().trimEnd('\u0000', '\r', '\n'))) }
    }

    /** A line as Nuvio's reader hands it to the player: the time `00:00:00,000 --> 00:00:02,500`, which ends with its duration, and the text below. */
    @JvmStatic
    fun plain(track: String?, start: Long, sample: String) {
        runCatching {
            val time = TIMES.find(sample) ?: return
            val text = sample.substring(time.range.last + 1).substringAfter('\n', "")
            keep(track.orEmpty(), start, start + ms(time.groupValues[2]), clean(text.trimEnd('\u0000')))
        }
    }

    /** What the phone's player makes of a plain line, which has no marks any more. */
    fun text(track: String?, start: Long, duration: Long, text: String) = keep(track.orEmpty(), start, start + duration, tidy(text))

    /** A styled line as the phone's reader hands it over: `Dialogue: 0:00:00:00,0:00:02:50,` with its duration, and then as in [add]. */
    fun dialogue(track: String?, start: Long, line: String) {
        val (_, length, data) = line.trimEnd('\u0000', '\r', '\n').split(',', limit = 3)
        keep(track.orEmpty(), start, start + ms(length.substringBeforeLast(':') + "." + length.substringAfterLast(':')), styled(data))
    }

    private fun keep(track: String, start: Long, end: Long, text: String?) {
        if (text == null || end <= start) return
        synchronized(tracks) {
            val lines = tracks.getOrPut(track) { LinkedHashMap() }
            lines["$start $text"] = Line(start, end, text)
            if (lines.size > MOST) lines.remove(lines.keys.first())
        }
    }

    /** A whole file: SRT, WebVTT or ASS. Says how many lines it has. */
    fun put(track: String, file: String): Int {
        open(track)
        val text = file.removePrefix("\uFEFF").replace("\r\n", "\n").replace('\r', '\n')
        if (Regex("""^\s*\[Script Info]|^Dialogue:""", RegexOption.MULTILINE).containsMatchIn(text)) {
            for (line in text.lineSequence().filter { it.startsWith("Dialogue:") }) {
                val fields = line.removePrefix("Dialogue:").trim().split(',', limit = 4)
                // Without the two times it is what styled() reads, once there is a ReadOrder in front.
                if (fields.size == 4) runCatching { keep(track, ms(fields[1]), ms(fields[2]), styled("0,${fields[0]},${fields[3]}")) }
            }
        } else {
            val times = TIMES.findAll(text).toList()
            for ((i, time) in times.withIndex()) {
                val end = times.getOrNull(i + 1)?.range?.first ?: text.length
                val lines = text.substring(time.range.last + 1, end).substringAfter('\n', "")
                // An empty line ends it. The number or name of the next one comes after that.
                runCatching { keep(track, ms(time.groupValues[1]), ms(time.groupValues[2]), clean(lines.substringBefore("\n\n"))) }
            }
        }
        return synchronized(tracks) { tracks[track]?.size ?: 0 }
    }

    /** What a person reads of a styled line, or null for drawings and empty lines. */
    fun styled(line: String): String? {
        val fields = line.split(',', limit = 9)
        if (fields.size < 9) return null
        val raw = fields[8]
        if (Regex("""\{[^}]*\\p[1-9]""").containsMatchIn(raw)) return null
        return tidy(raw.replace(Regex("""\{[^}]*\}"""), "").replace("\\N", "\n").replace("\\n", "\n").replace("\\h", " "))
    }

    private fun clean(text: String): String? = tidy(
        text.replace(Regex("""</?[a-zA-Z][^>]*>|<\d[^>]*>|\{\\[^}]*\}"""), "")
            .replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&lrm;", "").replace("&rlm;", "").replace("&amp;", "&")
    )

    private fun tidy(text: String): String? = text.lines().joinToString("\n") { it.trim() }.trim().ifEmpty { null }

    /** `1:02:03,450`, also without hours and with hundredths. */
    private fun ms(time: String): Long {
        val (whole, rest) = time.trim().split(',', '.', limit = 2)
        val seconds = whole.split(':').fold(0L) { sum, part -> sum * 60 + part.trim().toLong() }
        return seconds * 1000 + rest.trim().padEnd(3, '0').take(3).toLong()
    }

    private fun find(track: String?) =
        tracks[track.orEmpty()] ?: tracks.entries.firstOrNull { track?.endsWith(":${it.key}") == true }?.value

    /** Whether lines of this track come to us. */
    fun has(track: String?): Boolean = synchronized(tracks) { find(track) != null }

    /** The lines at this time, the lowest last. `track` is the player's name for it, which may have a number before it. */
    fun at(track: String?, ms: Long): String {
        val now = synchronized(tracks) { find(track)?.values?.filter { ms >= it.start && ms < it.end }.orEmpty() }
        return now.sortedBy { it.start }.map { it.text }.distinct().joinToString("\n")
    }

    fun clear() = synchronized(tracks) { tracks.clear() }

    private val TIMES = Regex("""((?:\d+:)?\d+:\d+[,.]\d+)[ \t]*-->[ \t]*((?:\d+:)?\d+:\d+[,.]\d+)""")
}
