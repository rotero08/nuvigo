package com.nuvio.tv.nuvigo

import android.content.Context
import android.view.View
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.media3.common.C
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import com.nuvio.tv.R
import com.nuvio.tv.data.local.InternalPlayerEngine
import com.nuvio.tv.ui.screens.player.PlayerEvent
import com.nuvio.tv.ui.screens.player.PlayerRuntimeController
import com.nuvio.tv.ui.screens.player.PlayerSubtitleUtils
import com.nuvio.tv.ui.screens.player.PlayerUiState
import com.nuvio.tv.ui.screens.player.currentPlaybackPositionMs
import com.nuvio.tv.ui.screens.player.isPlaybackCurrentlyPlaying
import com.nuvio.tv.ui.screens.player.onEvent
import com.nuvio.tv.ui.screens.settings.SettingsActionRow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import org.json.JSONArray
import org.json.JSONObject

@Composable
internal fun rememberStudy(): Study {
    val context = LocalContext.current
    val study = remember { Study(context) }
    DisposableEffect(study) { onDispose { study.end() } }
    return study
}

/** Whether a key for words may open them: nothing of Nuvio's own is over the video. */
internal fun PlayerUiState.freeForStudy() = !showControls && !showLoadingOverlay && error == null && !showPauseOverlay &&
    !showSubtitleOverlay && !showSubtitleStylePanel && !showSubtitleTimingDialog && !showSubtitleDelayOverlay &&
    !showSpeedDialog && !showMoreDialog && !showEpisodesPanel && !showSourcesPanel && !showChaptersPanel &&
    !showAudioOverlay && !showStreamInfoOverlay && !showPartyPanel

/** The page over the player, and everything that it has to know about the video. */
@androidx.annotation.OptIn(UnstableApi::class)
@Composable
internal fun StudyOverlay(study: Study, controller: PlayerRuntimeController, ui: PlayerUiState, modifier: Modifier) {
    val view = study.view ?: return
    val loaded by study.loaded.collectAsState()
    val state by study.state.collectAsState()
    val now by rememberUpdatedState(ui)
    val height = LocalWindowInfo.current.containerSize.height
    val density = LocalDensity.current

    DisposableEffect(study) {
        // What the player says itself: the state on the screen is a moment late, and OK can follow right after Up.
        study.onPlay = { play -> if (play != controller.isPlaybackCurrentlyPlaying()) controller.onEvent(PlayerEvent.OnPlayPause, showPlaybackControls = false) }
        study.onSeek = { controller.onEvent(PlayerEvent.OnSeekTo(it), showPlaybackControls = false) }
        study.onControls = { if (!now.showControls) controller.onEvent(PlayerEvent.OnToggleControls) }
        onDispose { StudyLines.clear() }
    }
    LaunchedEffect(loaded, ui.effectiveSubtitleStyle, height) {
        if (!loaded || height <= 0) return@LaunchedEffect
        // The same numbers as applySubtitleStyleIfNeeded in PlayerScreen.kt.
        val style = ui.effectiveSubtitleStyle
        val size = with(density) { SIZE.toPx() } * style.size / 100f
        val under = (style.verticalOffset / 400f).coerceAtLeast(0f)
        val fraction = (0.06f + style.verticalOffset / 250f).coerceIn(0f, 0.4f)
        study.look(size / height, under + fraction * (1 - under), style.textColor, style.bold)
    }
    LaunchedEffect(loaded, ui.selectedSubtitleTrackIndex, ui.selectedAddonSubtitle) {
        if (loaded) study.track("${ui.selectedSubtitleTrackIndex} ${ui.selectedAddonSubtitle?.url.orEmpty()}")
    }
    LaunchedEffect(loaded, ui.currentVideoId, ui.currentStreamUrl, ui.subtitleTracks, ui.addonSubtitles, ui.selectedSubtitleTrackIndex, ui.selectedAddonSubtitle, ui.internalPlayerEngine) {
        if (loaded) runCatching { tellTracks(study, ui) }
    }
    val free = ui.freeForStudy()
    // The controls leave the top of the picture free, where the second subtitle is.
    val low = !free && ui.copy(showControls = false).freeForStudy()
    LaunchedEffect(loaded, free, low) { if (loaded) study.covered(!free, low) }
    LaunchedEffect(loaded, ui.isPlaying, ui.isBuffering, ui.playbackSpeed) {
        if (loaded) controller.playbackTimeline.collect {
            // Nuvio notes the position up to a second apart, which is too old for a video that has just stopped.
            study.clock(controller.currentPlaybackPositionMs() ?: it.currentPosition, now.isPlaying && !now.isBuffering, now.playbackSpeed)
        }
    }
    LaunchedEffect(loaded) {
        if (!loaded) return@LaunchedEffect
        var last: String? = null
        var second: Pair<String, String>? = null
        while (true) {
            val text = runCatching { shown(controller, now) }.getOrDefault("")
            if (text != last) study.line(text)
            last = text
            val (id, late) = study.second
            val other = if (id.isEmpty()) "" else StudyLines.at(id.removePrefix(INSIDE), (controller.exoPlayer?.currentPosition ?: controller.playbackTimeline.value.currentPosition) - late)
            if (id to other != second) study.secondLine(other)
            second = id to other
            delay(80)
        }
    }
    LaunchedEffect(loaded) {
        if (!loaded) return@LaunchedEffect
        var last: String? = null
        while (true) {
            val about = runCatching { watching(controller, now) }.getOrNull() ?: "null"
            if (about != last) study.video(about)
            last = about
            delay(1000)
        }
    }
    val cue by controller.subtitleCueTracker.state.collectAsState()
    // While words are chosen the page draws the line at the same place, and always when the line is at the top. It
    // cannot draw pictures, and steps back when something of Nuvio's is over the video. A line that is hidden until
    // its words are opened is still seen while somebody chooses how it looks.
    val styling = ui.showSubtitleOverlay || ui.showSubtitleStylePanel || ui.showSubtitleTimingDialog || ui.showSubtitleDelayOverlay
    val hide = state.choosing || (!cue.hasBitmap && ((state.first && free) || (state.away && !styling)))
    LaunchedEffect(hide, controller.exoPlayerView, controller.mpvView) {
        val visible = if (hide) View.INVISIBLE else View.VISIBLE
        controller.exoPlayerView?.let { player ->
            player.subtitleView?.visibility = visible
            player.findViewById<View>(R.id.libass_overlay_container_gl)?.visibility = visible
        }
        controller.mpvView?.hideSubtitlesForStudy(hide)
    }
    AndroidView(factory = { view }, modifier = modifier)
}

