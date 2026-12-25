package com.nuvio.tv.nuvigo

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
import com.nuvio.tv.ui.screens.player.PlayerUiState
import com.nuvio.tv.ui.screens.player.onEvent
import com.nuvio.tv.ui.screens.settings.SettingsActionRow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first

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
        study.onPlay = { play -> if (play != now.isPlaying) controller.onEvent(PlayerEvent.OnPlayPause, showPlaybackControls = false) }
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
    LaunchedEffect(loaded, ui.isPlaying, ui.isBuffering, ui.playbackSpeed) {
        if (loaded) controller.playbackTimeline.collect {
            study.clock(it.currentPosition, now.isPlaying && !now.isBuffering, now.playbackSpeed)
        }
    }
    LaunchedEffect(loaded) {
        if (!loaded) return@LaunchedEffect
        var last: String? = null
        while (true) {
            val text = runCatching { shown(controller, now) }.getOrDefault("")
            if (text != last) study.line(text)
            last = text
            delay(80)
        }
    }
    LaunchedEffect(state.choosing) {
        // While words are chosen the page draws the line, at the same place.
        val visible = if (state.choosing) View.INVISIBLE else View.VISIBLE
        controller.exoPlayerView?.let { player ->
            player.subtitleView?.visibility = visible
            player.findViewById<View>(R.id.libass_overlay_container_gl)?.visibility = visible
        }
        controller.mpvView?.hideSubtitlesForStudy(state.choosing)
    }
    AndroidView(factory = { view }, modifier = modifier)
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
    SettingsActionRow(
        title = "Study tools",
        subtitle = "Look up the words of Japanese subtitles, dictionaries, cards for Anki",
        onClick = { open = true },
        modifier = if (initialFocusRequester != null) Modifier.focusRequester(initialFocusRequester) else Modifier
    )
    if (!open) return
    Dialog(onDismissRequest = { open = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        val study = rememberStudy()
        val focus = remember { FocusRequester() }
        val view = study.view
        LaunchedEffect(study) {
            runCatching { focus.requestFocus() }
            if (view == null) {
                open = false
                return@LaunchedEffect
            }
            study.loaded.first { it }
            study.settings()
            study.state.first { it.open }
            study.state.first { !it.open }
            open = false
        }
        BackHandler { open = false }
        Box(
            Modifier.fillMaxSize().background(Color(0xFF0D0D0D)).focusRequester(focus)
                .onPreviewKeyEvent { study.key(it.nativeKeyEvent, free = false) }
                .focusable()
        ) {
            if (view != null) AndroidView(factory = { view }, modifier = Modifier.fillMaxSize())
        }
    }
}
