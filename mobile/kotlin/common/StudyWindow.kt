package com.nuvio.app.nuvigo

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.zIndex
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.currentStateAsState
import com.nuvio.app.core.ui.PlatformBackHandler
import com.nuvio.app.features.player.PlayerControlAction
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

    @Composable
    fun Host() {
        val own = remember { Any() }
        val seen = LocalLifecycleOwner.current.lifecycle.currentStateAsState().value.isAtLeast(Lifecycle.State.STARTED)
        LaunchedEffect(count, seen, page, host) { if (seen && page != null && host == null) host = own }
        DisposableEffect(own) { onDispose { if (host === own) close() } }
        val name = page
        if (name != null && host === own) key(count) { Window(name) }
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
                name == CARD -> study.run("Nuvigo.card($card)")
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
        host = null
    }

    const val CARD = "card"
}

/** What the study tools have among the player's own buttons. */
@Composable
internal fun studyActions(): List<PlayerControlAction> = listOfNotNull(
    if (StudyNow.LEARNED != "none") PlayerControlAction("Study tools", { StudyWindow.open("main") }, icon = Icons.Rounded.Translate) else null,
    if (StudyWindow.log) PlayerControlAction("Log this video", { StudyWindow.showLog() }, icon = Icons.AutoMirrored.Rounded.PlaylistAddCheck) else null,
)

/** Nuvio's older player writes the name on the button. */
internal val PlayerControlAction.short get() = description.substringBefore(' ')
