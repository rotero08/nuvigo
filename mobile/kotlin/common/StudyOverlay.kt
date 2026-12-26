package com.nuvio.app.nuvigo

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToUpIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.sp
import com.nuvio.app.core.ui.PlatformBackHandler
import com.nuvio.app.features.player.PlayerScreenRuntime
import com.nuvio.app.features.player.currentPlaybackPositionMs
import com.nuvio.app.features.player.normalizeLanguageCode
import com.nuvio.app.features.player.setPlaybackPlaying
import com.nuvio.app.isIos
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

@Composable
internal fun rememberStudy(settings: Boolean = false): Study {
    val study = remember { Study(settings) }
    DisposableEffect(study) { onDispose { study.end() } }
    return study
}

/**
 * Fingers on the line, and all of them while words are open, go to the page. This looks at them before anything of
 * Nuvio's does, so it stands before Nuvio's own gestures.
 */
internal fun Modifier.studyTouches(study: Study): Modifier = pointerInput(study) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        var x = down.position.x / size.width
        var y = down.position.y / size.height
        if (!study.takes(x, y)) return@awaitEachGesture
        down.consume()
        study.touch("down", x, y)
        var end = "lost"
        try {
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val change = event.changes.firstOrNull { it.id == down.id }
                val up = change?.changedToUpIgnoreConsumed() == true
                event.changes.forEach { it.consume() }
                if (change == null) break
                x = change.position.x / size.width
                y = change.position.y / size.height
                if (up) {
                    end = "up"
                    break
                }
                study.touch("move", x, y)
            }
        } finally {
            study.touch(end, x, y)
        }
    }
}

/** Whether words can be opened: nothing of Nuvio's own is over the video. */
private fun PlayerScreenRuntime.freeForStudy() = !controlsVisible && initialLoadCompleted && errorMessage == null &&
    !pausedOverlayVisible && !playerControlsLocked && !isPanelOpen && !showChaptersPanel && !showParentalGuide &&
    !showSwitchEngineConfirm && StudyWindow.page == null

/** The page over the player, and everything that it has to know about the video. */
@Composable
internal fun PlayerScreenRuntime.StudyOverlay(study: Study, modifier: Modifier) {
    val runtime = this
    var size by remember { mutableStateOf(IntSize.Zero) }
    val density = LocalDensity.current
    val clipboard = LocalClipboardManager.current
    val state = study.state
    val loaded = study.loaded
    val now by rememberUpdatedState(runtime)

    DisposableEffect(study) {
        StudyLines.clear()
        study.onPlay = { now.setPlaybackPlaying(it) }
        study.onSeek = { at ->
            now.pendingStudySeek(at)
        }
        study.onControls = { now.controlsVisible = true }
        study.onCopy = { clipboard.setText(AnnotatedString(it)) }
        onDispose {
            StudyLines.clear()
            StudyNow.clear()
            StudyWindow.log = false
        }
    }
    PlatformBackHandler(enabled = state.open) { study.back() }
    val style = playerSettingsUiState.subtitleStyle
    LaunchedEffect(loaded, style, size) {
        if (!loaded || size.height <= 0) return@LaunchedEffect
        // As applySubtitleStyle in PlayerEngine.android.kt and toMpvSubtitle… in PlayerEngine.ios.kt.
        val letters = if (isIos) (style.fontSizeSp * 3f).coerceIn(18f, 96f) / 720 else with(density) { style.fontSizeSp.sp.toPx() } / size.height
        val bottom = if (isIos) style.bottomOffset / 200f + 22f / 720 else 0.0533f + (style.bottomOffset / 1000f).coerceIn(0f, 0.2f)
        study.look(letters, bottom, style.textColor.toArgb(), style.bold)
    }
    LaunchedEffect(loaded, selectedSubtitleIndex, selectedAddonSubtitleId, useCustomSubtitles, activeSourceUrl) {
        if (loaded) study.track("$selectedSubtitleIndex ${selectedAddonSubtitleId.orEmpty()} $useCustomSubtitles")
    }
    LaunchedEffect(loaded, activeVideoId, activeSourceUrl, subtitleTracks, addonSubtitles, selectedSubtitleIndex, selectedAddonSubtitleId, useCustomSubtitles) {
        // Lines of a track come with the video, so a track is only known to have some after a moment.
        while (loaded) {
            tellTracks(study)
            delay(4000)
        }
    }
    val free = freeForStudy()
    study.free = free
    LaunchedEffect(loaded, free) { if (loaded) study.covered(!free) }
    LaunchedEffect(loaded, playbackSnapshot) {
        if (loaded) study.clock(currentPlaybackPositionMs(), playbackSnapshot.isPlaying && !playbackSnapshot.isLoading, playbackSnapshot.playbackSpeed)
    }
    LaunchedEffect(loaded) {
        var last: String? = null
        var second: Pair<String, String>? = null
        while (loaded) {
            val text = now.shownSubtitle()
            if (text != last) study.line(text)
            last = text
            val (id, late) = study.second
            val other = if (id.isEmpty()) "" else StudyLines.at(id.removePrefix(INSIDE), now.currentPlaybackPositionMs() - late)
            if (id to other != second) study.secondLine(other)
            second = id to other
            delay(80)
        }
    }
    LaunchedEffect(loaded) {
        var last: String? = null
        while (loaded) {
            val about = now.watching() ?: "null"
            if (about != last) study.video(about)
            last = about
            delay(1000)
        }
    }
    LaunchedEffect(state.log) { StudyWindow.log = state.log }
    LaunchedEffect(StudyWindow.logging) {
        if (StudyWindow.logging == 0) return@LaunchedEffect
        now.controlsVisible = false
        study.open("log")
    }
    // The video waits while the settings are open. Then the page starts again, as it reads them only once. After a card
    // the words are still open, and the page hears what has become of it.
    LaunchedEffect(study) {
        while (true) {
            val page = snapshotFlow { StudyWindow.page }.first { it != null }
            val played = now.playbackSnapshot.isPlaying
            if (played) now.setPlaybackPlaying(false)
            snapshotFlow { StudyWindow.page }.first { it == null }
            if (page == StudyWindow.CARD) study.run("Nuvigo.made(${StudyWindow.made})") else study.reload()
            if (played) now.setPlaybackPlaying(true)
        }
    }
    // While words are chosen the page draws the line at the same place, and always when the line is at the top. A line
    // can also be hidden until its words are opened.
    val hide = state.choosing || state.away || (state.first && free)
    LaunchedEffect(hide) { StudyNow.hide(hide) }
    StudyPage(study, modifier.onSizeChanged { size = it })
}

