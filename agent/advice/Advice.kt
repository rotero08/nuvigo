@file:JvmName("Advice")

package study.advice

import androidx.compose.foundation.gestures.detectTapGestures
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerIcon
import androidx.compose.ui.input.pointer.pointerHoverIcon
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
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
import com.nuvio.app.features.home.buildHomeCatalogDefinitions
import com.nuvio.app.features.watched.WatchedRepository
import com.nuvio.app.features.watchprogress.WatchProgressRepository
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import study.agent.Advice

/*
 * What to watch next, and a few numbers about how far somebody is, on Nuvio's own pages. The program knows them
 * (src/advice.rs). Its recommendations are rows of Nuvio's home like those of an addon, so Nuvio's settings for the
 * home can move, rename and hide them.
 *
 * Nuvio calls the functions here that are not private (AdviceTransformer.java). While everything is off, they pass on
 * what they get.
 */

/**
 * Nuvio keeps rows with this start to itself. All others go to the account, and from there to other devices. When Nuvio
 * takes the order of the rows from the account, it only keeps the place of others if their names have three colons.
 */
private const val KEY = "server:nuvigo:row:"

/** The parts of the home that begin with a title. */
private val TITLED = setOf<Any?>("continue_watching", "catalog", "collection")

/** Titles that the program hears of. Nothing is recommended that somebody has watched, so it is more than anybody has. */
private const val SEEN = 5_000

private val JsonElement?.text: String get() = (this as? JsonPrimitive)?.contentOrNull.orEmpty()
private val JsonElement?.objects: List<JsonObject> get() = (this as? JsonArray).orEmpty().filterIsInstance<JsonObject>()

private class Row(json: JsonObject) {
    val key = KEY + json["id"].text
    val name = json["name"].text

    /** Another one for a row that Nuvio has to load anew. */
    val mark = json["mark"].text
    val address = json["address"].text
}

private class Line(val text: String, val link: String)

/** What the program has said. */
private object Known {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @Volatile private var rows = emptyList<Row>()

    /** The marks of the rows that Nuvio has, from when it asked for the first time. */
    @Volatile private var given: List<String>? = null
    private var renewal: Job? = null
    private var history: Job? = null
    private val placing = mutableSetOf<String>()

    /** Whether the home shows numbers, also when none are known yet. */
    var counts by mutableStateOf(false)
        private set
    var numbers by mutableStateOf(emptyList<Pair<String, String>>())
        private set
    var titles by mutableStateOf(false)
        private set

    /** The lines of the last titles, so that a page has it at once when it is opened again. */
    val lines = object : LinkedHashMap<String, Line>() {
        override fun removeEldestEntry(eldest: Map.Entry<String, Line>) = size > 50
    }

    init {
        Advice.listen { said -> guard { take(Json.parseToJsonElement(said) as JsonObject) } }
    }

    private fun take(state: JsonObject) {
        rows = state["rows"].objects.map(::Row)
        counts = (state["numbers"] ?: JsonNull) != JsonNull
        numbers = state["numbers"].objects.map { it["text"].text to it["short"].text }
        titles = state["titles"].text == "true"
        renewal?.cancel()
        renewal = work {
            // Somebody may be going through the settings.
            delay(1_000)
            if (given.let { it != null && it != marks() }) renew()
        }
        if (rows.isEmpty()) {
            history?.cancel()
        } else if (history?.isActive != true) {
            history = work { followHistory() }
        }
    }

    private fun marks() = rows.map { it.mark }

    fun work(what: suspend () -> Unit) = scope.launch {
        try {
            what()
        } catch (t: Throwable) {
            if (t is CancellationException) throw t
            Advice.failed(t)
        }
    }

