package com.nuvio.tv.nuvigo

import android.content.Context
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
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
import com.nuvio.tv.ui.screens.home.ModernHomePresentationState
import com.nuvio.tv.ui.theme.NuvioTheme
import dagger.hilt.EntryPoint
import dagger.hilt.InstallIn
import dagger.hilt.android.EntryPointAccessors
import dagger.hilt.components.SingletonComponent
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlin.time.Duration.Companion.seconds

@EntryPoint
@InstallIn(SingletonComponent::class)
internal interface StudyHomeParts {
    fun progress(): WatchProgressRepository
    fun layout(): LayoutPreferenceDataStore
}

/**
 * The recommendations of StudyAdvice.kt as rows of Nuvio's home. For Nuvio they belong to a media server at home, so its
 * settings for the home can move, rename and hide them, and nothing of them gets into the account. ServerCatalog has the
 * only one of these. Below are the numbers and the line that go with them.
 */
internal class StudyHome(context: Context) {
    init {
        adviceApp = context.applicationContext
    }

    private val parts by lazy { EntryPointAccessors.fromApplication(adviceApp, StudyHomeParts::class.java) }

    /** Ours, which go before those of Nuvio. When somebody has just switched one on, `added` leads to the top of the home, where it is. */
    fun addons(added: () -> Unit = {}): Flow<List<Addon>> = flow {
        var known: List<String>? = null
        StudyAdvice.rows.collect { rows ->
            emit(rows.map(::addon).also { quietly { place(it) } })
            val ids = rows.map { it.id }
            if (known?.containsAll(ids) == false) added()
            known = ids
        }
    }.distinctUntilChanged()

    private fun addon(row: StudyAdvice.Row) = Addon(
        id = ServerCatalog.addonId(OURS + row.id), name = NAME, version = row.mark, description = null, logo = null,
        baseUrl = ServerCatalog.baseUrl(OURS + row.id), types = listOf(ContentType.SERIES),
        catalogs = listOf(CatalogDescriptor(type = ContentType.SERIES, id = CATALOG, name = row.name, showInHome = true, hasExplicitShowInHome = true)),
        resources = listOf(AddonResource(name = "catalog", types = emptyList(), idPrefixes = null)),
    )

    /** Where somebody has moved rows, Nuvio adds a new one at the end. Ours starts at the top, until it is moved. */
    private suspend fun place(addons: List<Addon>) {
        if (addons.isEmpty()) return
        val order = parts.layout().homeCatalogOrderKeys.first()
        val new = addons.map { catalogRowLegacyKey(it.id, it.catalogs[0].apiType, CATALOG) } - order.toSet()
        if (order.isNotEmpty() && new.isNotEmpty()) parts.layout().setHomeCatalogOrderKeys(new + order)
    }

    /** A row with its titles, or null for one that is not ours. */
    suspend fun row(baseUrl: String, name: String? = null): CatalogRow? {
        val start = ServerCatalog.baseUrl(OURS)
        if (!baseUrl.startsWith(start)) return null
        val id = baseUrl.removePrefix(start)
        val addon = StudyAdvice.rows.value.firstOrNull { it.id == id }?.let(::addon)
        // Until a row has its titles, Nuvio draws it without them. With that the first row is ours from the start, and has the focus.
        val titles = if (addon == null) emptyList() else (StudyAdvice.titles(id, seen(), 30.seconds)["metas"] as JsonArray).map { preview(it as JsonObject) }
        return CatalogRow(
            addonId = ServerCatalog.addonId(OURS + id), addonName = NAME, addonBaseUrl = baseUrl, catalogId = CATALOG,
            catalogName = name ?: addon?.catalogs?.first()?.name.orEmpty(), type = ContentType.SERIES, items = titles, hasMore = false,
        )
    }

    private fun preview(meta: JsonObject): MetaPreview {
        fun text(name: String) = (meta[name] as? JsonPrimitive)?.contentOrNull
        val type = text("type").orEmpty()
        return MetaPreview(
            id = text("id").orEmpty(), type = ContentType.fromString(type), rawType = type, name = text("name").orEmpty(), poster = text("poster"),
            posterShape = PosterShape.POSTER, background = null, logo = null, description = text("description"), releaseInfo = text("releaseInfo"),
            imdbRating = null, genres = emptyList(), nuvigo = text("status")?.removePrefix("· "),
        )
    }

    /** Everything that was watched, the newest first. Nothing of it is recommended. */
    private suspend fun seen(): JsonArray {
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

    companion object {
        private const val NAME = "Nuvigo"
        private const val OURS = "nuvigo-"
        private const val CATALOG = "advice"

        /** Nuvio writes "Series" or "Movie" behind the name of a row. Ours have both. */
        fun mixed(addonId: String) = addonId.startsWith(ServerCatalog.addonId(OURS))
    }
}

// ---- Numbers on the home, next to its first title ----

/** What Nuvio calls the first title on the home, for StudyNumbers. Elsewhere there is none. */
private val LocalFirst = compositionLocalOf<String?> { null }

/** Around Nuvio's home, whatever its layout is. */
@Composable
internal fun StudyHomePage(ui: HomeUiState, modern: ModernHomePresentationState, content: @Composable () -> Unit) {
    val numbers by StudyAdvice.numbers.collectAsState()
    if (numbers != null) LifecycleResumeEffect(Unit) {
        StudyAdvice.look()
        onPauseOrDispose {}
    }
    val upcoming = stringResource(R.string.upcoming_section_title)
    val first = if (numbers.isNullOrEmpty()) null else remember(ui.homeLayout, modern.rows, ui.homeRows, ui.continueWatchingEnabled, ui.continueWatchingItems, ui.upcomingItems) {
        when {
            ui.homeLayout == HomeLayout.MODERN -> modern.rows.list.firstOrNull()?.key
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

/** What the Japanese of a title is like, in the look of the lines above. */
@Composable
internal fun StudyTitle(meta: Meta) {
    val on by StudyAdvice.onTitles.collectAsState()
    if (!on) return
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
