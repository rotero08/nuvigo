package com.nuvio.tv.nuvigo

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.viewModelScope
import androidx.tv.material3.MaterialTheme
import androidx.tv.material3.Text
import com.nuvio.tv.R
import com.nuvio.tv.data.local.LayoutPreferenceDataStore
import com.nuvio.tv.data.mediaserver.ServerCatalog
import com.nuvio.tv.domain.model.Addon
import com.nuvio.tv.domain.model.AddonResource
import com.nuvio.tv.domain.model.CatalogDescriptor
import com.nuvio.tv.domain.model.CatalogRow
import com.nuvio.tv.domain.model.ContentType
import com.nuvio.tv.domain.model.HomeLayout
import com.nuvio.tv.domain.model.Meta
import com.nuvio.tv.domain.model.MetaPreview
import com.nuvio.tv.domain.model.PosterShape
import com.nuvio.tv.domain.model.catalogRowLegacyKey
import com.nuvio.tv.domain.model.stableKey
import com.nuvio.tv.domain.repository.WatchProgressRepository
import com.nuvio.tv.ui.screens.home.HomeRow
import com.nuvio.tv.ui.screens.home.HomeUiState
import com.nuvio.tv.ui.screens.home.HomeViewModel
import com.nuvio.tv.ui.screens.home.ModernHomePresentationState
import com.nuvio.tv.ui.screens.home.hasCatalogOrderEntries
import com.nuvio.tv.ui.screens.home.onCatalogRowItemsChanged
import com.nuvio.tv.ui.screens.home.rebuildCatalogOrder
import com.nuvio.tv.ui.screens.home.replaceCatalogRow
import com.nuvio.tv.ui.screens.home.snapshotCatalogState
import com.nuvio.tv.ui.theme.NuvioTheme
import dagger.hilt.EntryPoint
import dagger.hilt.InstallIn
import dagger.hilt.android.EntryPointAccessors
import dagger.hilt.components.SingletonComponent
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

@EntryPoint
@InstallIn(SingletonComponent::class)
internal interface StudyHomeParts {
    fun progress(): WatchProgressRepository
    fun layout(): LayoutPreferenceDataStore
}

private val parts by lazy { EntryPointAccessors.fromApplication(adviceApp, StudyHomeParts::class.java) }

/**
 * The recommendations of StudyAdvice.kt as rows of Nuvio's home. For Nuvio they belong to a media server at home, so its
 * settings for the home can move, rename and hide them, and nothing of them gets into the account. ServerCatalog has the
 * only one of these.
 *
 * Its home gets the rows as they are (`followStudyRows`), so it loads nothing again when one of them changes, and they
 * wait for no addon. Below are what Jiten says of a title, next to the rating of IMDb, and the numbers.
 */
internal class StudyHome(context: Context) {
    init {
        adviceApp = context.applicationContext
    }

    /** Ours, which go before those of Nuvio. */
    val addons: Flow<List<Addon>> = flow {
        // At a start they are the first on the home, so they have to be there when the others come.
        withTimeoutOrNull(1_000) { StudyAdvice.ready.first { it } }
        emitAll(StudyAdvice.rows.map { rows -> rows.map(::addon) }.distinctUntilChanged().onEach { quietly { place(it) } })
    }

    private fun addon(row: StudyAdvice.Row) = Addon(
        id = ServerCatalog.addonId(OURS + row.id), name = NAME, version = "1", description = null, logo = null,
        baseUrl = ServerCatalog.baseUrl(OURS + row.id), types = listOf(ContentType.SERIES),
        catalogs = listOf(CatalogDescriptor(type = ContentType.SERIES, id = CATALOG, name = row.name, showInHome = true, hasExplicitShowInHome = true)),
        resources = listOf(AddonResource(name = "catalog", types = emptyList(), idPrefixes = null)),
    )

    /** Where somebody has moved rows, Nuvio adds a new one at the end. Ours start at the top, below those of ours that are there, until they are moved. */
    private suspend fun place(addons: List<Addon>) {
        val order = parts.layout().homeCatalogOrderKeys.first()
        val new = addons.map { catalogRowLegacyKey(it.id, it.catalogs[0].apiType, CATALOG) } - order.toSet()
        if (order.isEmpty() || new.isEmpty()) return
        val at = order.take(addons.size + 2).indexOfLast(::isOurs) + 1
        parts.layout().setHomeCatalogOrderKeys(order.take(at) + new + order.drop(at))
    }

