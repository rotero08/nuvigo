package study.page

import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.nuvio.app.core.ui.NuvioToastController
import java.net.HttpURLConnection
import java.net.Proxy
import java.net.URI
import kotlin.coroutines.resume
import kotlin.math.abs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.asExecutor
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.put

// The program describes every setting and this page draws what it describes, without knowing a setting by name.
// Nothing here trusts the description: what is missing or odd becomes something harmless, because an exception
// while drawing would close Nuvio's window.

internal val JsonElement?.text: String get() = (this as? JsonPrimitive)?.contentOrNull.orEmpty()
internal val JsonElement?.flag: Boolean? get() = (this as? JsonPrimitive)?.booleanOrNull
internal val JsonElement?.number: Double? get() = (this as? JsonPrimitive)?.doubleOrNull?.takeIf { abs(it) <= 1e9 }
internal val JsonElement?.entries: List<JsonElement> get() = (this as? JsonArray).orEmpty()
internal val JsonElement?.objects: List<JsonObject> get() = entries.filterIsInstance<JsonObject>()
internal val JsonElement?.keys: List<String> get() = (if (this is JsonArray) entries.map { it.text } else listOf(text)).filter { it.isNotBlank() }
private fun JsonObject.textOrNull(name: String): String? = this[name].text.ifBlank { null }

@Immutable
internal class Described(json: JsonObject) {
    val revision = json["revision"].number?.toLong() ?: 0
    private val all = json["pages"].objects.map(::Page)

    /** Those that "Study tools" lists. */
    val pages = all.filter { !it.elsewhere }
    val markers = (json["markers"] as? JsonObject).orEmpty().mapValues { (_, list) -> list.objects.map(::Choice) }
    val jobs = json["jobs"].objects.map(::Job)
    val notices = json["notices"].objects.map(::Notice).filter { it.text.isNotBlank() }

    fun page(id: String) = all.find { it.id == id }
}

@Immutable
internal class Page(json: JsonObject) {
    val id = json["id"].text
    val title = json["title"].text
    val note = json.textOrNull("note")
    val icon = json["icon"].text
    val elsewhere = json["elsewhere"].flag == true
    val groups = json["groups"].objects.map { Group(it["id"].text, it["title"].text, it.textOrNull("note"), it["items"].objects.map(::Item)) }
}

@Immutable
internal class Group(val id: String, val title: String, val note: String?, val items: List<Item>)

@Immutable
internal class Choice(json: JsonObject) {
    val value = json["value"].text
    val title = json["title"].text.ifEmpty { value }
    val note = json.textOrNull("note")
}

@Immutable
internal class Job(json: JsonObject) {
    val title = json["title"].text
    val progress = json["progress"].number?.toFloat()?.coerceIn(0f, 1f)
}

@Immutable
internal class Notice(json: JsonObject) {
    val level = json["level"].text.takeIf { it == "error" || it == "warning" }
    val text = json["text"].text
}

/** One setting, action or line of information. What only one kind has is read from [json] where it is drawn. */
@Immutable
internal class Item(val json: JsonObject) {
    val id = json["id"].text
    val kind = json["kind"].text
    val title = json["title"].text
    val note = json.textOrNull("note")
    val warning = json.textOrNull("warning")
    val enabled = json["enabled"].flag != false
    val changed = json["changed"].flag == true
    val value = json["value"] ?: JsonNull
    val records = json["records"].objects.map(::Record)
    val add = (json["add"] as? JsonObject)?.let(::Item)
    val choices get() = json["choices"].objects.map(::Choice)

    override fun equals(other: Any?) = other is Item && other.json == json
    override fun hashCode() = json.hashCode()
}

@Immutable
internal class Record(json: JsonObject) {
    val id = json["id"].text
    val title = json["title"].text
    val note = json.textOrNull("note")
    val items = json["items"].objects.map(::Item)
    val main = json.textOrNull("on")?.let { on -> items.find { it.id == on && it.kind == "switch" } }
    val removable = json["removable"].flag == true
    val confirm = json.textOrNull("confirm")
}

private class Answer(val settings: Described? = null, val message: String? = null, val error: String? = null, val silent: Boolean = false)

/** The program that started Nuvio, reached the way the agent reaches it. */
private object Program {
    private val address = System.getenv("STUDY_TOOLS_URL").orEmpty().trimEnd('/') + "/agent/settings"

    suspend fun ask(request: JsonObject, seconds: Int): Answer = suspendCancellableCoroutine { asking ->
        val line = runCatching { URI(address).toURL().openConnection(Proxy.NO_PROXY) as HttpURLConnection }.getOrNull()
        asking.invokeOnCancellation { runCatching { line?.disconnect() } }
        Dispatchers.IO.asExecutor().execute {
            asking.resume(runCatching { exchange(line!!, request, seconds) }.getOrElse { Answer(silent = true) })
        }
    }

