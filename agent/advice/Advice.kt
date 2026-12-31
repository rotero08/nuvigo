@file:JvmName("Advice")

package study.advice

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerIcon
import androidx.compose.ui.input.pointer.pointerHoverIcon
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.nuvio.app.core.poster.CustomPosterScreen
import com.nuvio.app.core.poster.CustomPosterUrlRepository
import com.nuvio.app.core.poster.withCustomPosterUrls
import com.nuvio.app.core.ui.NuvioTokens
import com.nuvio.app.core.ui.NuvioViewAllPillSize
import com.nuvio.app.core.ui.ScreenActivityEffect
import com.nuvio.app.core.ui.nuvio
import com.nuvio.app.features.addons.AddonRepository
import com.nuvio.app.features.addons.ManagedAddon
import com.nuvio.app.features.addons.enabledAddons
import com.nuvio.app.features.catalog.CatalogTarget
import com.nuvio.app.features.details.MetaDetails
import com.nuvio.app.features.home.HomeCatalogDefinition
import com.nuvio.app.features.home.HomeCatalogParser
import com.nuvio.app.features.home.HomeCatalogSection
import com.nuvio.app.features.home.HomeCatalogSettingsRepository
import com.nuvio.app.features.home.HomeRepository
import com.nuvio.app.features.home.MetaPreview
import com.nuvio.app.features.home.SyncHomeCatalogPayload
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
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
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
import study.home.Loaded

/*
 * What to watch next, how hard the Japanese of each title is, and a few numbers about how far somebody is, on Nuvio's
 * own pages. The program knows them (src/advice.rs). Its recommendations are rows of Nuvio's home like those of an addon,
 * so Nuvio's settings for the home can move, rename and hide them.
 *
 * Nuvio calls the functions here that are not private (AdviceTransformer.java). While everything is off, they pass on
 * what they get.
 */

/** The parts of the home that begin with a title. */
private val TITLED = setOf<Any?>("continue_watching", "catalog", "collection")

/** Titles that the program hears of. Nothing is recommended that somebody has watched, so it is more than anybody has. */
private const val SEEN = 5_000

/** Titles in a row of the home. The others are on the page of the row. */
private const val SHOWN = 64

private val JsonElement?.text: String get() = (this as? JsonPrimitive)?.contentOrNull.orEmpty()
private val JsonElement?.objects: List<JsonObject> get() = (this as? JsonArray).orEmpty().filterIsInstance<JsonObject>()

private class Row(json: JsonObject) {
    val key = STUDY_ROW + json["id"].text
    val id = json["id"].text
    val name = json["name"].text
    val address = json["address"].text

    /** How often something better has come since the program started. */
    val made = json["made"].text
}

/** What the program has said. */
private object Known {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val turn = Mutex()

    @Volatile private var rows = emptyList<Row>()

    /** The rows that Nuvio's home has, and how new they are, from when it asked for the first time. */
    @Volatile private var given: Map<String, String>? = null
    private var renewal: Job? = null
    private var history: Job? = null

    /** Whether the home shows numbers, also when none are known yet. */
    var counts by mutableStateOf(false)
        private set
    var numbers by mutableStateOf(emptyList<Pair<String, String>>())
        private set

    /** What to say about titles. Nothing while that is off. */
    var shows by mutableStateOf(emptySet<String>())
        private set
    var posters by mutableStateOf(false)
        private set
    val titles = StudyTitles(scope) { decks -> percents(ask("known", "decks" to JsonArray(decks.map(::JsonPrimitive)), seconds = 100)) }
    private var list = ""
    private var account = ""

    /** The lines of the last titles, so that a page has it at once when it is opened again. */
    val lines = object : LinkedHashMap<String, String>() {
        override fun removeEldestEntry(eldest: Map.Entry<String, String>) = size > 50
    }

    /** Whether everybody sees what is written here. See the end of StudyAdvice.kt, which has the same. */
    private var there by mutableStateOf(false)

    @Volatile private var last: JsonObject? = null

    init {
        runCatching { there = true }
        Advice.listen { said -> guard { hear(Json.parseToJsonElement(said) as JsonObject) } }
    }

    /** When Compose asks for this first, what others write before it has drawn can be lost. What comes in that moment waits. */
    private fun hear(state: JsonObject) {
        last = state
        if (seen()) return take(state)
        work {
            withTimeoutOrNull(10_000) { while (!seen()) delay(10) }
            if (last === state) take(state)
        }
    }

    private fun seen() = runCatching { there }.getOrDefault(false)