    /** A row for Nuvio's other pages, or null for one that is not ours. */
    fun row(baseUrl: String, name: String? = null): CatalogRow? {
        val start = ServerCatalog.baseUrl(OURS)
        if (!baseUrl.startsWith(start)) return null
        val id = baseUrl.removePrefix(start)
        val row = row(StudyAdvice.rows.value.find { it.id == id } ?: StudyAdvice.Row(id, "", emptyList()))
        return if (name == null) row else row.copy(catalogName = name)
    }

    companion object {
        private const val NAME = "Nuvigo"
        private const val OURS = "nuvigo-"
        private const val CATALOG = "advice"

        /** Whether an addon or a row is one of ours. Nuvio writes "Series" or "Movie" behind the name of others, and ours have both. */
        fun isOurs(addonId: String) = addonId.startsWith(ServerCatalog.addonId(OURS))

        fun key(row: StudyAdvice.Row) = catalogRowLegacyKey(ServerCatalog.addonId(OURS + row.id), ContentType.SERIES.toApiString(), CATALOG)

        fun row(row: StudyAdvice.Row) = CatalogRow(
            addonId = ServerCatalog.addonId(OURS + row.id), addonName = NAME, addonBaseUrl = ServerCatalog.baseUrl(OURS + row.id), catalogId = CATALOG,
            catalogName = row.name, type = ContentType.SERIES, items = row.metas.map(::preview), hasMore = false,
        )

        @Volatile private var pictures: Pair<List<StudyAdvice.Row>, Set<String>> = emptyList<StudyAdvice.Row>() to emptySet()

        /** Whether a title is in one of our rows and has its picture from there. */
        fun brings(id: String): Boolean {
            val rows = StudyAdvice.rows.value
            if (pictures.first !== rows) pictures = rows to rows.flatMap { it.metas }.map(::preview).filter { it.background != null }.map { it.id }.toSet()
            return id in pictures.second
        }

        private fun preview(meta: JsonObject): MetaPreview {
            fun text(name: String) = (meta[name] as? JsonPrimitive)?.contentOrNull
            val type = text("type").orEmpty()
            return MetaPreview(
                id = text("id").orEmpty(), type = ContentType.fromString(type), rawType = type, name = text("name").orEmpty(), poster = text("poster"),
                posterShape = PosterShape.POSTER, background = text("background"), logo = text("logo"), description = text("description"),
                releaseInfo = text("releaseInfo"),
                imdbRating = null, genres = emptyList(),
            )
        }
    }
}

/** Everything that was watched, the newest first. Nothing of it is recommended. */
internal suspend fun adviceSeen(): JsonArray {
    val all = quietly {
        withTimeoutOrNull(5_000) {
            parts.progress().allProgress.first().map { Triple(it.contentId, it.contentType, it.name) to it.lastWatched } +
                parts.progress().watchedItems.first().map { Triple(it.contentId, it.contentType, it.title) to it.watchedAt }
        }
    }.orEmpty()
    return JsonArray(
        all.sortedByDescending { it.second }.distinctBy { it.first.first }.take(5_000).map { (title, at) ->
            val (id, type, name) = title
            StudyAdvice.title(id, emptyList(), type == "movie", name, null, at)
        }
    )
}

// ---- Rows in Nuvio's home ----

/** From when Nuvio's home begins to load: ours are in it as they are to be there. */
internal fun HomeViewModel.followStudyRows() {
    viewModelScope.launch {
        StudyAdvice.ready.first { it }
        var before: Set<String>? = null
        StudyAdvice.rows.collect { rows ->
            withContext(Dispatchers.Default) { putStudyRows() }
            if (hasCatalogOrderEntries()) scheduleUpdateCatalogRows()
            // One that somebody has just switched on is at the top of the home.
            val now = rows.filter { it.metas.isNotEmpty() }.map { it.id }.toSet()
            if (before?.containsAll(now) == false) requestScrollToTop()
            before = now
        }
    }
}

/** Also after Nuvio has forgotten all rows, to load them anew. */
internal fun HomeViewModel.putStudyRows() {
    for (row in StudyAdvice.rows.value) {
        val key = StudyHome.key(row)
        replaceCatalogRow(key, StudyHome.row(row))
        onCatalogRowItemsChanged(key)
    }
}