    fun definitions(): List<HomeCatalogDefinition> {
        val ours = rows
        given = ours.map { it.mark }
        if (ours.isEmpty()) return emptyList()
        val known = HomeCatalogSettingsRepository.snapshot().preferences
        val new = synchronized(placing) { ours.map { it.key }.filter { it !in known && placing.add(it) } }
        if (new.isNotEmpty()) work { place(new) }
        return ours.map {
            HomeCatalogDefinition(
                key = it.key, defaultTitle = it.name, catalogName = it.name, addonName = "Nuvigo", manifestUrl = it.address,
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
        synchronized(placing) { placing -= new.toSet() }
    }

    private fun moveToTop(new: List<String>) {
        val settings = HomeCatalogSettingsRepository
        for (key in new.reversed()) settings.uiState.value.items.firstOrNull { !it.isPinnedToTop }?.let { settings.moveByKey(key, it.key) }
    }

    /** Nuvio takes two rows for the wide pictures at the top. Ours only have posters, so two others do it. */
    private fun leaveWidePictures(new: List<String>) {
        val settings = HomeCatalogSettingsRepository
        val wide = settings.uiState.value.items.filter { it.key in new && it.heroSourceEnabled }
        wide.forEach { settings.setHeroSourceEnabled(it.key, false) }
        settings.uiState.value.items.filter { it.key !in new && !it.isCollection && !it.heroSourceEnabled }.take(wide.size).forEach { settings.setHeroSourceEnabled(it.key, true) }
    }

    /** Has Nuvio make its home again, with the rows as they are now. */
    private suspend fun renew() {
        val addons = AddonRepository.uiState.value.addons.enabledAddons()
        val definitions = buildHomeCatalogDefinitions(addons)
        // Nuvio compares the addons with those of the last time, and does nothing if they are the same.
        HomeCatalogSettingsRepository.syncCatalogs(addons + ManagedAddon("nuvigo:${marks()}"), definitions)
        HomeRepository.refresh(addons, definitions = definitions)
    }

    /** Tells the program what was watched, the newest first. */
    private suspend fun followHistory() {
        var before: JsonArray? = null
        combine(WatchProgressRepository.uiState, WatchedRepository.uiState) { started, done -> started to done }.collectLatest { (started, done) ->
            delay(3_000)
            val all = started.entries.map { title(it.lastUpdatedEpochMs, it.parentMetaId, null, it.parentMetaType, it.title, null) } +
                done.items.map { title(it.markedAtEpochMs, it.id, null, it.type, it.name, it.releaseInfo) }
            val newest = JsonArray(all.sortedByDescending { it.first }.map { it.second }.distinctBy { it["id"] }.take(SEEN))
            if (newest != before && (newest.isNotEmpty() || done.isLoaded) && ask("seen", "titles" to newest, seconds = 10) != null) before = newest
        }
    }

    /** A title in the words of tv/app/advice.js, and when it was watched. */
    fun title(at: Long, id: String, imdb: String?, type: String, name: String, released: String?) = at to JsonObject(
        mapOf(
            "id" to JsonPrimitive(id), "more" to JsonArray(listOfNotNull(imdb?.let(::JsonPrimitive))), "film" to JsonPrimitive(type == "movie"),
            "name" to JsonPrimitive(name), "year" to JsonPrimitive(released.orEmpty().take(4).toIntOrNull() ?: 0), "at" to JsonPrimitive(at),
        ),
    )

    /** Asks the program for something. Without an answer it is null. */
    suspend fun ask(what: String, vararg more: Pair<String, JsonElement>, seconds: Int): JsonObject? = withContext(Dispatchers.IO) {
        Advice.ask(JsonObject(mapOf("do" to JsonPrimitive(what), *more)).toString(), seconds)?.let { Json.parseToJsonElement(it) as? JsonObject }
    }
}

/** Does something that is not worth a broken page. */
private inline fun guard(what: () -> Unit) = try {
    what()
} catch (t: Throwable) {
    if (t is CancellationException) throw t
    Advice.failed(t)
}

/** Gets the rows that Nuvio's home can have, and answers with ours before them. */
internal fun rows(theirs: List<HomeCatalogDefinition>): List<HomeCatalogDefinition> {
    var all = theirs
    if (!Advice.broken) guard { all = Known.definitions() + theirs }
    return all
}

/**
 * The line below a poster, which says more than the year in our rows. For Nuvio, what we say there is the status of a title: it saves the
 * year with a title, in the library and in the account, and the status nowhere.
 */
internal fun below(item: MetaPreview): String? {
    val said = item.status?.takeIf { it.startsWith("· ") } ?: return item.releaseInfo
    return if (item.releaseInfo == null) said.drop(2) else "${item.releaseInfo} $said"
}

// ---- Numbers ----

/** True in the first row of the home. */
private val LocalFirst = compositionLocalOf { false }

/** Gets what draws the home. If there are numbers to show, its first row is told. */
internal fun home(content: (LazyListScope) -> Unit): (LazyListScope) -> Unit = if (Known.counts) Home(content) else content

/** The same for the same content, so that Compose draws nothing again that has not changed. */
private class Home(private val content: (LazyListScope) -> Unit) : (LazyListScope) -> Unit {
    override fun invoke(list: LazyListScope) = content(First(list))
    override fun equals(other: Any?) = other is Home && other.content === content
    override fun hashCode() = System.identityHashCode(content)
}

private class First(private val list: LazyListScope) : LazyListScope by list {
    private var found = false

    override fun item(key: Any?, contentType: Any?, content: @Composable LazyItemScope.() -> Unit) {
        if (found || contentType !in TITLED) return list.item(key, contentType, content)
        found = true
        list.item(key, contentType) { CompositionLocalProvider(LocalFirst provides true) { content() } }
    }
}

/** Between the title of a row and the button at its end, which is invisible when there is nothing more to see. */
@Composable
internal fun numbers(more: (() -> Unit)?, size: NuvioViewAllPillSize) {
    if (!LocalFirst.current) return
    ScreenActivityEffect { visible -> if (visible) guard { Known.ask("home", seconds = 5) } }
    val all = Known.numbers
    if (all.isEmpty()) return
    val width = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() }
    // The title of the row needs some of it, too.
    val room = minOf(width / 2, width - 300.dp)
    if (room < 60.dp) return
    val roomy = width > 420.dp + 120.dp * all.size
    val button = if (size == NuvioViewAllPillSize.Compact) NuvioTokens.Space.s32 else NuvioTokens.Space.s40
    Text(
        all.joinToString("  ·  ") { (long, short) -> if (roomy) long else short },
        Modifier.widthIn(max = room).offset(x = if (more == null) button + MaterialTheme.nuvio.spacing.controlGap else 0.dp),
        color = MaterialTheme.nuvio.colors.textMuted,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        style = MaterialTheme.typography.bodyMedium,
    )
}

// ---- The page of a title ----

/** The line about the Japanese of a title, in the look of the line with its genres. A click opens it at Jiten. */
@Composable
internal fun title(meta: MetaDetails, apart: Boolean) {
    if (!Known.titles) return
    var line by remember(meta.id) { mutableStateOf(synchronized(Known.lines) { Known.lines[meta.id] }) }
    LaunchedEffect(meta.id) {
        guard {
            val title = Known.title(0, meta.id, meta.imdbId, meta.type, meta.name, meta.releaseInfo).second
            for (wait in listOf(false, true)) {
                val said = Known.ask("title", "title" to title, "wait" to JsonPrimitive(wait), seconds = if (wait) 60 else 5) ?: break
                line = Line(said["parts"].objects.joinToString(" • ") { it["text"].text }, said["link"].text).also { synchronized(Known.lines) { Known.lines[meta.id] = it } }
                if (said["old"].text != "true") break
            }
        }
    }
    val said = line?.takeIf { it.text.isNotEmpty() } ?: return
    if (apart) Spacer(Modifier.height(NuvioTokens.Space.s12))
    val opens = if (said.link.isEmpty()) Modifier else Modifier.pointerHoverIcon(PointerIcon.Hand).pointerInput(said.link) {
        // Not something that a controller can stop at, because the way through the page stays Nuvio's.
        detectTapGestures { Known.work { Known.ask("open", "link" to JsonPrimitive(said.link), seconds = 5) } }
    }
    Text(
        said.text,
        opens,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        style = MaterialTheme.typography.bodyMedium.copy(fontSize = NuvioTokens.Type.bodyMd, fontWeight = FontWeight.SemiBold, letterSpacing = NuvioTokens.LetterSpacing.none),
    )
}
