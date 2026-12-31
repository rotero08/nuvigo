package com.nuvio.app.nuvigo

import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.layout.Column
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Translate
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp
import com.nuvio.app.features.settings.SettingsGroup
import com.nuvio.app.features.settings.SettingsNavigationRow
import com.nuvio.app.features.settings.SettingsSection
import com.nuvio.app.features.settings.TrackingBrand
import com.nuvio.app.features.settings.TrackingConnectionCardMode
import com.nuvio.app.features.settings.TrackingProviderCard
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject

/**
 * Which accounts are connected. Only the page knows (tracking.js), so what it says is kept here for the time when there
 * is no page: in Nuvio's settings.
 */
internal object StudyAccounts {
    data class Account(val on: Boolean = false, val text: String = "")

    var anilist by mutableStateOf(kept("anilist"))
        private set
    var nihongotracker by mutableStateOf(kept("nihongotracker"))
        private set

    /** Without a language to learn, NihongoTracker has nothing to do here. */
    var learns by mutableStateOf(StudyNow.LEARNED != "none")

    private fun kept(name: String) = studyKept("$name on").let { Account(it == "true", studyKept("$name text")) }

    /** The page leaves out whose account it is until it has asked. */
    fun hear(said: JsonObject) {
        fun new(name: String, old: Account): Account {
            val account = said[name]?.jsonObject ?: return old
            val on = account.yes("on")
            val text = if (!on) "" else account.text("text").ifEmpty { old.text }
            studyKeep("$name on", on.toString())
            studyKeep("$name text", text)
            return Account(on, text)
        }
        anilist = new("anilist", anilist)
        nihongotracker = new("nihongotracker", nihongotracker)
    }
}

/** AniList as one of the services on Nuvio's page for tracking. One press leads to the browser, as with the others. */
@Composable
internal fun AniListCard(modifier: Modifier) {
    val account = StudyAccounts.anilist
    val browser = "https://delfostdev.github.io/nuvigo/anilist/#to=app"
    TrackingProviderCard(
        brand = TrackingBrand.ANILIST,
        mode = if (account.on) TrackingConnectionCardMode.CONNECTED else TrackingConnectionCardMode.DISCONNECTED,
        credentialsConfigured = true,
        isLoading = false,
        connectedLabel = account.text.ifEmpty { "Connected" },
        connectedDescription = "Nuvigo adds the anime episodes that you finish to your list.",
        signInDescription = "Add the anime episodes that you finish to your list.",
        finishSignInLabel = "",
        approvalDescription = "",
        connectLabel = "Connect AniList",
        openLoginLabel = "",
        disconnectLabel = "Disconnect",
        missingCredentialsMessage = "",
        onConnectRequested = { browser },
        onResumeAuthorization = { browser },
        onCancelAuthorization = {},
        onDisconnect = { StudyWindow.open("anilist-off") },
        modifier = modifier,
    )
}

/** The trackers of the study tools, below those services. It opens the page that "Study tools" has, too. */
internal fun LazyListScope.studyTrackers(isTablet: Boolean) = item {
    if (StudyAccounts.learns) SettingsSection(title = "Study tool trackers", isTablet = isTablet) {
        SettingsGroup(isTablet = isTablet) {
            val account = StudyAccounts.nihongotracker
            SettingsNavigationRow(
                title = "NihongoTracker",
                description = if (account.on) account.text.ifEmpty { "Connected" } else "Log what you have watched, while you learn Japanese",
                isTablet = isTablet,
                onClick = { StudyWindow.open("tracking") },
            )
        }
    }
}

/** "Study tools" on the first page of Nuvio's settings. */
@Composable
internal fun StudySettingsRow(isTablet: Boolean) {
    StudyWindow.Door()
    SettingsNavigationRow(
        title = "Study tools",
        description = "Look up the words of subtitles, dictionaries, tracking",
        icon = Icons.Rounded.Translate,
        isTablet = isTablet,
        onClick = { StudyWindow.open("main") },
    )
}

internal val AniListLogo: ImageVector by lazy {
    ImageVector.Builder("AniList", 24.dp, 24.dp, 24f, 24f)
        .addPath(addPathNodes("@ANILIST@"), fill = SolidColor(Color(0xFF3DB4F2)))
        .build()
}