    private fun take(state: JsonObject) {
        rows = state["rows"].objects.map(::Row)
        counts = (state["numbers"] ?: JsonNull) != JsonNull
        numbers = state["numbers"].objects.map { it["text"].text to it["short"].text }
        val about = state["titles"] as? JsonObject
        shows = (about?.get("show") as? JsonArray).orEmpty().map { it.text }.toSet()
        posters = about?.get("posters").text == "true"
        if (about != null && state["list"].text.let { it.isNotEmpty() && it != list }) {
            list = state["list"].text
            work { Advice.ask("""{"do":"list"}""", 20)?.let(titles::load) }
        }
        if (about != null && account != "${about["of"].text} $shows") {
            account = "${about["of"].text} $shows"
            work { titles.of(if ("known" in shows) percents(ask("known", seconds = 10)) else null) }
        }
        renewal?.cancel()
        renewal = work {
            // Several rows can come at once.
            delay(150)
            if (given.let { it != null && it != made() }) renew()
        }
        if (rows.isEmpty()) {
            history?.cancel()
        } else if (history?.isActive != true) {
            history = work { followHistory() }
        }
    }

    private fun made() = rows.associate { it.key to it.made }
    private fun percents(said: JsonObject?) = (said?.get("known") as? JsonObject).orEmpty().entries.associate { (deck, percent) -> deck.toInt() to percent.text.toInt() }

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
        if (given == null) {
            // They are there at once, also when Nuvio waits for others.
            given = emptyMap()
            if (Loaded.works) work { renew() } else given = made()
        }
        if (ours.isEmpty()) return emptyList()
        // Nuvio asks from several threads, and none may go on with rows that another one is still putting in their place.
        synchronized(this) { studyPlace(ours.map { it.key }) }
        return ours.map {
            HomeCatalogDefinition(
                key = it.key, defaultTitle = it.name, catalogName = it.name, addonName = "Nuvigo", manifestUrl = it.address,
                type = "series", catalogId = "nuvigo", supportsPagination = false, descriptorSignature = "1",
            )
        }
    }

    /** Has Nuvio's home show the rows as they are now, at once and without asking all addons again. */
    private suspend fun renew() = turn.withLock {
        val (ours, now) = rows to made()
        val before = given.orEmpty()
        val addons = AddonRepository.uiState.value.addons.enabledAddons()
        val definitions = buildHomeCatalogDefinitions(addons)
        // Nuvio compares the addons with those of the last time, and does nothing if they are the same.
        if (before.isNotEmpty() && before.keys != now.keys) HomeCatalogSettingsRepository.syncCatalogs(addons + ManagedAddon("nuvigo:${now.keys}"), definitions)
        val sections = definitions.mapNotNull { definition ->
            val row = ours.find { it.key == definition.key && before[it.key] != it.made } ?: return@mapNotNull null
            definition.cacheKey to section(definition, Advice.ask(JsonObject(mapOf("do" to JsonPrimitive("row"), "id" to JsonPrimitive(row.id))).toString(), 20) ?: return@mapNotNull null)
        }.toMap()
        given = now
        if (Loaded.works) work { Loaded.show(sections) } else HomeRepository.refresh(addons, definitions = definitions)
    }

    /** A row, as Nuvio makes one of what an addon answers. */
    private fun section(definition: HomeCatalogDefinition, said: String): HomeCatalogSection {
        CustomPosterUrlRepository.ensureLoaded()
        val pattern = CustomPosterUrlRepository.patternForScreen(CustomPosterScreen.HOME)
        val found = HomeCatalogParser.parseCatalogResponse(said, SHOWN)
        return HomeCatalogSection(
            key = definition.key, title = definition.defaultTitle, subtitle = definition.addonName, addonName = definition.addonName,
            target = CatalogTarget.Addon(manifestUrl = definition.manifestUrl, contentType = definition.type, catalogId = definition.catalogId, genre = null, supportsPagination = false),
            items = if (pattern.isNotBlank()) found.items.withCustomPosterUrls(pattern) else found.items, availableItemCount = found.rawItemCount, hasMore = false,
        )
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

/** Gets the order of the rows from the account, and answers with the one that has ours in it. */
internal fun order(theirs: SyncHomeCatalogPayload): SyncHomeCatalogPayload {
    var all = theirs
    if (!Advice.broken) guard { all = studyOrder(theirs) }
    return all
}

// ---- How hard a title is ----

/** Jiten's own colour, and a lighter one for text on dark pictures. */
private val PURPLE = Color(0xFF9333EA)
private val LIGHT = Color(0xFFC893FF)

private fun about(id: String, type: String, name: String, released: String?, imdb: String? = null): About? {
    if (Advice.broken || Known.shows.isEmpty()) return null
    var found: About? = null
    guard { found = Known.titles.about(id, type == "movie", name, released, listOf(imdb)) }
    return found
}

/** "1.1 Easy" and "90 %", as far as somebody wants to see them. */
private fun About.parts(word: Boolean) = listOfNotNull(
    if ("difficulty" in Known.shows) if (word) "$level $number" else "$number $level" else null,
    known?.takeIf { "known" in Known.shows }?.let { "$it %" },
)

/** What stands below a poster: the year, and what Jiten says. Nuvio saves the year with a title, so this is only for the screen. */
internal fun below(item: MetaPreview): String? {
    val said = about(item.id, item.type, item.name, item.releaseInfo)?.takeIf { Known.posters }?.parts(true).orEmpty()
    return if (said.isEmpty()) item.releaseInfo else (listOfNotNull(item.releaseInfo?.takeIf { it.isNotBlank() }) + said).joinToString(" · ")
}

/** The line with the rating of IMDb in the preview of a poster. */
internal fun preview(line: String, item: MetaPreview): String {
    val said = about(item.id, item.type, item.name, item.releaseInfo)?.parts(false).orEmpty()
    return if (said.isEmpty()) line else "$line • Jiten ${said.joinToString(" • ")}"
}

/** Jiten's difficulty, in the look of the rating of IMDb. */
@Composable
private fun Rating(about: About, style: TextStyle, modifier: Modifier = Modifier) {
    val said = about.parts(false)
    if (said.isEmpty()) return
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(34.dp, 16.dp).background(PURPLE, RoundedCornerShape(3.dp)), Alignment.Center) {
            Text("Jiten", color = Color.White, fontSize = 10.5.sp, lineHeight = 12.sp, fontWeight = FontWeight.ExtraBold, letterSpacing = 0.2.sp, maxLines = 1, softWrap = false)
        }
        Spacer(Modifier.width(5.dp))
        Text(said.joinToString(" · "), color = LIGHT, maxLines = 1, softWrap = false, style = style)
    }
}