/** For when the addons are the same, but not which of our rows are on. */
internal fun HomeViewModel.orderStudyRows(addons: List<Addon>) {
    val before = snapshotCatalogState().first
    rebuildCatalogOrder(addons)
    if (snapshotCatalogState().first == before) return
    putStudyRows()
    scheduleUpdateCatalogRows()
}

// ---- The large title on the home ----
//
// Nuvio shows nothing of a title until an addon has said all about it, which takes seconds with some. What is there
// already is shown here, and the details are added to it.

/** How long a title waits when its catalog has said enough to show it, in ms. */
private const val PATIENCE = 700L

/** Whether a title is shown without its details. Ours bring their picture and their text. */
internal fun HomeViewModel.showsAtOnce(id: String) = StudyHome.brings(id) || id in failedEnrichmentIds.value

/** While a title waits for its details. With TMDB, its texts can be in another language, so then it waits for those. */
internal fun HomeViewModel.showSoon(item: MetaPreview) {
    if (item.background.isNullOrBlank() || item.description.isNullOrBlank() || (currentTmdbSettings.enabled && currentTmdbSettings.modernHomeEnabled)) return
    viewModelScope.launch {
        delay(PATIENCE)
        if (enrichingItemId.value != item.id) return@launch
        markEnrichmentFailed(item.id)
        setEnrichingItemId(null)
    }
}

/** Puts the details into a title. When somebody looks at it already, its picture and its words stay, except for those that TMDB has translated. */
internal fun HomeViewModel.keepShown(id: String, merge: (MetaPreview) -> MetaPreview): (MetaPreview) -> MetaPreview {
    if (!showsAtOnce(id)) return merge
    val translated = currentTmdbSettings.enabled && !currentTmdbSettings.language.startsWith("en")
    return { item ->
        val more = merge(item)
        val kept = more.copy(background = item.background ?: more.background, logo = item.logo ?: more.logo)
        if (translated) kept else kept.copy(name = item.name, description = item.description ?: more.description)
    }
}

// ---- What Jiten says of a title ----

/** Jiten's own colour, and a lighter one for text on dark pictures. */
private val PURPLE = Color(0xFF9333EA)
private val LIGHT = Color(0xFFC893FF)

/** A title on any of Nuvio's pages. */
@Immutable
data class StudyAbout(val id: String, val film: Boolean, val name: String, val released: String?, val imdb: String? = null) {
    constructor(item: MetaPreview) : this(item.id, item.apiType.equals("movie", true), item.name, item.releaseInfo, item.imdbId)
    constructor(meta: Meta) : this(meta.id, meta.type == ContentType.MOVIE, meta.name, meta.releaseInfo, meta.imdbId)

    internal fun parts(below: Boolean = false) = StudyAdvice.about(id, film, name, released, imdb)?.let { StudyAdvice.parts(it, below) }.orEmpty()
}

/** How hard it is, and how much of it somebody knows, in the look of the rating of IMDb. `before` is what stands between that and the others. */
@Composable
internal fun StudyRating(title: StudyAbout?, style: TextStyle, before: @Composable () -> Unit) {
    val said = title?.parts().orEmpty().ifEmpty { return }
    before()
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(
            "Jiten",
            Modifier.background(PURPLE, RoundedCornerShape(3.dp)).padding(horizontal = 4.dp, vertical = 1.dp),
            color = Color.White, maxLines = 1, softWrap = false,
            style = style.copy(fontSize = style.fontSize * 0.84f, lineHeight = style.fontSize, fontWeight = FontWeight.ExtraBold, letterSpacing = 0.2.sp),
        )
        Spacer(Modifier.width(5.dp))
        Text(said.joinToString(" · "), color = LIGHT, maxLines = 1, softWrap = false, style = style)
    }
}

/** For the line of a poster that has become larger, which is only text. */
@Composable
internal fun studyTokens(item: MetaPreview) = StudyAbout(item).parts().let { said -> said.take(1).map { "Jiten $it" } + said.drop(1) }

/**
 * What stands below a poster in place of the year, as there is no room for both. Nuvio saves the year with a title, in
 * the library and in the account, so this is only for the screen.
 */
