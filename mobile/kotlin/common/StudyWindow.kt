package com.nuvio.app.nuvigo

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistAddCheck
import androidx.compose.material.icons.rounded.Translate
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.zIndex
import com.nuvio.app.core.ui.PlatformBackHandler
import com.nuvio.app.features.player.PlayerControlAction
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/** "Study tools" over the whole screen, from the player, from Nuvio's settings and from a link of AniList. */
internal object StudyWindow {
    var page by mutableStateOf<String?>(null)
        private set
    var log by mutableStateOf(false)
    var logging by mutableIntStateOf(0)
        private set
    private var count by mutableIntStateOf(0)
    private var token: String? = null

    fun open(page: String) {
        count++
        this.page = page
    }

    /** Shows over the video what of it can be logged. */
    fun showLog() {
        logging++
    }

    /** `nuvigo://anilist#anilist=KEY`, with which the browser comes back. Says whether the link was ours. */
    fun handle(url: String): Boolean {
        if (!url.startsWith("nuvigo:", ignoreCase = true)) return false
        val key = url.substringAfter("#anilist=", "").substringBefore('&')
        if (key.isNotEmpty()) {
            token = key
            open("anilist")
        }
        return true
    }

    @Composable
    fun Host() {
        val name = page ?: return
        key(count) { Window(name) }
    }

    @Composable
    private fun Window(name: String) {
        val study = rememberStudy(settings = true)
        val browser = LocalUriHandler.current
        study.onBrowser = { address -> runCatching { browser.openUri(address) } }
        LaunchedEffect(study) {
            withTimeoutOrNull(20_000) { snapshotFlow { study.loaded }.first { it } } ?: return@LaunchedEffect close()
            val key = token
            token = null
            when {
                key != null -> study.anilist(key)
                name == "anilist-off" -> {
                    study.run("NuvigoTV.set('trackToken','');Nuvigo.state()")
                    withTimeoutOrNull(3_000) { snapshotFlow { StudyAccounts.anilist.on }.first { !it } }
                    return@LaunchedEffect close()
                }
                else -> study.open(name)
            }
            snapshotFlow { study.state.open }.first { it }
            snapshotFlow { study.state.open }.first { !it }
            close()
        }
        PlatformBackHandler(enabled = true) { if (study.state.open) study.back() else close() }
        Box(
            Modifier.fillMaxSize().zIndex(30f).background(Color(0xFF0D0D0D))
                // Nothing below this hears a finger.
                .pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } } }
                .safeDrawingPadding(),
        ) { StudyPage(study, Modifier.fillMaxSize()) }
    }

    private fun close() {
        page = null
    }
}

/** What the study tools have among the player's own buttons. */
@Composable
internal fun studyActions(): List<PlayerControlAction> = listOfNotNull(
    PlayerControlAction("Study tools", { StudyWindow.open("main") }, icon = Icons.Rounded.Translate),
    if (StudyWindow.log) PlayerControlAction("Log this video", { StudyWindow.showLog() }, icon = Icons.AutoMirrored.Rounded.PlaylistAddCheck) else null,
)

/** Nuvio's older player writes the name on the button. */
internal val PlayerControlAction.short get() = description.substringBefore(' ')
