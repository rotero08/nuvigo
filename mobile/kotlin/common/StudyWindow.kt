package com.nuvio.app.nuvigo

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistAddCheck
import androidx.compose.material.icons.rounded.Translate
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.currentStateAsState
import com.nuvio.app.core.ui.PlatformBackHandler
import com.nuvio.app.features.player.PlayerControlAction
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/**
 * "Study tools" over the whole screen, from the player, from Nuvio's settings and from a link of AniList. The page of a
 * card that is changed before it is made is here, too, as nobody can type into the page over the video.
 */
internal object StudyWindow {
    var page by mutableStateOf<String?>(null)
        private set
    var log by mutableStateOf(false)
    var logging by mutableIntStateOf(0)
        private set
    private var count by mutableIntStateOf(0)
    private var token: String? = null

    /** That card (`study.draft` in anki.js), and what has become of it. Only the pages know what is in there. */
    private var card = ""
    var made = "null"

    fun change(card: String) {
        this.card = card
        made = "null"
        open(CARD)
    }

    fun open(page: String) {
        count++
        this.page = page
    }

    /** Shows over the video what of it can be logged. */
    fun showLog() {
        logging++
    }

    /**
     * `nuvigo://anilist#anilist=KEY`, with which the browser comes back, and `nuvigo://anki?…`, with which AnkiMobile
     * does (ankimobile.js). Says whether the link was ours.
     */
    fun handle(url: String): Boolean {
        if (!url.startsWith("nuvigo:", ignoreCase = true)) return false
        Study.link(url)
        val key = url.substringAfter("#anilist=", "").substringBefore('&')
        if (key.isNotEmpty()) {
            token = key
            open("anilist")
        }
        return true
    }

    /** On an iPhone every screen of Nuvio has one of these, and the one that is seen when the window opens shows it. */
    private var host by mutableStateOf<Any?>(null)

    /** Where the study tools can be opened from. While one of these is there, their page is loaded and only has to be shown. */
    private var doors by mutableIntStateOf(0)
    private var ready by mutableStateOf(false)

    /** Grows when the page's process has ended, so that there is another one. */
    private var life by mutableIntStateOf(0)

    @Composable
    fun Door() {
        LaunchedEffect(Unit) {
            // What was opened comes first.
            delay(400)
            doors++
            try {
                awaitCancellation()
            } finally {
                doors--
            }
        }
    }

    @Composable
    fun Host() {
        val own = remember { Any() }
        val seen = LocalLifecycleOwner.current.lifecycle.currentStateAsState().value.isAtLeast(Lifecycle.State.STARTED)
        LaunchedEffect(doors > 0) {
            // The player's buttons come and go.
            if (doors == 0) delay(60_000)
            ready = doors > 0
        }
        val wanted = page != null || ready
        LaunchedEffect(count, seen, wanted, host) {
            if (seen && wanted && host == null) host = own
            if (host === own && page == null && !(seen && ready)) host = null
        }
        DisposableEffect(own) {
            onDispose {
                if (host === own) {
                    page = null
                    host = null
                }
            }
        }
        if (host === own && wanted) key(life) { Window() }
    }

    @Composable
    private fun Window() {
        val study = rememberStudy(settings = true)
        val browser = LocalUriHandler.current
        study.onBrowser = { address -> runCatching { browser.openUri(address) } }
        LaunchedEffect(study, count) {
            val name = page ?: return@LaunchedEffect
            if (study.page == null) {
                life++
                return@LaunchedEffect
            }
            if (study.state.open) study.reload()
            withTimeoutOrNull(20_000) { snapshotFlow { study.loaded }.first { it } } ?: return@LaunchedEffect close(study)
            val key = token
            token = null
            when {
                key != null -> study.anilist(key)
                name == "anilist-off" -> {
                    study.run("NuvigoTV.set('trackToken','');Nuvigo.state()")
                    withTimeoutOrNull(3_000) { snapshotFlow { StudyAccounts.anilist.on }.first { !it } }
                    return@LaunchedEffect close(study)
                }
                name == CARD -> study.run("Nuvigo.card($card)")
                else -> study.open(name)
            }
            snapshotFlow { study.state.open }.first { it }
            snapshotFlow { study.state.open }.first { !it }
            close(study)
        }
        val shown = page != null
        PlatformBackHandler(enabled = shown) { if (study.state.open) study.back() else close(study) }
        Box(
            if (!shown) Modifier.size(1.dp).alpha(0f)
            else Modifier.fillMaxSize().zIndex(30f).background(Color(0xFF0D0D0D))
                // Nothing below this hears a finger. It leaves the event alone: Android takes one that somebody else has used
                // away from the page, and then a tap that moves a little, as every real one does, never ends.
                .pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent() } }
                .safeDrawingPadding(),
        ) { StudyPage(study, Modifier.fillMaxSize()) }
    }

    /** The page starts again out of sight, so that nothing of this time is left when it opens the next time. */
    private fun close(study: Study) {
        page = null
        study.reload()
    }

    const val CARD = "card"
}

/** What the study tools have among the player's own buttons. */
@Composable
internal fun studyActions(): List<PlayerControlAction> {
    if (StudyNow.LEARNED != "none") StudyWindow.Door()
    return actions()
}

private fun actions() = listOfNotNull(
    if (StudyNow.LEARNED != "none") PlayerControlAction("Study tools", { StudyWindow.open("main") }, icon = Icons.Rounded.Translate) else null,
    if (StudyWindow.log) PlayerControlAction("Log this video", { StudyWindow.showLog() }, icon = Icons.AutoMirrored.Rounded.PlaylistAddCheck) else null,
)

/** Nuvio's older player writes the name on the button. */
internal val PlayerControlAction.short get() = description.substringBefore(' ')