/** What plays, for tracking.js: its names in Nuvio, and its length and the start of its outro. */
private fun watching(controller: PlayerRuntimeController, ui: PlayerUiState): String? {
    val time = controller.playbackTimeline.value
    val show = controller.contentId
    if (time.isLive || time.duration <= 0 || show.isNullOrBlank()) return null
    val (season, episode) = controller.currentSeason to controller.currentEpisode
    val seconds = time.duration / 1000.0
    val outro = controller.skipIntervals.filter { it.type.lowercase() in OUTROS }.minOfOrNull { it.startTime }
    val sound = ui.audioTracks.firstOrNull { it.index == ui.selectedAudioTrackIndex }?.language
    return JSONObject()
        .put("id", controller.currentVideoId?.takeIf { it.isNotBlank() } ?: "$show:${season ?: 0}:${episode ?: 0}")
        .put("show", show)
        .put("title", controller.contentName ?: ui.title)
        .put("film", controller.contentType.equals("movie", ignoreCase = true) || episode == null)
        .put("season", season ?: JSONObject.NULL)
        .put("episode", episode ?: JSONObject.NULL)
        .put("length", seconds)
        .put("end", outro?.let { it / seconds } ?: JSONObject.NULL)
        .put("sound", sound.orEmpty())
        .toString()
}

private val OUTROS = setOf("outro", "ed", "mixed-ed", "ending", "credits", "movie-credits")

private const val INSIDE = "inside " // of the file, before the name of the track

