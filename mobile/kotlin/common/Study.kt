package com.nuvio.app.nuvigo

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.nuvio.app.features.addons.httpRequestRaw
import com.nuvio.app.features.autosync.AutoSyncSubtitleHttp
import com.nuvio.app.features.player.PlayerSettingsRepository
import com.nuvio.app.features.player.normalizeLanguageCode
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.io.encoding.Base64
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.floatOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put

/**
 * The study tools on phones: a transparent page over the player (StudyOverlay.kt), and the same page in a window of its
 * own for the settings (StudyWindow.kt). This class talks to a page. StudyPage.kt of each system owns the web view and
 * calls everything here on the main thread. Whatever fails here leaves Nuvio as it is.
 */
internal class Study(val settings: Boolean) {
    /** Where fingers belong to the page, in parts of the picture: left, top, right, bottom. */
    data class Zone(val left: Float, val top: Float, val right: Float, val bottom: Float)

    data class State(
        val open: Boolean = false,
        val choosing: Boolean = false,
        /** The page draws the first subtitle, because it is at the top. */
        val first: Boolean = false,
        /** The first subtitle is out of sight until somebody opens its words. */
        val away: Boolean = false,
        /** The player has a button for logging what was watched. */
        val log: Boolean = false,
        val zones: List<Zone> = emptyList(),
    )

    var state by mutableStateOf(State())
        private set
    var loaded by mutableStateOf(false)
        private set

    /** Nothing of Nuvio's own is over the video. */
    var free = false
    var onPlay: (Boolean) -> Unit = {}
    var onSeek: (Long) -> Unit = {}
    var onControls: () -> Unit = {}
    var onBrowser: (String) -> Unit = {}
    var onCopy: (String) -> Unit = {}

    /** An app that the page has opened has sent the user back with one of our links. */
    var onLink: (String) -> Unit = {}

    /** The track of the second subtitle, or an empty name, and its delay in milliseconds. */
    data class Second(val id: String = "", val delay: Long = 0)

    var second = Second()
        private set
    private var files = emptyMap<String, StudyFile>()
    private var reading: Job? = null
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    // ---- What the web view does for us ----

    /** Runs a script in the page. */
    var page: ((String) -> Unit)? = null
    var reloadPage: (() -> Unit)? = null

    init {
        all += this
    }

    fun end() {
        all -= this
        page = null
        reloadPage = null
        change(State())
        scope.cancel()
    }

    /** The settings have changed in the window, and the page over the video reads them when it starts. */
    fun reload() {
        gone()
        reloadPage?.invoke()
    }

    /** The page is not there, for now or for good. */
    fun gone() {
        loaded = false
        change(State())
    }

    // ---- What the page hears ----

    fun run(code: String) {
        if (loaded) page?.invoke("$code;0")
    }

    fun quoted(text: String) = JsonPrimitive(text).toString()

    fun line(text: String) = run("Nuvigo.line(${quoted(text)})")
    fun track(name: String) = run("Nuvigo.track(${quoted(name)})")
    fun clock(ms: Long, playing: Boolean, speed: Float) = run("Nuvigo.clock($ms,$playing,$speed)")
    fun open(page: String) = run("Nuvigo.settings(${quoted(page)})")
    fun video(about: String) = run("Nuvigo.video($about)")
    fun secondLine(text: String) = run("Nuvigo.second(${quoted(text)})")
    fun covered(on: Boolean) = run("Nuvigo.covered($on)")
    fun anilist(token: String) = run("Nuvigo.anilist(${quoted(token)})")
    fun back() = run("Nuvigo.key($BACK,true,false);Nuvigo.key($BACK,false,false)")

    /** Sizes are parts of the height of the picture. */
    fun look(size: Float, bottom: Float, color: Int, bold: Boolean) {
        val hex = (color and 0xFFFFFF).toString(16).padStart(6, '0')
        run("Nuvigo.look({size:$size,bottom:$bottom,color:'#$hex',bold:$bold})")
    }

    /** The tracks that a second subtitle can be, and the first one. `addons` are the files behind those of addons. */
    fun tracks(video: String, list: JsonArray, addons: Map<String, StudyFile>) {
        files = addons
        run("Nuvigo.tracks(${quoted(video)},$list)")
    }

    private fun choose(next: Second) {
        val same = next.id == second.id
        second = next
        if (same) return
        reading?.cancel()
        val file = files[next.id] ?: return
        reading = scope.launch {
            val lines = quietly { withContext(Dispatchers.Default) { StudyLines.put(next.id, file.read()) } } ?: 0
            if (lines == 0) run("Nuvigo.secondFailed(${quoted(next.id)})")
        }
    }

    // ---- Fingers ----

    /** Whether a finger that goes down here is for the page. */
    fun takes(x: Float, y: Float): Boolean {
        if (!loaded || settings || StudyWindow.page != null || !(free || state.open)) return false
        return state.open || state.zones.any { x >= it.left && x <= it.right && y >= it.top && y <= it.bottom }
    }

    fun touch(kind: String, x: Float, y: Float) = run("Nuvigo.touch('$kind',$x,$y)")

    // ---- What the page says ----

    private fun change(next: State) {
        state = next
        if (!settings) open = next.open
    }

