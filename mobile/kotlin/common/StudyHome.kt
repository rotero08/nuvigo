package com.nuvio.app.nuvigo

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.nuvio.app.core.ui.NuvioTokens
import com.nuvio.app.core.ui.NuvioViewAllPillSize
import com.nuvio.app.core.ui.ScreenActivityEffect
import com.nuvio.app.core.ui.nuvio
import com.nuvio.app.features.addons.AddonRepository
import com.nuvio.app.features.addons.ManagedAddon
import com.nuvio.app.features.addons.enabledAddons
import com.nuvio.app.features.addons.httpGetText
import com.nuvio.app.features.catalog.CatalogTarget
import com.nuvio.app.features.details.MetaDetails
import com.nuvio.app.features.home.HomeCatalogDefinition
import com.nuvio.app.features.home.HomeCatalogParser
import com.nuvio.app.features.home.HomeCatalogSection
import com.nuvio.app.features.home.HomeCatalogSettingsRepository
import com.nuvio.app.features.home.HomeRepository
import com.nuvio.app.features.home.MetaPreview
import com.nuvio.app.features.watched.WatchedRepository
import com.nuvio.app.features.watchprogress.WatchProgressRepository
import kotlin.time.Clock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.joinAll
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject

/*
 * The recommendations of StudyAdvice.kt as rows of Nuvio's home like those of an addon, so Nuvio's settings for the home
 * can move, rename and hide them. What Jiten says of a title stands next to the rating of IMDb and below posters, and a
 * few numbers next to the first title of the home. While all of it is off, everything here passes on what it gets. The
 * version for computers has the same in agent/advice/Advice.kt.
 *
 * Nuvio's home also starts with what the addons said the last time (StudyStart.kt).
 */

/** In place of the address of an addon. */
private const val ADDRESS = "nuvigo://advice/"

/** Titles that the script hears of. Nothing is recommended that somebody has watched, so it is more than anybody has. */
private const val SEEN = 5_000

/** Titles of a row in Nuvio's home. The others are on the page of the row. */
private const val SHOWN = 18

/** The parts of the home that begin with a title. */
private val TITLED = setOf<Any?>("continue_watching", "catalog", "collection")

// ---- Rows ----

/** Our rows, which go before those of the addons. */
internal fun studyRows(): List<HomeCatalogDefinition> = Rows.definitions()

/** Nuvio looks its rows up in another thread, and ours may have changed in the meantime. */
internal fun studyRowsWith(others: List<HomeCatalogDefinition>) = studyRows() + others.filterNot(::isStudyRow)

internal fun isStudyRow(row: HomeCatalogDefinition) = row.key.startsWith(STUDY_ROW)

/** Before Nuvio puts the rows in order: new ones of ours get their place at the top. */
internal fun studyPlaceRows() = studyPlace(studyRows().map { it.key })

/** A row that is there without Nuvio loading it, or null: one of ours, or one of an addon that has said something new. */
internal fun studySection(row: HomeCatalogDefinition): HomeCatalogSection? = if (isStudyRow(row)) Rows.made.value[row.key]?.second else Rows.newer.value[row.cacheKey]

/** What an addon would answer for the page of one of our rows. Null for the address of a real addon. */
internal fun studyRow(address: String): String? =
    if (address.startsWith(ADDRESS)) StudyAdvice.rows.value.find { it.id == address.removePrefix(ADDRESS) }.answer() else null

private fun StudyAdvice.Row?.answer() = JsonObject(mapOf("metas" to JsonArray(this?.metas.orEmpty()))).toString()

private object Rows {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    val made = MutableStateFlow(emptyMap<String, Pair<StudyAdvice.Row, HomeCatalogSection>>())
    val newer = MutableStateFlow(emptyMap<String, HomeCatalogSection>())

    init {
        scope.launch {
            var before = emptyList<Pair<String, String>>()
            StudyAdvice.rows.collect { rows ->
                val old = made.value
                made.value = withContext(Dispatchers.Default) { rows.associate { row -> (STUDY_ROW + row.id).let { key -> key to (old[key]?.takeIf { it.first == row } ?: (row to section(row))) } } }
                val names = rows.map { it.id to it.name }
                quietly { show(names != before) }
                before = names
            }
        }
    }

    /** Has Nuvio's home show our rows as they are now. It loads nothing for that. */
    private fun show(others: Boolean) {
        // Nuvio compares the addons with those of the last time, and does nothing if they are the same.
        if (others) HomeCatalogSettingsRepository.syncCatalogs(AddonRepository.uiState.value.addons.enabledAddons() + ManagedAddon("nuvigo:${StudyAdvice.rows.value.map { it.id to it.name }}"))
        HomeRepository.showStudyRows(definitions())
    }