private fun tellTracks(study: Study, ui: PlayerUiState) {
    val list = JSONArray()
    fun tell(id: String, source: String, language: String?, title: String, forced: Boolean, selected: Boolean) {
        list.put(
            JSONObject().put("id", id).put("source", source).put("title", title).put("forced", forced).put("selected", selected)
                .put("language", language?.takeIf { it.isNotBlank() && it != "und" }?.let(PlayerSubtitleUtils::normalizeLanguageCode).orEmpty())
        )
    }
    val addon = ui.selectedAddonSubtitle
    for (track in ui.subtitleTracks) {
        val selected = addon == null && track.index == ui.selectedSubtitleTrackIndex
        // Pictures, files that are no MKV and the other player have no lines for us.
        val ours = ui.internalPlayerEngine != InternalPlayerEngine.MVP_PLAYER && track.trackId != null && StudyLines.has(track.trackId)
        if (selected || ours) tell("$INSIDE${track.trackId}", "file", track.language, track.name, track.isForced, selected)
    }
    val files = ui.addonSubtitles.associateBy { "addon ${it.url}" }
    for ((id, file) in files) tell(id, "addon", file.lang, "${file.getDisplayLanguage()}, ${file.addonName}", false, file.url == addon?.url)
    study.tracks(ui.currentVideoId ?: ui.currentStreamUrl?.hashCode()?.toString().orEmpty(), list, files)
}

/** The subtitle that is on the screen now. */
@androidx.annotation.OptIn(UnstableApi::class)
private fun shown(controller: PlayerRuntimeController, ui: PlayerUiState): String {
    val cue = controller.subtitleCueTracker.state.value
    if (cue.visible && cue.text.isNotBlank()) return cue.text
    if (ui.internalPlayerEngine == InternalPlayerEngine.MVP_PLAYER) return ""
    val player = controller.exoPlayer ?: return ""
    val styled = player.currentTracks.groups.firstNotNullOfOrNull { group ->
        if (group.type != C.TRACK_TYPE_TEXT) return@firstNotNullOfOrNull null
        (0 until group.length).firstOrNull(group::isTrackSelected)?.let(group::getTrackFormat)
            ?.takeIf { it.sampleMimeType == MimeTypes.TEXT_SSA || it.codecs == MimeTypes.TEXT_SSA }
    } ?: return ""
    return StudyLines.at(styled.id, player.currentPosition - ui.subtitleDelayMs)
}

private val SIZE = 24.sp // EXO_SUBTITLE_BASE_SP in PlayerScreen.kt

// ---- In Nuvio's settings ----

/** "Study tools" in the settings: one row, which opens the same page as in the player. */
@Composable
internal fun StudySettingsContent(initialFocusRequester: FocusRequester?) {
    var open by remember { mutableStateOf(false) }
    val context = LocalContext.current
    LaunchedEffect(open) {
        delay(400) // what was opened comes first
        if (!open) StudyReady.prepare(context)
    }
    DisposableEffect(Unit) { onDispose { StudyReady.drop() } }
    SettingsActionRow(
        title = "Study tools",
        subtitle = "Look up the words of subtitles, dictionaries, cards for Anki",
        onClick = { open = true },
        modifier = if (initialFocusRequester != null) Modifier.focusRequester(initialFocusRequester) else Modifier
    )
    if (open) StudyDialog("main") { open = false }
}

/** The page of the study tools, loaded before somebody opens it, because that takes a TV a second or more. */
private object StudyReady {
    private var study: Study? = null

    fun prepare(context: Context) {
        if (study?.ended != false) study = Study(context)
    }

    fun take(context: Context) = study?.takeIf { !it.ended }.also { study = null } ?: Study(context)

    fun drop() {
        study?.end()
        study = null
    }
}

/** A page of the study tools over the whole screen, without a video. */
@Composable
internal fun StudyDialog(page: String, close: () -> Unit) {
    Dialog(onDismissRequest = close, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        val context = LocalContext.current
        val study = remember { StudyReady.take(context) }
        DisposableEffect(study) { onDispose { study.end() } }
        val focus = remember { FocusRequester() }
        val view = study.view
        LaunchedEffect(study) {
            runCatching { focus.requestFocus() }
            if (view == null) {
                close()
                return@LaunchedEffect
            }
            study.loaded.first { it }
            study.settings(page)
            study.state.first { it.open }
            study.state.first { !it.open }
            close()
        }
        BackHandler { close() }
        Box(
            Modifier.fillMaxSize().background(Color(0xFF0D0D0D)).focusRequester(focus)
                .onPreviewKeyEvent { study.key(it.nativeKeyEvent, free = false) }
                .focusable()
        ) {
            if (view != null) AndroidView(factory = { view }, modifier = Modifier.fillMaxSize())
        }
    }
}