    private fun exchange(line: HttpURLConnection, request: JsonObject, seconds: Int): Answer {
        line.requestMethod = "POST"
        line.doOutput = true
        line.connectTimeout = 3_000
        line.readTimeout = seconds * 1_000
        line.setRequestProperty("Content-Type", "application/json")
        line.outputStream.use { it.write(request.toString().encodeToByteArray()) }
        val body = (if (line.responseCode < 400) line.inputStream else line.errorStream).use { it.readBytes().decodeToString() }
        val answer = Json.parseToJsonElement(body) as JsonObject
        return Answer((answer["settings"] as? JsonObject)?.let(::Described), answer.textOrNull("message"), answer.textOrNull("error"))
    }
}

/** What the page knows. There is one, so that the page opens at once with what it knew the last time. */
internal object Settings {
    private class Change(val turn: Int, val value: JsonElement?)

    var described by mutableStateOf<Described?>(null)
        private set

    /** True when the program does not answer. */
    var silent by mutableStateOf(false)
        private set

    /** What is news for the page. Good news can be closed, what is wrong stays until it is right. */
    val notices get() = described?.notices.orEmpty().filter { it.text !in closed }
    private val closed = mutableStateListOf<String>()

    /** What went wrong with a change, by the id of its item. */
    val problems = mutableStateMapOf<String, String>()
    private val changes = mutableStateMapOf<String, Change>()
    private var turn = 0
    private val follower = Mutex()
    private val again = Channel<Unit>(Channel.CONFLATED)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    /** The value to show: a change that is on its way counts already. */
    fun value(item: Item): JsonElement = changes[item.id]?.value ?: item.value
    fun busy(id: String): Boolean = id in changes

    /**
     * Keeps up with the program while the page is visible. Changes made in the file or during a video arrive here too.
     * Of two parts of a page that ask for this, one does it, and the other one goes on when the first is gone.
     */
    suspend fun follow(): Unit = follower.withLock {
        var known: Long? = null
        while (true) {
            val began = System.nanoTime()
            val answer = Program.ask(request("get") { known?.let { put("after", it) } }, seconds = 30)
            answer.settings?.let { take(it); known = it.revision }
            silent = answer.silent
            if (answer.silent || answer.error != null) {
                known = null
                withTimeoutOrNull(3_000) { again.receive() }
            } else if (answer.settings == null && System.nanoTime() - began < 1_000_000_000) {
                delay(1_000)
            }
        }
    }

    fun tryAgain() {
        again.trySend(Unit)
    }

    fun set(item: Item, value: JsonElement, done: (String?) -> Unit = { note(item.id, it) }) =
        send(item.id, request("set") { put("id", item.id); put("value", value) }, value, done)

    fun reset(item: Item, done: (String?) -> Unit) = send(item.id, request("reset") { put("id", item.id) }, done = done)

    fun remove(list: Item, record: Record, done: () -> Unit) =
        send(list.id, request("remove") { put("id", list.id); put("record", record.id) }) { note(list.id, it); if (it == null) done() }

    /** [to] is the place it has afterwards. [done] is called in any case. */
    fun move(list: Item, record: String, to: Int, done: () -> Unit) =
        send(list.id, request("move") { put("id", list.id); put("record", record); put("to", to) }) { note(list.id, it); done() }

    /** Sends what stands in an action, with the text it asked for. */
    fun act(action: Item, value: String? = null, done: (String?) -> Unit = { note(action.id, it) }) {
        val request = action.json["request"] as? JsonObject ?: return
        send(action.id, if (value == null) request else JsonObject(request + ("value" to JsonPrimitive(value))), done = done)
    }

    fun close(notice: Notice) {
        closed += notice.text
    }

    fun note(id: String, problem: String?) {
        if (problem == null) problems.remove(id) else problems[id] = problem
    }

    private fun send(id: String, request: JsonObject, value: JsonElement? = null, done: (String?) -> Unit) {
        val change = Change(++turn, value)
        changes[id] = change
        problems.remove(id)
        scope.launch {
            // Some actions wait for a person, for example in a file dialog.
            val answer = Program.ask(request, seconds = 600)
            answer.settings?.let(::take)
            if (changes[id] === change) changes.remove(id)
            answer.message?.let { NuvioToastController.show(it) }
            done(if (answer.silent) "That did not work, because Nuvigo does not answer." else answer.error)
        }
    }

    /** Answers can overtake each other. */
    private fun take(new: Described) {
        if (new.revision < (described?.revision ?: 0)) return
        described = new
        // The same thing can happen again later.
        closed.retainAll(new.notices.map { it.text })
    }

    private fun request(what: String, more: kotlinx.serialization.json.JsonObjectBuilder.() -> Unit) = buildJsonObject { put("do", what); more() }
}