    fun hear(name: String, json: String) {
        try {
            val value = Json.parseToJsonElement(json)
            when (name) {
                "loaded" -> loaded = true
                "state" -> change(value.jsonObject.let { State(it.yes("open"), it.yes("choosing"), it.yes("first"), it.yes("away"), it.yes("log"), zones(it["zones"])) })
                "second" -> choose(Second(value.jsonObject.text("id"), value.jsonObject["delay"]?.jsonPrimitive?.longOrNull ?: 0))
                "language" -> prefer(value.jsonObject.text("before"), value.jsonObject.text("now"))
                "choice" -> value.jsonObject.let {
                    studyKeep("learned", it.text("language"))
                    studyKeep("choose", it.text("choose"))
                }
                "accounts" -> StudyAccounts.hear(value.jsonObject)
                "advice" -> StudyAdvice.hear(json)
                "play" -> onPlay(value.jsonPrimitive.booleanOrNull == true)
                "seek" -> onSeek(value.jsonPrimitive.longOrNull ?: return)
                "controls" -> onControls()
                "settings" -> StudyWindow.open(value.jsonPrimitive.contentOrNull ?: "main")
                "card" -> StudyWindow.change(json)
                "made" -> StudyWindow.made = json
                "hear" -> run("Nuvigo.heard(${studyHear(Base64.decode(value.jsonPrimitive.content))})")
                "copy" -> onCopy(value.jsonPrimitive.content)
                "share" -> value.jsonObject.let { studyShare(it.text("text"), it.part("x"), it.part("y")) }
                "open" -> value.jsonPrimitive.contentOrNull?.takeIf { it.startsWith("https://") }?.let(onBrowser)
            }
        } catch (problem: Exception) {
            println("Nuvigo: $name: $problem")
        }
    }

    private fun zones(list: JsonElement?): List<Zone> = (list as? JsonArray).orEmpty().mapNotNull { zone ->
        zone.jsonArray.mapNotNull { it.jsonPrimitive.floatOrNull }.takeIf { it.size == 4 }?.let { (a, b, c, d) -> Zone(a, b, c, d) }
    }

    /** Nuvio chooses subtitles in the language that is learned, unless somebody has told it to take another one. */
    private fun prefer(before: String, now: String) {
        studyKeep("learned", now)
        StudyAccounts.learns = now != "none"
        PlayerSettingsRepository.ensureLoaded()
        val current = normalizeLanguageCode(PlayerSettingsRepository.uiState.value.preferredSubtitleLanguage)
        if (current == null || current == "none" || current == normalizeLanguageCode(before)) PlayerSettingsRepository.setPreferredSubtitleLanguage(now)
    }

    /** Asks one of the services for tracking, whose servers do not let every page read their answers. */
    fun ask(id: Long, json: String) {
        scope.launch {
            val said = quietly {
                val ask = Json.parseToJsonElement(json).jsonObject
                val (status, body) = askService(ask.text("address"), ask.text("method"), ask["headers"]?.jsonObject.orEmpty().mapValues { it.value.jsonPrimitive.content }, ask.text("body"))
                buildJsonObject {
                    put("status", status)
                    put("body", body)
                }
            }
            run("Nuvigo.asked($id,${said ?: "{}"})")
        }
    }

    companion object {
        const val BACK = 10009

        /** The pages that are there: the one over the video, and the settings. */
        private val all = mutableListOf<Study>()

        fun link(url: String) = all.toList().forEach { it.onLink(url) }

        /** Whether something of ours is open over the video, so that Nuvio does not cover it. */
        var open by mutableStateOf(false)
            private set
    }
}

/** A subtitle of an addon, which is a file somewhere. */
internal class StudyFile(private val url: String, private val language: String?) {
    suspend fun read(): String {
        val answer = AutoSyncSubtitleHttp.get(url, emptyMap(), 10_000_000, language)
        if (answer.status !in 200..299) error("the addon answers ${answer.status}")
        return answer.body
    }
}

internal fun JsonObject.text(name: String): String = (this[name] as? JsonPrimitive)?.contentOrNull.orEmpty()
internal fun JsonObject.yes(name: String): Boolean = (this[name] as? JsonPrimitive)?.booleanOrNull == true
internal fun JsonObject.part(name: String): Float = (this[name] as? JsonPrimitive)?.floatOrNull ?: 0.5f

private val SERVICES = setOf("nihongotracker.app", "graphql.anilist.co", "arm.haglund.dev", "api.ani.zip", "api.jiten.moe")

/** Where Nuvigo's list of titles is (titles/build.py). GitHub sends whoever asks for it on to another address, and it takes no key along. */
private const val LISTS = "https://github.com/delfostdev/nuvigo/releases/download/"

/** How the addresses of the check begin, which plays all of these. */
internal var standIn: String? = null

/** The status and the text that one of the services answers. */
internal suspend fun askService(address: String, method: String, headers: Map<String, String>, body: String): Pair<Int, String> {
    val list = address.startsWith(LISTS) && headers.keys.all { it == "Accept" }
    require(list || SERVICES.any { address.startsWith("https://$it/") || address == "https://$it" } || standIn?.let(address::startsWith) == true)
    val answer = httpRequestRaw(method = method, url = address, headers = headers, body = body, followRedirects = list) // a key goes nowhere else
    return answer.status to answer.body
}

/** What this gives, or null with a line in the log. */
internal suspend fun <T> quietly(work: suspend () -> T): T? = try {
    work()
} catch (stopped: CancellationException) {
    throw stopped
} catch (problem: Exception) {
    println("Nuvigo: $problem")
    null
}
