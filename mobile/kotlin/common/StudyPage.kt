package com.nuvio.app.nuvigo

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import nuvio.composeapp.generated.resources.Res

/**
 * The web view with the page of `study`: mobile/app and tv/app, from the app's own files. Over the video it takes no
 * finger, as studyTouches hands those over. For the settings it does, and asks the phone for files of dictionaries.
 */
@Composable
internal expect fun StudyPage(study: Study, modifier: Modifier)

/** Plays the recording of a word, and says how many milliseconds it takes, or 0 when it cannot be played. */
internal expect fun studyHear(sound: ByteArray): Long

/** Shows the phone's list of apps that take a text. A tablet shows it at this place, in parts of the screen. */
internal expect fun studyShare(text: String, x: Float, y: Float)

/** Asks advice.js something. It is the same as on Android TV: android/tv/kotlin/StudyScript.kt. */
internal expect suspend fun studyScript(code: String, question: String, ask: suspend (String) -> String): String

/** What advice.js remembers over the next start of the app, or nothing. */
internal expect fun adviceKept(name: String): String

internal expect fun adviceKeep(name: String, text: String)

/** What addons have said the last time (StudyStart.kt). The system may throw it away when it needs the room. */
internal expect fun startKept(name: String): String?

internal expect fun startKeep(name: String, text: String)

private var advice: String? = null
internal suspend fun adviceCode(): String = advice ?: Res.readBytes("files/nuvigo/advice.js").decodeToString().also { advice = it }

/** A small text that outlives the app, or nothing. */
internal expect fun studyKept(name: String): String

internal expect fun studyKeep(name: String, value: String)
