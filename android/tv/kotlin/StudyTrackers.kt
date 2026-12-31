package com.nuvio.tv.nuvigo

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.nuvio.tv.R
import com.nuvio.tv.ui.screens.settings.SettingsActionRow
import com.nuvio.tv.ui.screens.settings.SettingsGroupCard
import com.nuvio.tv.ui.theme.NuvioTheme
import kotlinx.coroutines.flow.MutableStateFlow
import org.json.JSONObject

/**
 * Which accounts are connected. Only the page knows (tracking.js), so what it says is kept here for the time when there
 * is no page: in Nuvio's settings.
 */
internal object StudyAccounts {
    data class Account(val on: Boolean = false, val text: String = "")

    val anilist = MutableStateFlow(Account())
    val nihongotracker = MutableStateFlow(Account())

    /** Without a language to learn, NihongoTracker has nothing to do here. */
    val learns = MutableStateFlow(false)
    private val all = mapOf("anilist" to anilist, "nihongotracker" to nihongotracker)
    private var read = false

    private fun kept(context: Context) = context.applicationContext.getSharedPreferences("nuvigo_accounts", Context.MODE_PRIVATE)

    fun read(context: Context) {
        if (read) return
        read = true
        for ((name, account) in all) account.value = Account(kept(context).getBoolean(name, false), kept(context).getString("$name text", "").orEmpty())
        // Before there was a choice, everybody learned a language.
        learns.value = kept(context).getBoolean("learns", kept(context).contains("nihongotracker"))
    }

    fun learn(context: Context, now: Boolean) {
        read(context)
        learns.value = now
        kept(context).edit().putBoolean("learns", now).apply()
    }

    fun choose(context: Context, language: String, choose: String) = kept(context).edit().putString("language", language).putString("choose", choose).apply()

    /** What a subtitle is chosen by, see StudyChoice.kt. */
    fun subtitles(context: Context, nuvios: List<String>, original: String?) =
        studySubtitles(nuvios, original, kept(context).getString("language", "").orEmpty(), kept(context).getString("choose", "").orEmpty())

    fun wants(context: Context, targets: List<String>) = studyWants(targets, kept(context).getString("language", "").orEmpty())

    /** The page leaves out whose account it is until it has asked. */
    fun hear(context: Context, said: JSONObject) {
        read(context)
        val edit = kept(context).edit()
        for ((name, account) in all) {
            val new = said.optJSONObject(name) ?: continue
            val on = new.optBoolean("on")
            account.value = Account(on, if (!on) "" else new.optString("text").ifEmpty { account.value.text })
            edit.putBoolean(name, on).putString("$name text", account.value.text)
        }
        edit.apply()
    }
}

@Composable
private fun AccountRow(title: String, about: String, account: StudyAccounts.Account, icon: Int?, page: String) {
    var open by remember { mutableStateOf(false) }
    SettingsActionRow(
        title = title,
        subtitle = if (account.on) account.text.ifEmpty { about } else about,
        value = if (account.on) "Connected" else "Not connected",
        valueColor = if (account.on) NuvioTheme.colors.Success else NuvioTheme.colors.TextSecondary,
        leadingRawIconRes = icon,
        leadingArtworkSize = 40.dp,
        onClick = { open = true }
    )
    if (open) StudyDialog(page) { open = false }
}

/** AniList as one of the services on Nuvio's page for tracking. */
@Composable
internal fun AniListRow() {
    StudyAccounts.read(LocalContext.current)
    val account by StudyAccounts.anilist.collectAsState()
    AccountRow("AniList", "Add the anime episodes that you finish to your list", account, R.raw.anilist, "anilist")
}

/** The trackers of the study tools, below those services. It opens the page that "Study tools" has, too. */
@Composable
internal fun StudyTrackersCard() {
    StudyAccounts.read(LocalContext.current)
    val learns by StudyAccounts.learns.collectAsState()
    val account by StudyAccounts.nihongotracker.collectAsState()
    if (!learns) return
    SettingsGroupCard(title = "Study tool trackers", subtitle = "What you have watched to learn the language, and when a video counts as watched") {
        AccountRow("NihongoTracker", "Log what you have watched, while you learn Japanese", account, null, "tracking")
    }
}
