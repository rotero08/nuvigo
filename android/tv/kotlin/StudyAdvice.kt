package com.nuvio.tv.nuvigo

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource

/**
 * What to watch next, how hard the Japanese of each title is, and a few numbers about how far somebody is, for Nuvio's
 * own pages: tv/app/advice.js works them out, the script that every version of Nuvigo has. Nuvio's pages have no page of
 * ours, so the script runs in the JavaScript that Nuvio has for its plugins (StudyScript.kt). Phones have this file, too
 * (mobile/build.py). Each app has `askService`, `adviceCode`, `adviceKept`, `adviceKeep` and `adviceSeen` for it.
 *
 * The settings are in the page of the study tools. It says them whenever they change, and they are kept here for the
 * time without it. Until somebody switches something on, nothing here runs and nobody is asked.
 */
internal object StudyAdvice {
    /** A row of the home with its titles, as an addon would answer. */
    data class Row(val id: String, val name: String, val metas: List<JsonObject>) {
        val titles get() = metas.map { it["id"] }
    }

    /** The line on the page of a title, and where Jiten has more about it. */
    data class Line(val text: String = "", val link: String = "")

    /** The rows as the home is to have them. One stays as it is while somebody may be looking at it. */
    val rows = MutableStateFlow(emptyList<Row>())

    /** False at a start until the rows are there that were kept. */
    val ready = MutableStateFlow(false)

    /** Long and short texts for the home. Null while there are to be none. */
    val numbers = MutableStateFlow<List<Pair<String, String>>?>(null)

    /** What to say about titles, in the words of advice.js. Nothing while that is off. */
    var shows by mutableStateOf(emptySet<String>())
        private set

    /** Whether it also stands below posters. */
    var posters by mutableStateOf(false)
        private set

    private val NOTHING = JsonObject(emptyMap())

    /** A row as the script has it by now. `other` is not yet what the settings ask for. */
    private class Made(val row: Row, val other: Boolean)

    /** What the page has said: `own` has the settings in the words of advice.js, and `rows` the rows with these. */
    private val said = MutableStateFlow(NOTHING)
    private val own get() = said.value["own"] as? JsonObject ?: NOTHING
    private val lines = MutableStateFlow(emptyMap<String, Line>())
    private var next = emptyList<Made>()
    private var seen: JsonArray? = null
    private var gathering: Job? = null
    private var soon: Job? = null
    private var gathered: TimeSource.Monotonic.ValueTimeMark? = null
    private var looked: TimeSource.Monotonic.ValueTimeMark? = null
    private var list = ""