    fun definitions() = StudyAdvice.rows.value.map {
        HomeCatalogDefinition(
            key = STUDY_ROW + it.id, defaultTitle = it.name, catalogName = it.name, addonName = "Nuvigo", manifestUrl = ADDRESS + it.id,
            type = "series", catalogId = "nuvigo", supportsPagination = false, descriptorSignature = "1",
        )
    }

    private fun section(row: StudyAdvice.Row): HomeCatalogSection {
        val found = HomeCatalogParser.parseCatalogResponse(row.answer(), SHOWN)
        return HomeCatalogSection(
            key = STUDY_ROW + row.id, title = row.name, subtitle = "Nuvigo", addonName = "Nuvigo",
            target = CatalogTarget.Addon(ADDRESS + row.id, "series", "nuvigo"), items = found.items, availableItemCount = found.rawItemCount,
        )
    }
}

/** What was watched, the newest first. */
internal suspend fun adviceSeen(): JsonArray {
    // The home can ask for its rows before Nuvio has read this, which it does there.
    withContext(Dispatchers.Main) {
        WatchedRepository.ensureLoaded()
        WatchProgressRepository.ensureLoaded()
    }
    val all = WatchProgressRepository.uiState.value.entries.map { it.lastUpdatedEpochMs to StudyAdvice.title(it.parentMetaId, emptyList(), it.parentMetaType == "movie", it.title, null, it.lastUpdatedEpochMs) } +
        WatchedRepository.uiState.value.items.map { it.markedAtEpochMs to StudyAdvice.title(it.id, emptyList(), it.type == "movie", it.name, it.releaseInfo, it.markedAtEpochMs) }
    return JsonArray(all.sortedByDescending { it.first }.map { it.second }.distinctBy { it["id"] }.take(SEEN))
}

// ---- The home is there at once ----

private val start = StudyStart(
    SHOWN, 1, { CatalogTarget.Addon(it.manifestUrl, it.type, it.catalogId, supportsPagination = it.supportsPagination) }, { Clock.System.now().toEpochMilliseconds() }, ::startKept, ::startKeep,
) { rows ->
    Rows.newer.update { it + rows }
    withContext(Dispatchers.Main) { HomeRepository.applyCurrentSettings() }
}

/** In place of Nuvio's own request to an addon. */
internal suspend fun startGet(url: String): String = start.get(url)

/** What an addon has said when somebody had Nuvio load everything anew. */
internal suspend fun startHear(url: String, text: String) = start.hear(url, text)

/**
 * In place of four rows at a time, where the slowest one of them holds back all after it: all are asked for, and those
 * that are there by now come together. A server at home gets a few questions at a time, as before, and so does an addon
 * (StudyStart.kt).
 */
internal fun CoroutineScope.studyBatches(
    rows: List<HomeCatalogDefinition>, load: suspend (HomeCatalogDefinition) -> HomeCatalogSection,
): ReceiveChannel<List<Pair<HomeCatalogDefinition, Result<HomeCatalogSection>>>> {
    val some = Channel<Pair<HomeCatalogDefinition, Result<HomeCatalogSection>>>(Channel.UNLIMITED)
    val batches = Channel<List<Pair<HomeCatalogDefinition, Result<HomeCatalogSection>>>>(Channel.UNLIMITED)
    val servers = Semaphore(4)
    launch {
        rows.map { row ->
            launch {
                val loaded = runCatching { if (row.serverConnectionId == null) load(row) else servers.withPermit { load(row) } }
                Rows.newer.update { it - row.cacheKey }
                some.send(row to loaded)
            }
        }.joinAll()
        some.close()
    }
    launch {
        for (first in some) {
            delay(60)
            val batch = mutableListOf(first)
            while (true) batch += some.tryReceive().getOrNull() ?: break
            batches.send(batch)
        }
        batches.close()
    }
    return batches
}

// ---- What Jiten says of a title ----

/** Jiten's own colour, and a lighter one for text on dark pictures. */
private val PURPLE = Color(0xFF9333EA)
private val LIGHT = Color(0xFFC893FF)

/** What stands next to the rating of IMDb: all of it, and shorter ones for where there is no room. */
@Immutable
internal class StudyRating(val texts: List<String>, val link: String)

private fun about(item: MetaPreview) = StudyAdvice.about(item.id, item.type == "movie", item.name, item.releaseInfo)

