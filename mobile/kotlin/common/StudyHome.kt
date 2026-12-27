package com.nuvio.app.nuvigo

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.nuvio.app.core.ui.NuvioTokens
import com.nuvio.app.core.ui.NuvioViewAllPillSize
import com.nuvio.app.core.ui.ScreenActivityEffect
import com.nuvio.app.core.ui.nuvio
import com.nuvio.app.features.addons.AddonRepository
import com.nuvio.app.features.addons.ManagedAddon
import com.nuvio.app.features.addons.enabledAddons
import com.nuvio.app.features.details.MetaDetails
import com.nuvio.app.features.home.HomeCatalogDefinition
import com.nuvio.app.features.home.HomeCatalogSettingsRepository
import com.nuvio.app.features.home.HomeRepository
import com.nuvio.app.features.home.MetaPreview
import com.nuvio.app.features.watched.WatchedRepository
import com.nuvio.app.features.watchprogress.WatchProgressRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonArray

/*
 * The recommendations of StudyAdvice.kt as rows of Nuvio's home like those of an addon, so Nuvio's settings for the home
 * can move, rename and hide them. With them go a few numbers next to the first title of the home, and a line on the page
 * of a title. While all of it is off, everything here passes on what it gets. The version for computers has the same in
 * agent/advice/Advice.kt.
 */

/**
 * Nuvio keeps rows with this start to itself. All others go to the account, and from there to other devices. When Nuvio
 * takes the order of the rows from the account, it only keeps the place of others if their names have three colons.
 */
private const val KEY = "server:nuvigo:row:"

/** In place of the address of an addon. */
private const val ADDRESS = "nuvigo://advice/"

/** Titles that the script hears of. Nothing is recommended that somebody has watched, so it is more than anybody has. */
private const val SEEN = 5_000

/** The parts of the home that begin with a title. */
private val TITLED = setOf<Any?>("continue_watching", "catalog", "collection")

/** Our rows, which go before those of the addons. */
internal fun studyRows(): List<HomeCatalogDefinition> = Rows.definitions()

/** What an addon would answer for one of our rows. Null for the address of a real addon. */
internal suspend fun studyRow(address: String): String? =
    if (address.startsWith(ADDRESS)) StudyAdvice.titles(address.removePrefix(ADDRESS), Rows.seen()).toString() else null

private object Rows {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /** The marks of the rows that Nuvio has, from when it asked for the first time. */
    private val given = MutableStateFlow<List<String>?>(null)
    private val placing = MutableStateFlow(emptySet<String>())

    init {
        scope.launch {
            StudyAdvice.rows.collectLatest {
                delay(1_000) // somebody may be going through the settings
                if (given.value.let { it != null && it != marks() }) quietly { renew() }
            }
        }
    }

    private fun marks() = StudyAdvice.rows.value.map { it.mark }

    fun definitions(): List<HomeCatalogDefinition> {
        val rows = StudyAdvice.rows.value
        given.value = rows.map { it.mark }
        if (rows.isEmpty()) return emptyList()
        val known = HomeCatalogSettingsRepository.snapshot().preferences
        val new = rows.map { KEY + it.id }.filter { it !in known && it !in placing.value }
        if (new.isNotEmpty()) {
            placing.update { it + new }
            scope.launch {
                quietly { place(new) }
                placing.update { it - new.toSet() }
            }
        }
        return rows.map {
            HomeCatalogDefinition(
                key = KEY + it.id, defaultTitle = it.name, catalogName = it.name, addonName = "Nuvigo", manifestUrl = ADDRESS + it.id,
                type = "series", catalogId = "nuvigo", supportsPagination = false, descriptorSignature = it.mark,
            )
        }
    }

    /** Rows that this Nuvio has never had start at the top. From then on they are where somebody moves them. */
    private suspend fun place(new: List<String>) {
        val settings = HomeCatalogSettingsRepository
        withTimeoutOrNull(60_000) { settings.uiState.first { all -> new.all { key -> all.items.any { it.key == key } } } }
        // Nuvio adds them at the end. At its start it does so again when it has taken the order of the rows from the account.
        withTimeoutOrNull(30_000) {
            settings.uiState.collectLatest { all ->
                delay(300)
                if (all.items.size > new.size && all.items.takeLast(new.size).all { it.key in new }) moveToTop(new)
                leaveWidePictures(new)
            }
        }
    }

    private fun moveToTop(new: List<String>) {
        val settings = HomeCatalogSettingsRepository
        for (key in new.reversed()) {
            val items = settings.uiState.value.items
            settings.moveByIndex(items.indexOfFirst { it.key == key }, items.indexOfFirst { !it.isPinnedToTop })
        }
    }

    /** Nuvio takes two rows for the wide pictures at the top. Ours only have posters, so two others do it. */
    private fun leaveWidePictures(new: List<String>) {
        val settings = HomeCatalogSettingsRepository
        val wide = settings.uiState.value.items.filter { it.key in new && it.heroSourceEnabled }
        wide.forEach { settings.setHeroSourceEnabled(it.key, false) }
        settings.uiState.value.items.filter { it.key !in new && !it.isCollection && !it.heroSourceEnabled }.take(wide.size).forEach { settings.setHeroSourceEnabled(it.key, true) }
    }

    /** Has Nuvio make its home again, with the rows as they are now. */
    private fun renew() {
        val addons = AddonRepository.uiState.value.addons.enabledAddons()
        // Nuvio compares the addons with those of the last time, and does nothing if they are the same.
        HomeCatalogSettingsRepository.syncCatalogs(addons + ManagedAddon("nuvigo:${marks()}"))
        HomeRepository.refresh(addons)
    }