@Composable
internal fun studyBelow(item: MetaPreview?, year: String?): String? =
    if (item == null || !StudyAdvice.posters) year else StudyAbout(item).parts(below = true).ifEmpty { return year }.joinToString(" · ")

// ---- Numbers on the home, next to its first title ----

/** What Nuvio calls the first title on the home, for StudyNumbers. Elsewhere there is none. */
private val LocalFirst = compositionLocalOf<String?> { null }

/** Around Nuvio's home, whatever its layout is. Nuvio does not draw all of it anew when a row changes, so only the name of the first one is looked at here. */
@Composable
internal fun StudyHomePage(ui: HomeUiState, modern: StateFlow<ModernHomePresentationState>, content: @Composable () -> Unit) {
    val numbers by StudyAdvice.numbers.collectAsState()
    LifecycleResumeEffect(Unit) {
        StudyAdvice.look()
        onPauseOrDispose {}
    }
    val top by remember(modern) { modern.map { it.rows.list.firstOrNull()?.key }.distinctUntilChanged() }.collectAsState(modern.value.rows.list.firstOrNull()?.key)
    val upcoming = stringResource(R.string.upcoming_section_title)
    val first = if (numbers.isNullOrEmpty()) null else remember(ui.homeLayout, top, ui.homeRows, ui.continueWatchingEnabled, ui.continueWatchingItems, ui.upcomingItems) {
        when {
            ui.homeLayout == HomeLayout.MODERN -> top
            ui.continueWatchingEnabled && ui.continueWatchingItems.isNotEmpty() -> ""
            ui.continueWatchingEnabled && ui.upcomingItems.isNotEmpty() -> upcoming
            else -> ui.homeRows.firstNotNullOfOrNull { row -> (row as? HomeRow.Catalog)?.row?.takeIf { it.items.isNotEmpty() }?.stableKey() }
        }
    }
    CompositionLocalProvider(LocalFirst provides first, content = content)
}

/** At the end of the line with a title. `row` is the key of a row, or the title of Nuvio's own rows for what was started. */
@Composable
internal fun StudyNumbers(row: String?, modifier: Modifier = Modifier) {
    if (LocalFirst.current != row.orEmpty()) return
    val numbers by StudyAdvice.numbers.collectAsState()
    Text(
        text = numbers.orEmpty().joinToString("  ·  ") { it.first },
        modifier = modifier,
        // In one layout there is a large picture behind it, which can be bright.
        style = MaterialTheme.typography.labelLarge.copy(shadow = Shadow(Color.Black.copy(alpha = 0.55f), blurRadius = 10f)),
        color = NuvioTheme.colors.TextSecondary,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

// ---- The line on the page of a title ----

/** What else there is to say about the Japanese of a title, in the look of the lines above. */
@Composable
internal fun StudyLine(meta: Meta) {
    if (!StudyAdvice.hasLine) return
    val line by remember(meta.id, meta.name) {
        StudyAdvice.line(StudyAdvice.title(meta.id, listOf(meta.imdbId), meta.type == ContentType.MOVIE, meta.name, meta.releaseInfo))
    }.collectAsState(StudyAdvice.before(meta.id))
    if (line.text.isEmpty()) return
    Text(
        text = line.text,
        modifier = Modifier.padding(top = 8.dp),
        style = MaterialTheme.typography.labelLarge,
        color = NuvioTheme.extendedColors.textSecondary,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

// ---- What the script needs from the system ----

/** The app. Nuvio's home sets it, or the page with the study tools, whichever comes first. */
internal lateinit var adviceApp: Context
private fun file(name: String) = File(adviceApp.filesDir, "nuvigo/$name.json")

internal fun adviceKept(name: String): String = runCatching { file(name).readText() }.getOrDefault("")

internal fun adviceKeep(name: String, text: String) {
    runCatching {
        // The app can end at any moment, and half a text is of no use.
        val new = File(file(name).apply { parentFile?.mkdirs() }.path + ".new")
        new.writeText(text)
        new.renameTo(file(name))
    }
}

private var code: String? = null
internal suspend fun adviceCode(): String = code ?: withContext(Dispatchers.IO) {
    adviceApp.assets.open("nuvigo/advice.js").use { it.readBytes().decodeToString() }.also { code = it }
}