private fun rating(about: About?): StudyRating? {
    val said = StudyAdvice.parts(about ?: return null).ifEmpty { return null }
    val short = said.map { if (it.startsWith(about.number)) about.number else it }
    return StudyRating(listOf(said, short, short.take(1)).map { it.joinToString(" · ") }.distinct(), about.link)
}

@Composable
internal fun studyRating(item: MetaPreview): StudyRating? = rating(about(item))

@Composable
internal fun studyRating(meta: MetaDetails): StudyRating? = rating(StudyAdvice.about(meta.id, meta.type == "movie", meta.name, meta.releaseInfo, meta.imdbId))

/** In the look of the rating of IMDb. On the page of a title, a tap `opens` it at Jiten. */
@Composable
internal fun StudyRatingLabel(rating: StudyRating, style: TextStyle, modifier: Modifier = Modifier, opens: Boolean = false) {
    Row(if (opens) modifier.then(opening(rating.link)) else modifier, verticalAlignment = Alignment.CenterVertically) {
        Text(
            "Jiten",
            Modifier.background(PURPLE, RoundedCornerShape(3.dp)).padding(horizontal = 4.dp),
            color = Color.White, fontSize = 10.5.sp, lineHeight = 16.sp, fontWeight = FontWeight.ExtraBold, letterSpacing = 0.2.sp, maxLines = 1, softWrap = false,
        )
        Spacer(Modifier.width(5.dp))
        // The first text that there is room for.
        Layout({ rating.texts.forEach { Text(it, color = LIGHT, maxLines = 1, softWrap = false, style = style) } }) { all, room ->
            val sizes = all.map { it.measure(Constraints()) }
            val one = sizes.firstOrNull { it.width <= room.maxWidth } ?: sizes.last()
            layout(one.width, one.height) { one.place(0, 0) }
        }
    }
}

@Composable
private fun opening(link: String): Modifier {
    val browser = LocalUriHandler.current
    return if (link.isEmpty()) Modifier else Modifier.clickable(remember { MutableInteractionSource() }, indication = null) { runCatching { browser.openUri(link) } }
}

/**
 * The line below a poster. There is no room for the year next to what Jiten says, and even less on the page with `all`
 * of a row. Nuvio saves the year with a title, in the library and in the account, so this is only for the screen.
 */
@Composable
internal fun studyBelow(item: MetaPreview, all: Boolean = false): String? {
    val about = (if (StudyAdvice.posters) about(item) else null) ?: return item.releaseInfo
    val said = StudyAdvice.parts(about, below = true).ifEmpty { return item.releaseInfo }
    return (if (all && said.size > 1 && phone()) listOf(about.number) + said.drop(1) else said).joinToString(" · ")
}

/** Below the name of a title that somebody holds a finger on. */
@Composable
internal fun studyPreview(line: String, item: MetaPreview): String = rating(about(item))?.let { "$line • Jiten ${it.texts[0]}" } ?: line

// ---- Numbers ----

/** True in the first row of the home. */
private val LocalFirst = compositionLocalOf { false }

/** Gets what draws the home. If there are numbers to show, its first row is told. */
@Composable
internal fun studyHome(content: LazyListScope.() -> Unit): LazyListScope.() -> Unit {
    ScreenActivityEffect { visible -> if (visible) StudyAdvice.look() }
    remember { Rows } // from now on it listens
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

@Composable
private fun phone() = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.run { minOf(width, height) }.toDp() } < 600.dp

/** The numbers for the first row, whose title has them at its end. A phone that is held upright has no room there, so then they are below it. */
@Composable
private fun numbers(below: Boolean): List<Pair<String, String>> {
    if (!LocalFirst.current || below != width() < 600.dp) return emptyList()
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

/** What else there is to say about the Japanese of a title, in the look of the lines around it. A tap opens it at Jiten. `apart` leaves a space above it. */
@Composable
internal fun StudyLine(meta: MetaDetails, apart: Boolean) {
    if (!StudyAdvice.hasLine) return
    val line by remember(meta.id, meta.name) {
        StudyAdvice.line(StudyAdvice.title(meta.id, listOf(meta.imdbId), meta.type == "movie", meta.name, meta.releaseInfo))
    }.collectAsState(StudyAdvice.before(meta.id))
    if (line.text.isEmpty()) return
    if (apart) Spacer(Modifier.height(NuvioTokens.Space.s12))
    Text(
        line.text,
        opening(line.link),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
        style = MaterialTheme.typography.bodyMedium.copy(fontSize = NuvioTokens.Type.bodyMd, fontWeight = FontWeight.SemiBold, letterSpacing = NuvioTokens.LetterSpacing.none),
    )
}
