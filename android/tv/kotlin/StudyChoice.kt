package com.nuvio.tv.nuvigo

/**
 * The languages that Nuvio chooses a subtitle by, best first, for somebody who learns one of them. In `original`, the
 * language that the video was made in, the one that is learned comes first, and otherwise it is left out. Whoever wants
 * that differently chooses "always" or "never". Before it is known what a video was made in, Nuvio's own order counts.
 * Phones and computers have this file, too, and learnedLanguage.js in the patches of the Samsung version does the same.
 */
internal fun studySubtitles(nuvios: List<String>, original: String?, learned: String, choose: String): List<String> {
    if (learned.isEmpty() || learned == "none") return nuvios
    fun isLearned(code: String) = code.substringBefore('-').substringBefore('_').lowercase() == learned
    val (same, others) = nuvios.partition(::isLearned)
    return when {
        choose == "never" -> emptyList()
        choose == "always" || original != null && isLearned(original) -> same.ifEmpty { listOf(learned) } + others
        original.isNullOrEmpty() -> nuvios
        else -> others
    }
}

/**
 * Whether the first of those languages is the one that is learned. Then its subtitle is wanted although the sound is in
 * it as well, for which Nuvio's "Use forced subtitles" would leave it out.
 */
internal fun studyWants(targets: List<String>, learned: String) =
    learned.isNotEmpty() && learned != "none" && targets.firstOrNull()?.substringBefore('-')?.substringBefore('_')?.lowercase() == learned
