@file:JvmName("Subtitles")

package study.streams

import com.nuvio.app.features.player.PlayerScreenRuntime
import com.nuvio.app.features.player.contentLanguage
import study.agent.Streams

/*
 * Which subtitle Nuvio turns on by itself: one in the language that is learned, for videos that were made in it, always
 * or never. StudyChoice.kt has the rule, which is the same in every version of Nuvigo.
 */

private var original: String? = null

/** Nuvio is about to choose a subtitle for this video. */
fun choosing(runtime: Any) {
    try {
        original = (runtime as PlayerScreenRuntime).contentLanguage
    } catch (t: Throwable) {
        Streams.failed(t)
    }
}

/** The languages that it chooses by. */
fun languages(nuvios: List<String>): List<String> = try {
    val (learned, choose) = Streams.choice().split(' ')
    studySubtitles(nuvios, original, learned, choose)
} catch (t: Throwable) {
    Streams.failed(t)
    nuvios
}

/** Whether subtitles are left out that say what is heard, which nobody wants who learns that language. Asked right after `languages`. */
fun onlyForced(forced: Boolean, targets: List<String>): Boolean = try {
    forced && !studyWants(targets, Streams.choice().substringBefore(' '))
} catch (t: Throwable) {
    Streams.failed(t)
    forced
}