    /** One thing after another, as all of this belongs together. The script itself runs elsewhere. */
    @OptIn(ExperimentalCoroutinesApi::class)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default.limitedParallelism(1))
    private val titles = StudyTitles(scope) { decks -> percents(answer(mapOf("do" to JsonPrimitive("known"), "decks" to JsonArray(decks.map(::JsonPrimitive)), "fresh" to JsonPrimitive(true)))) }

    fun hear(text: String) {
        work {
            val new = Json.parseToJsonElement(text) as JsonObject
            if (new == said.value) return@work
            adviceKeep("settings", text)
            take(new)
        }
    }

    private fun take(new: JsonObject) {
        said.value = new
        numbers.update { old -> if (own.on("numbers")) old.orEmpty() else null }
        val title = own["title"] as? JsonObject
        shows = if (own.on("title")) (title?.get("show") as? JsonArray).orEmpty().map { it.word }.toSet() else emptySet()
        posters = title?.get("posters").word == "true"
        lines.value = emptyMap()
        work {
            looked = null
            look()
            gather(all = true)
        }
        work { begin() }
    }

    // ---- For Nuvio's pages ----

    /** Somebody comes to the home. What is new since the last time is there now, and what they have watched goes. */
    fun look() {
        if (own.isEmpty()) return
        work {
            if (ready.value) show(null)
            if (gathering?.isActive != true && gathered.let { it == null || it.elapsedNow() > 60.seconds }) gather()
        }
        work {
            if (numbers.value == null || looked.let { it != null && it.elapsedNow() < 20.seconds }) return@work
            looked = TimeSource.Monotonic.markNow()
            val request = mapOf("do" to JsonPrimitive("numbers"))
            fun say(answer: JsonObject) = numbers.update { old -> if (old == null) null else answer["parts"].objects.map { it.text("text") to it.text("short") } }
            val now = answer(request)
            say(now)
            if (now.old) say(fresh(request))
        }
    }

    /** What Jiten says about a title, as soon as that is known. While Compose draws, it is drawn again when that changes. */
    fun about(id: String, film: Boolean, name: String, released: String?, vararg more: String?): About? =
        if (shows.isEmpty()) null else runCatching { titles.about(id, film, name, released, more.toList()) }.getOrNull()

    /** What of it somebody wants to see: "1.1 Easy" and "90 %", or for below a poster "Easy 1.1". */
    fun parts(about: About, below: Boolean = false) = listOfNotNull(
        if ("difficulty" in shows) if (below) "${about.level} ${about.number}" else "${about.number} ${about.level}" else null,
        about.known?.takeIf { "known" in shows }?.let { "$it %" },
    )

    /** Whether the page of a title has a line of its own, for what does not stand next to the rating of IMDb. */
    val hasLine get() = (shows - BESIDE).isNotEmpty()

    /** What to say there: at once what is known of it, and after that something new. */
    fun line(title: JsonObject): Flow<Line> = flow {
        val request = mapOf("do" to JsonPrimitive("title"), "title" to title)
        fun line(answer: JsonObject) = Line(answer["parts"].objects.filter { it.text("id") !in BESIDE }.joinToString(" • ") { it.text("text") }, answer.text("link")).also { new ->
            lines.update { all -> (all - title.text("id")).entries.toList().takeLast(50).associate { it.toPair() } + (title.text("id") to new) }
        }
        val now = answer(request)
        emit(line(now))
        if (now.old) emit(line(fresh(request)))
    }

    /** What was said about a title before, so that its page has it from the start. */
    fun before(id: String) = lines.value[id] ?: Line()

    /** A title in the words of the script, and when it was watched. */
    fun title(id: String, more: List<String?>, film: Boolean, name: String, released: String?, at: Long = 0) = JsonObject(
        mapOf(
            "id" to JsonPrimitive(id), "more" to JsonArray(more.filterNotNull().map(::JsonPrimitive)), "film" to JsonPrimitive(film),
            "name" to JsonPrimitive(name), "year" to JsonPrimitive(released.orEmpty().take(4).toIntOrNull() ?: 0), "at" to JsonPrimitive(at),
        ),
    )

    // ---- Rows ----

    /**
     * Reads the rows as they are known by now, and has new ones made for those that are old. After a change of the
     * settings `all` of them are shown at once, and otherwise only those that were not yet right.
     */
    private fun gather(all: Boolean = false) {
        gathering?.cancel()
        soon?.cancel()
        gathering = work {
            gathered = TimeSource.Monotonic.markNow()
            if (said.value["rows"].objects.isEmpty()) return@work learn(NOTHING, true)
            val watched = scope.async { quietly { adviceSeen() } }
            // At a start the rows of the last time do not wait long for that.
            if (seen == null && withTimeoutOrNull(1_000) { watched.await() } == null) learn(answer(rows()), true)
            seen = watched.await() ?: seen ?: JsonArray(emptyList())
            val now = answer(rows())
            learn(now, all)
            if (now.old) learn(fresh(rows()), false)
        }
    }

    private fun rows() = mapOf("do" to JsonPrimitive("rows"), "seen" to (seen ?: JsonArray(emptyList())))

    private fun learn(answer: JsonObject, all: Boolean) {
        val waited = next.filter { it.other }.map { it.row.id }.toSet()
        next = answer["rows"].objects.map { Made(Row(it.text("id"), it.text("name"), it["metas"].objects), it["other"].word == "true") }
        show(if (all || !ready.value) null else waited)
        ready.value = true
    }

    /** All of them as they are now, or only some while the others stay as they were. With the same titles nothing moves, and they may have their descriptions now. */
    private fun show(ids: Set<String>?) = rows.update { before ->
        next.map { made ->
            val old = before.find { it.id == made.row.id }
            if (ids == null || old == null || old.metas.isEmpty() || old.id in ids || old.titles == made.row.titles) made.row else old
        }
    }

    /** The script has kept something. A row that somebody waits for is ready long before all of them are. */
    fun kept(name: String) {
        if (name.startsWith("row.")) work {
            if (next.none { it.other && "row.${it.row.id}" == name }) return@work
            soon?.cancel()
            soon = work {
                delay(120)
                learn(answer(rows()), false)
            }
        }
    }

    // ---- Titles ----

    /** What was kept is there at once: the list of all titles, and how much of them somebody knows. */
    private suspend fun begin() {
        if (shows.isEmpty()) return titles.of(null)
        load()
        titles.of(if ("known" in shows) percents(answer(mapOf("do" to JsonPrimitive("known")))) else null)
        val request = mapOf("do" to JsonPrimitive("list"))
        if (answer(request).old) fresh(request)
        load()
    }

    private suspend fun load() {
        val now = withContext(Dispatchers.Default) { adviceKept("list") }
        if (now.isEmpty() || now == list) return
        withContext(Dispatchers.Default) { titles.load(now) }
        list = now
    }

    private fun percents(answer: JsonObject) = (answer["known"] as? JsonObject).orEmpty().entries.associate { (deck, percent) -> deck.toInt() to percent.word.toInt() }

    // ---- Asking the script ----

    /** What stands next to the rating of IMDb. */
    private val BESIDE = setOf("difficulty", "known")

    private val JsonObject.old get() = (this["old"] as? JsonPrimitive)?.contentOrNull == "true"

    private suspend fun answer(request: Map<String, JsonElement>): JsonObject = quietly {
        val question = JsonObject(request + ("own" to own)).toString()
        val answer = withContext(Dispatchers.Default) {
            withTimeoutOrNull(180.seconds) { studyScript(adviceCode(), question, ::askAll) }
        }
        answer?.let(Json::parseToJsonElement) as? JsonObject
    } ?: NOTHING

    /** A new answer, for whoever was told that the kept one is old. One after another for each kind of question. */
    private suspend fun fresh(request: Map<String, JsonElement>): JsonObject = turns.getValue(request["do"].word).withLock {
        // Somebody else may have done it in the meantime.
        val now = answer(request)
        if (now.old) answer(request + ("fresh" to JsonPrimitive(true))) else now
    }
    private val turns = listOf("rows", "numbers", "title", "list").associateWith { Mutex() }

    /** Several questions for the services at once, each `{ url, method, headers, body }`. */
    private suspend fun askAll(all: String): String = coroutineScope {
        val some = Semaphore(6)
        val answers = Json.parseToJsonElement(all).objects.map { question ->
            async {
                some.withPermit {
                    quietly {
                        val headers = (question["headers"] as? JsonObject).orEmpty().mapValues { it.value.word }
                        withTimeoutOrNull(20.seconds) { askService(question.text("url"), question.text("method"), headers, question.text("body")) }
                    }
                }
            }
        }.awaitAll()
        JsonArray(answers.map { JsonObject(mapOf("status" to JsonPrimitive(it?.first ?: 0), "text" to JsonPrimitive(it?.second.orEmpty()))) }).toString()
    }

    private fun work(does: suspend () -> Unit) = scope.launch { quietly(does) }

    private fun JsonObject.on(name: String) = ((this[name] as? JsonObject)?.get("on") as? JsonPrimitive)?.contentOrNull == "true"
    private val JsonElement?.word get() = (this as? JsonPrimitive)?.contentOrNull.orEmpty()
    private fun JsonObject.text(name: String) = this[name].word
    private val JsonElement?.objects: List<JsonObject> get() = (this as? JsonArray).orEmpty().filterIsInstance<JsonObject>()

    // ---- The start. This is the last thing here, because it needs everything above. ----

    /** Whether everybody sees what is written here. */
    private var there by mutableStateOf(false)

    init {
        // Often it is Compose that asks first, in the middle of drawing. All of this is then new for that drawing alone, and
        // at its end the empty values from here can cover what was written elsewhere meanwhile, without any error. This one
        // is written as a part of the drawing. So once others see it, the drawing is done. One that is given up never ends.
        runCatching { there = true }
        work {
            withTimeoutOrNull(10.seconds) { while (!runCatching { there }.getOrDefault(false)) delay(10) }
            take(runCatching { Json.parseToJsonElement(adviceKept("settings")) as JsonObject }.getOrDefault(NOTHING))
        }
    }
}
