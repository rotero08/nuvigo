package com.nuvio.tv.nuvigo

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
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
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource

/**
 * What to watch next, and a few numbers about how far somebody is, for Nuvio's own pages: tv/app/advice.js works them
 * out, the script that every version of Nuvigo has. Nuvio's pages have no page of ours, so the script runs in the
 * JavaScript that Nuvio has for its plugins (StudyScript.kt). Phones have this file, too (mobile/build.py). Each app has
 * `askService`, `adviceCode`, `adviceKept` and `adviceKeep` for it.
 *
 * The settings are in the page of the study tools. It says them whenever they change, and they are kept here for the
 * time without it. Until somebody switches something on, nothing here runs and nobody is asked.
 */
internal object StudyAdvice {
    /** A row of the home. Its mark is another one when Nuvio has to load the row anew. */
    data class Row(val id: String, val name: String, val mark: String)

    /** The line on the page of a title, and where Jiten has more about it. */
    data class Line(val text: String = "", val link: String = "")

    val rows = MutableStateFlow(emptyList<Row>())

    /** Long and short texts for the home. Null while there are to be none. */
    val numbers = MutableStateFlow<List<Pair<String, String>>?>(null)
    val onTitles = MutableStateFlow(false)

    private val NOTHING = JsonObject(emptyMap())

    /** What the page has said: `own` has the settings in the words of advice.js, and `rows` the rows with these. */
    private val said = MutableStateFlow(NOTHING)
    private val own get() = said.value["own"] as? JsonObject ?: NOTHING
    private val lines = MutableStateFlow(emptyMap<String, Line>())
    private val looked = MutableStateFlow<TimeSource.Monotonic.ValueTimeMark?>(null)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    init {
        take(runCatching { Json.parseToJsonElement(adviceKept("settings")) as JsonObject }.getOrDefault(NOTHING))
    }

    fun hear(text: String) {
        val new = Json.parseToJsonElement(text) as JsonObject
        if (new == said.value) return
        adviceKeep("settings", text)
        take(new)
        // The numbers are ready when somebody comes back to the home.
        look()
    }

    private fun take(new: JsonObject) {
        said.value = new
        val settings = JsonObject(own.filterKeys { it != "numbers" }).toString().hashCode()
        rows.value = new["rows"].objects.map { Row(it.text("id"), it.text("name"), "$settings") }
        numbers.update { old -> if (own.on("numbers")) old.orEmpty() else null }
        onTitles.value = own.on("title")
        lines.value = emptyMap()
        looked.value = null
    }

    // ---- For Nuvio's pages ----

    /**
     * The titles of a row, as an addon would answer. `seen` has what was watched, the newest first. The first time there
     * are none, and the services take a moment. It waits as long as `patience` for them, where a row can be late.
     */
    suspend fun titles(id: String, seen: JsonArray, patience: Duration = Duration.ZERO): JsonObject {
        val request = mapOf("do" to JsonPrimitive("row"), "id" to JsonPrimitive(id), "seen" to seen)
        fun titles(answer: JsonObject) = JsonObject(mapOf("metas" to JsonArray(answer["metas"].objects)))
        val now = answer(request)
        if (!now.old) return titles(now)
        val new = scope.async { fresh(request) }
        // A row that is there changes the next time.
        if (now["metas"].objects.isNotEmpty()) return titles(now)
        withTimeoutOrNull(patience) { new.await() }?.let { return titles(it) }
        // The home is there before its row, so it has to load that anew.
        work {
            if (new.await()["metas"].objects.isNotEmpty()) rows.update { all -> all.map { if (it.id == id) it.copy(mark = "${it.mark}+") else it } }
        }
        return titles(now)
    }

    /** Somebody sees the home. */
    fun look() {
        if (numbers.value == null || looked.value.let { it != null && it.elapsedNow() < 20.seconds }) return
        looked.value = TimeSource.Monotonic.markNow()
        val request = mapOf("do" to JsonPrimitive("numbers"))
        fun say(answer: JsonObject) = numbers.update { old -> if (old == null) null else answer["parts"].objects.map { it.text("text") to it.text("short") } }
        work {
            val now = answer(request)
            say(now)
            if (now.old) say(fresh(request))
        }
    }

    /** What to say about a title: at once what is known of it, and after that something new. */
    fun line(title: JsonObject): Flow<Line> = flow {
        val request = mapOf("do" to JsonPrimitive("title"), "title" to title)
        fun line(answer: JsonObject) = Line(answer["parts"].objects.joinToString(" • ") { it.text("text") }, answer.text("link")).also { new ->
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

    // ---- Asking the script ----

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
    private val turns = listOf("row", "numbers", "title").associateWith { Mutex() }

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
}