private fun PlayerScreenRuntime.pendingStudySeek(at: Long) {
    playerController?.seekTo(at)
}

/** What plays, for tracking.js: its names in Nuvio, and its length and the start of its outro. */
private fun PlayerScreenRuntime.watching(): String? {
    val length = playbackSnapshot.durationMs
    if (length <= 0 || parentMetaId.isBlank()) return null
    val seconds = length / 1000.0
    val outro = skipIntervals.filter { it.type.lowercase() in OUTROS }.minOfOrNull { it.startTime }
    val sound = audioTracks.firstOrNull { it.index == selectedAudioIndex }?.language
    val (season, episode) = activeSeasonNumber to activeEpisodeNumber
    return buildJsonObject {
        put("id", activeVideoId?.takeIf { it.isNotBlank() } ?: "$parentMetaId:${season ?: 0}:${episode ?: 0}")
        put("show", parentMetaId)
        put("title", title)
        put("film", parentMetaType == "movie" || episode == null)
        if (season != null) put("season", season) else put("season", JsonNull)
        if (episode != null) put("episode", episode) else put("episode", JsonNull)
        put("length", seconds)
        if (outro != null) put("end", outro / seconds) else put("end", JsonNull)
        put("sound", sound.orEmpty())
    }.toString()
}

private val OUTROS = setOf("outro", "ed", "mixed-ed", "ending", "credits", "movie-credits")
private const val INSIDE = "inside " // of the file, before the name of the track

private fun PlayerScreenRuntime.tellTracks(study: Study) {
    val files = addonSubtitles.associateBy { "addon ${it.url}" }
    val list = buildJsonArray {
        fun tell(id: String, source: String, language: String?, title: String, forced: Boolean, selected: Boolean) = addJsonObject {
            put("id", id)
            put("source", source)
            put("title", title)
            put("forced", forced)
            put("selected", selected)
            put("language", language?.takeIf { it.isNotBlank() && it != "und" }?.let(::normalizeLanguageCode).orEmpty())
        }
        for (track in subtitleTracks) {
            val selected = !useCustomSubtitles && track.index == selectedSubtitleIndex
            // Pictures, and all tracks of mpv, have no lines for us.
            if (selected || StudyLines.has(track.id)) tell("$INSIDE${track.id}", "file", track.language, track.label, track.isForced, selected)
        }
        for ((id, file) in files) tell(id, "addon", file.language, listOfNotNull(file.display, file.addonName).joinToString(", "), false, useCustomSubtitles && file.id == selectedAddonSubtitleId)
    }
    study.tracks(activeVideoId ?: activeSourceUrl.hashCode().toString(), list, files.mapValues { StudyFile(it.value.url, it.value.language) })
}

/** The subtitle that is on the screen now. */
private fun PlayerScreenRuntime.shownSubtitle(): String {
    StudyNow.text.takeIf { it.isNotBlank() }?.let { return it.trim() }
    // Android draws styled subtitles as pictures, so their text comes from what the file has.
    val track = if (useCustomSubtitles) StudyLines.STYLED else subtitleTracks.firstOrNull { it.index == selectedSubtitleIndex }?.id ?: return ""
    return StudyLines.at(track, currentPlaybackPositionMs() - subtitleDelayMs)
}
