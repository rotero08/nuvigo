package com.nuvio.app.nuvigo

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier

/**
 * The web view with the page of `study`: mobile/app and tv/app, from the app's own files. Over the video it takes no
 * finger, as studyTouches hands those over. For the settings it does, and asks the phone for files of dictionaries.
 */
@Composable
internal expect fun StudyPage(study: Study, modifier: Modifier)

/** A small text that outlives the app, or nothing. */
internal expect fun studyKept(name: String): String

internal expect fun studyKeep(name: String, value: String)
