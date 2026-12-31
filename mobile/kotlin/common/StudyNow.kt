package com.nuvio.app.nuvigo

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.concurrent.Volatile

/**
 * The subtitle on the screen, between Nuvio's players and the study tools. The players say what they draw, as far as it
 * is text, and stop drawing it while the page does. Swift knows this as `StudyNow.shared`.
 */
object StudyNow {
    /** What Nuvio chooses subtitles by, as long as nobody has told it something else: the language that is learned, or "none". */
    internal val LEARNED get() = studyKept("learned").ifEmpty { "none" }

    /** What a subtitle is chosen by, see StudyChoice.kt. */
    internal fun subtitles(nuvios: List<String>, original: String?) = studySubtitles(nuvios, original, LEARNED, studyKept("choose"))
    internal fun wants(targets: List<String>) = studyWants(targets, LEARNED)

    /** Any thread may say it. */
    @Volatile
    var text: String = ""
        private set

    /** The page draws the line now. */
    var hidden by mutableStateOf(false)
        private set

    /** For a player that is no part of Compose. */
    var onHidden: ((Boolean) -> Unit)? = null

    fun show(text: String) {
        this.text = text
    }

    internal fun hide(on: Boolean) {
        if (hidden == on) return
        hidden = on
        onHidden?.invoke(on)
    }

    internal fun clear() {
        text = ""
        hide(false)
    }
}