/**
 * At the end of the two rows that say something about the large title of the home. The rating of IMDb is in the second one
 * whenever there is one, and Jiten is next to it. `showsImdb` and `showsOthers` are Nuvio's settings for ratings.
 */
@Composable
internal fun rating(item: MetaPreview, showsImdb: Boolean, showsOthers: Boolean, second: Boolean) {
    val about = about(item.id, item.type, item.name, item.releaseInfo) ?: return
    val series = item.type.trim().lowercase().let { it == "series" || it == "tv" }
    val badges = !item.ageRating.isNullOrBlank() || !item.status.isNullOrBlank()
    val imdb = showsImdb && !(showsOthers && item.externalRatings.isNotEmpty()) && (item.imdbRating?.trim()?.toDoubleOrNull() ?: 0.0) > 0
    if (second != (badges || !item.language.isNullOrBlank() || (imdb && series)) || about.parts(false).isEmpty()) return
    Box(Modifier.size(4.dp).background(MaterialTheme.colorScheme.onBackground.copy(alpha = 0.7f), CircleShape))
    Rating(about, MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold))
}

/** At the end of the row with the year and the rating of IMDb on the page of a title. A click opens it at Jiten. */
@Composable
internal fun rating(meta: MetaDetails) {
    val about = about(meta.id, meta.type, meta.name, meta.releaseInfo, meta.imdbId) ?: return
    Rating(about, MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.Bold, letterSpacing = 0.sp), opens(about))
}

/** Not something that a controller can stop at, because the way through the page stays Nuvio's. */
private fun opens(about: About) = Modifier.pointerHoverIcon(PointerIcon.Hand).pointerInput(about.deck) {
    detectTapGestures { Known.work { Known.ask("open", "link" to JsonPrimitive(about.link), seconds = 5) } }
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

/** What else there is to say about the Japanese of a title, in the look of the line with its genres. Narrow pages have the difficulty here, too. */
@Composable
internal fun title(meta: MetaDetails, apart: Boolean) {
    if (Known.shows.isEmpty()) return
    var line by remember(meta.id) { mutableStateOf(synchronized(Known.lines) { Known.lines[meta.id] }) }
    val more = (Known.shows - setOf("difficulty", "known")).isNotEmpty()
    if (more) LaunchedEffect(meta.id) {
        guard {
            val title = Known.title(0, meta.id, meta.imdbId, meta.type, meta.name, meta.releaseInfo).second
            for (wait in listOf(false, true)) {
                val said = Known.ask("title", "title" to title, "wait" to JsonPrimitive(wait), seconds = if (wait) 60 else 5) ?: break
                line = said["parts"].objects.filter { it["id"].text !in setOf("difficulty", "known") }.joinToString(" • ") { it["text"].text }.also { synchronized(Known.lines) { Known.lines[meta.id] = it } }
                if (said["old"].text != "true") break
            }
        }
    }
    val about = about(meta.id, meta.type, meta.name, meta.releaseInfo, meta.imdbId)
    val said = line?.takeIf { more && it.isNotEmpty() }
    if (said == null && (apart || about == null)) return
    if (apart) Spacer(Modifier.height(NuvioTokens.Space.s12))
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        if (!apart && about != null) Rating(about, MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold, letterSpacing = 0.sp), opens(about))
        if (said != null) Text(
            said,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.bodyMedium.copy(fontSize = NuvioTokens.Type.bodyMd, fontWeight = FontWeight.SemiBold, letterSpacing = NuvioTokens.LetterSpacing.none),
        )
    }
}