    /** What was watched, the newest first. */
    suspend fun seen(): JsonArray {
        // The home can ask for its rows before Nuvio has read this, which it does there.
        withContext(Dispatchers.Main) {
            WatchedRepository.ensureLoaded()
            WatchProgressRepository.ensureLoaded()
        }
        val all = WatchProgressRepository.uiState.value.entries.map { it.lastUpdatedEpochMs to StudyAdvice.title(it.parentMetaId, emptyList(), it.parentMetaType == "movie", it.title, null, it.lastUpdatedEpochMs) } +
            WatchedRepository.uiState.value.items.map { it.markedAtEpochMs to StudyAdvice.title(it.id, emptyList(), it.type == "movie", it.name, it.releaseInfo, it.markedAtEpochMs) }
        return JsonArray(all.sortedByDescending { it.first }.map { it.second }.distinctBy { it["id"] }.take(SEEN))
    }
}

/**
 * The line below a poster, which says more than the year in our rows. For Nuvio, what we say there is the status of a title: it saves
 * the year with a title, in the library and in the account, and the status nowhere. On the page with `all` of a row, a phone has no room
 * for both.
 */
@Composable
internal fun studyBelow(item: MetaPreview, all: Boolean = false): String? {
    val said = item.status?.takeIf { it.startsWith("· ") } ?: return item.releaseInfo
    val phone = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.run { minOf(width, height) }.toDp() } < 600.dp
    return if (item.releaseInfo == null || all && phone) said.drop(2) else "${item.releaseInfo} $said"
}

// ---- Numbers ----

/** True in the first row of the home. */
private val LocalFirst = compositionLocalOf { false }

/** Gets what draws the home. If there are numbers to show, its first row is told. */
@Composable
internal fun studyHome(content: LazyListScope.() -> Unit): LazyListScope.() -> Unit {
    val numbers by StudyAdvice.numbers.collectAsState()
    return if (numbers == null) content else remember(content) { { First(this).content() } }
}

private class First(private val list: LazyListScope) : LazyListScope by list {
    private var found = false

    override fun item(key: Any?, contentType: Any?, content: @Composable LazyItemScope.() -> Unit) {
        if (found || contentType !in TITLED) return list.item(key, contentType, content)
        found = true
        list.item(key, contentType) { CompositionLocalProvider(LocalFirst provides true) { content() } }
    }
}

@Composable
private fun width() = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() }

/** The numbers for the first row, whose title has them at its end. A phone that is held upright has no room there, so then they are below it. */
@Composable
private fun numbers(below: Boolean): List<Pair<String, String>> {
    if (!LocalFirst.current || below != width() < 600.dp) return emptyList()
    ScreenActivityEffect { visible -> if (visible) StudyAdvice.look() }
    return StudyAdvice.numbers.collectAsState().value.orEmpty()
}

/** Between the title of a row and the button at its end, which is invisible when there is nothing more to see. */
@Composable
internal fun StudyNumbers(more: (() -> Unit)?, size: NuvioViewAllPillSize) {
    val all = numbers(below = false).ifEmpty { return }
    val button = if (size == NuvioViewAllPillSize.Compact) NuvioTokens.Space.s32 else NuvioTokens.Space.s40
    // The title of the row needs some of the width, too.
    Numbers(all, width() > 420.dp + 120.dp * all.size, Modifier.widthIn(max = width() / 2).offset(x = if (more == null) button + MaterialTheme.nuvio.spacing.controlGap else 0.dp))
}

@Composable
internal fun StudyNumbersBelow() {
    val all = numbers(below = true).ifEmpty { return }
    var long by remember(all, width()) { mutableStateOf(true) }
    Numbers(all, long) { long = false }
}

@Composable
private fun Numbers(all: List<Pair<String, String>>, long: Boolean, modifier: Modifier = Modifier, cut: () -> Unit = {}) = Text(
    all.joinToString("  ·  ") { (text, short) -> if (long) text else short },
    modifier,
    color = MaterialTheme.nuvio.colors.textMuted,
    maxLines = 1,
    overflow = TextOverflow.Ellipsis,
    onTextLayout = { if (it.hasVisualOverflow) cut() },
    style = MaterialTheme.typography.bodyMedium,
)

// ---- The page of a title ----

/** What the Japanese of a title is like, in the look of the lines around it. A tap opens it at Jiten. `apart` leaves a space above it. */
@Composable
internal fun StudyTitle(meta: MetaDetails, apart: Boolean) {
    val on by StudyAdvice.onTitles.collectAsState()
    if (!on) return
    val line by remember(meta.id, meta.name) {
        StudyAdvice.line(StudyAdvice.title(meta.id, listOf(meta.imdbId), meta.type == "movie", meta.name, meta.releaseInfo))
    }.collectAsState(StudyAdvice.before(meta.id))
    if (line.text.isEmpty()) return
    if (apart) Spacer(Modifier.height(NuvioTokens.Space.s12))
    val browser = LocalUriHandler.current
    val opens = if (line.link.isEmpty()) Modifier else Modifier.clickable(remember { MutableInteractionSource() }, indication = null) { runCatching { browser.openUri(line.link) } }
    Text(
        line.text,
        opens,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
        style = MaterialTheme.typography.bodyMedium.copy(fontSize = NuvioTokens.Type.bodyMd, fontWeight = FontWeight.SemiBold, letterSpacing = NuvioTokens.LetterSpacing.none),
    )
}
