package com.nuvio.tv.nuvigo

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.KeyEvent
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import com.google.zxing.BarcodeFormat
import com.nuvio.tv.core.player.SubtitleCharsetDetector
import com.nuvio.tv.domain.model.Subtitle
import com.google.zxing.qrcode.QRCodeWriter
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors
import java.util.zip.GZIPInputStream
import kotlin.concurrent.thread
import com.nuvio.tv.data.local.PlayerSettingsDataStore
import com.nuvio.tv.data.local.SubtitleLanguageOption
import dagger.hilt.EntryPoint
import dagger.hilt.InstallIn
import dagger.hilt.android.EntryPointAccessors
import dagger.hilt.components.SingletonComponent
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

@EntryPoint
@InstallIn(SingletonComponent::class)
internal interface StudySettings {
    fun player(): PlayerSettingsDataStore
}

/**
 * The study tools: a transparent page over the player, made of the same files as those of the Samsung version. This
 * class owns the page, talks to it, and decides which keys are for it. Whatever fails here leaves Nuvio as it is.
 */
internal class Study(private val context: Context) {
    data class State(
        val open: Boolean = false,
        val choosing: Boolean = false,
        val words: Boolean = false,
        /** The page draws the first subtitle, because it is at the top. */
        val first: Boolean = false,
        /** The first subtitle is out of sight until somebody opens its words. */
        val away: Boolean = false,
        /** The player has a button for logging what was watched. */
        val log: Boolean = false,
        val button: String = "up"
    )

    val state = MutableStateFlow(State())
    val loaded = MutableStateFlow(false)
    var onPlay: (Boolean) -> Unit = {}
    var onSeek: (Long) -> Unit = {}
    var onControls: () -> Unit = {}

    /** The track of the second subtitle, or an empty name, and its delay in milliseconds. */
    data class Second(val id: String = "", val delay: Long = 0)

    @Volatile
    var second = Second()
        private set
    private var files = emptyMap<String, Subtitle>()

    init {
        adviceApp = context.applicationContext
    }

    private val main = Handler(Looper.getMainLooper())
    private val phone = StudyPhone(context.applicationContext)
    private val anki = StudyAnki(context)
    private val slow = Executors.newSingleThreadExecutor()
    private val held = HashSet<Int>()
    var ended = false
        private set

    /** Null where the device has no web view, as on some of the cheapest boxes. */
    val view: WebView? = runCatching { create() }.onFailure { Log.w(TAG, "no web view", it) }.getOrNull()

    @SuppressLint("SetJavaScriptEnabled")
    private fun create() = WebView(context).apply {
        layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        setBackgroundColor(Color.TRANSPARENT)
        // The remote stays with Nuvio, which hands over the keys that are for us.
        isFocusable = false
        isFocusableInTouchMode = false
        descendantFocusability = ViewGroup.FOCUS_BLOCK_DESCENDANTS
        isVerticalScrollBarEnabled = false
        isHorizontalScrollBarEnabled = false
        settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            useWideViewPort = true
            loadWithOverviewMode = true
            textZoom = 100
        }
        webViewClient = Client()
        addJavascriptInterface(Bridge(), "NuvigoApp")
        loadUrl("$HOME/index.html")
    }

    fun end() {
        if (ended) return
        ended = true
        open = false
        phone.stop()
        slow.shutdown()
        view?.runCatching {
            (parent as? ViewGroup)?.removeView(this)
            destroy()
        }
    }

    // ---- What the page hears ----

    private fun run(code: String) {
        if (!ended && loaded.value) view?.evaluateJavascript("$code;0", null)
    }

    fun line(text: String) = run("Nuvigo.line(${JSONObject.quote(text)})")
    fun track(name: String) = run("Nuvigo.track(${JSONObject.quote(name)})")
    fun clock(ms: Long, playing: Boolean, speed: Float) = run("Nuvigo.clock($ms,$playing,$speed)")
    fun settings(page: String) = run("Nuvigo.settings('$page')")
    fun log() = run("Nuvigo.settings('log')")
    fun video(about: String) = run("Nuvigo.video($about)")
    fun secondLine(text: String) = run("Nuvigo.second(${JSONObject.quote(text)})")
    fun covered(on: Boolean, low: Boolean) = run("Nuvigo.covered($on, $low)")

    /** The tracks that a second subtitle can be, and the first one. `addons` are the files behind those of addons. */
    fun tracks(video: String, list: JSONArray, addons: Map<String, Subtitle>) {
        files = addons
        run("Nuvigo.tracks(${JSONObject.quote(video)},$list)")
    }

    private fun choose(next: Second) {
        val same = next.id == second.id
        second = next
        val file = files[next.id] ?: return
        if (same) return
        runCatching {
            slow.execute {
                val lines = runCatching { StudyLines.put(next.id, read(file)) }.onFailure { Log.w(TAG, "second subtitle", it) }.getOrDefault(0)
                if (lines == 0) main.post { run("Nuvigo.secondFailed(${JSONObject.quote(next.id)})") }
            }
        }
    }

    private fun read(file: Subtitle): String {
        val link = URL(file.url).openConnection() as HttpURLConnection
        link.connectTimeout = 15_000
        link.readTimeout = 20_000
        file.headers?.forEach { (name, value) -> link.setRequestProperty(name, value) }
        try {
            if (link.responseCode !in 200..299) error("the addon answers ${link.responseCode}")
            var bytes = link.inputStream.use { it.readAtMost(LARGEST) }
            if (bytes.size > 2 && bytes[0] == 0x1F.toByte() && bytes[1] == 0x8B.toByte()) {
                bytes = GZIPInputStream(ByteArrayInputStream(bytes)).use { it.readAtMost(LARGEST) }
            }
            return SubtitleCharsetDetector.decode(bytes, languageHint = file.lang)
        } finally {
            link.disconnect()
        }
    }

    /** Sizes are parts of the height of the picture. */
    fun look(size: Float, bottom: Float, color: Int, bold: Boolean) =
        run("Nuvigo.look({size:$size,bottom:$bottom,color:'#%06x',bold:$bold})".format(color and 0xFFFFFF))

    // ---- Keys ----

    /** Whether the key was for the study tools. `free` says that nothing of Nuvio's own is open over the video. */
    fun key(event: KeyEvent, free: Boolean): Boolean {
        val code = CODES[event.keyCode] ?: return false
        if (event.action == KeyEvent.ACTION_UP) {
            // The key that closed something goes up after that, and must not reach Nuvio then.
            if (!held.remove(event.keyCode)) return false
            run("Nuvigo.key($code,false,false)")
            return true
        }
        if (event.action != KeyEvent.ACTION_DOWN) return false
        val now = state.value
        val opens = free && now.words && event.repeatCount == 0 && code == BUTTONS[now.button]
        if (!now.open && !opens) return event.keyCode in held
        held += event.keyCode
        if (opens && !now.open) change(now.copy(open = true)) // the next key can come before the page has answered
        run("Nuvigo.key($code,true,${event.repeatCount > 0})")
        return true
    }

    private fun change(next: State) {
        state.value = next
        open = next.open
    }

    // ---- What the page says ----

    private inner class Bridge {
        @JavascriptInterface
        fun tell(name: String, json: String) {
            main.post { if (!ended) runCatching { hear(name, json) }.onFailure { Log.w(TAG, name, it) } }
        }

        @JavascriptInterface
        fun phone(json: String): String = phone.ask(json)

        @JavascriptInterface
        fun anki(id: Int, json: String) {
            runCatching {
                slow.execute {
                    val answer = anki.ask(json)
                    main.post { run("Nuvigo.answer($id,$answer)") }
                }
            }
        }

        /** Asks one of the services for tracking, whose servers do not let every page read their answers. */
        @JavascriptInterface
        fun ask(id: Int, json: String) {
            thread(name = "Nuvigo asks") {
                val answer = runCatching { away(JSONObject(json)) }.onFailure { Log.w(TAG, "no answer: ${it.javaClass.simpleName}") }.getOrDefault(JSONObject())
                main.post { run("Nuvigo.asked($id,$answer)") }
            }
        }

        private fun away(ask: JSONObject): JSONObject {
            val headers = ask.getJSONObject("headers").let { all -> all.keys().asSequence().associateWith(all::getString) }
            val (status, body) = runBlocking { askService(ask.getString("address"), ask.getString("method"), headers, ask.getString("body")) }
            return JSONObject().put("status", status).put("body", body)
        }

        /** The squares of a QR code: one line of 0 and 1 for each row. */
        @JavascriptInterface
        fun code(text: String): String = runCatching {
            val squares = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 0, 0)
            (0 until squares.height).joinToString("\n") { y ->
                (0 until squares.width).joinToString("") { x -> if (squares[x, y]) "1" else "0" }
            }
        }.getOrDefault("")
    }

    private fun hear(name: String, json: String) {
        val value = JSONTokener(json).nextValue()
        when (name) {
            "loaded" -> loaded.value = true
            "state" -> (value as JSONObject).let {
                change(State(it.optBoolean("open"), it.optBoolean("choosing"), it.optBoolean("words"), it.optBoolean("first"), it.optBoolean("away"), it.optBoolean("log"), it.optString("button")))
            }
            "second" -> (value as JSONObject).let { choose(Second(it.optString("id"), it.optLong("delay"))) }
            "language" -> (value as JSONObject).let {
                StudyAccounts.learn(context, it.getString("now") != "none")
                prefer(it.getString("before"), it.getString("now"))
            }
            "choice" -> (value as JSONObject).let { StudyAccounts.choose(context, it.getString("language"), it.getString("choose")) }
            "accounts" -> StudyAccounts.hear(context, value as JSONObject)
            "advice" -> StudyAdvice.hear(json)
            "play" -> onPlay(value as Boolean)
            "seek" -> onSeek((value as Number).toLong())
            "controls" -> onControls()
        }
    }

    /** Nuvio chooses subtitles in the language that is learned, unless somebody has told it to take another one. Without one it takes its own. */
    private fun prefer(before: String, now: String) = slow.execute {
        runCatching {
            val settings = EntryPointAccessors.fromApplication(context.applicationContext, StudySettings::class.java).player()
            runBlocking {
                val style = settings.playerSettings.first().subtitleStyle
                val untouched = if (before == "none") style.isPreferredLanguageSystemDefault else style.preferredLanguage == before
                if (untouched) settings.setSubtitlePreferredLanguage(if (now == "none") SubtitleLanguageOption.DEVICE else now)
            }
        }.onFailure { Log.w(TAG, "the language of subtitles", it) }
    }

    // ---- The page's files ----

    private inner class Client : WebViewClient() {
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            val address = request.url
            if (address.scheme != "https") return null
            return if ("https://${address.host}" == HOME) own(address.path.orEmpty()) else away(address.toString(), request.method)
        }

        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

        /** The page's process can end when memory is short. Nuvio must not end with it. */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            Log.w(TAG, "the page has ended")
            loaded.value = false
            change(State())
            end()
            return true
        }

        private fun own(path: String): WebResourceResponse {
            val file = path.trim('/')
            val bytes = runCatching { context.assets.open("nuvigo/$file").use { it.readBytes() } }.getOrNull()
                ?: return response(404, "text/plain", ByteArray(0))
            return response(200, TYPES[file.substringAfterLast('.')] ?: "application/octet-stream", bytes)
        }

        /** Free dictionaries: their server does not let pages of others read them, so the app does it for ours. */
        private fun away(address: String, method: String): WebResourceResponse? {
            if (method != "GET") return null
            return runCatching {
                val link = URL(address).openConnection() as HttpURLConnection
                link.connectTimeout = 15_000
                link.readTimeout = 30_000
                val found = link.responseCode in 200..299
                val headers = buildMap {
                    put("Access-Control-Allow-Origin", HOME)
                    if (found && link.contentLengthLong > 0) put("Content-Length", link.contentLengthLong.toString())
                }
                WebResourceResponse(
                    "application/octet-stream", null, if (found) 200 else 502, "answer",
                    headers, if (found) link.inputStream else ByteArrayInputStream(ByteArray(0))
                )
            }.getOrElse { response(502, "text/plain", ByteArray(0)) }
        }

        private fun response(status: Int, type: String, bytes: ByteArray) = WebResourceResponse(
            type, "utf-8", status, if (status == 200) "OK" else "Error",
            mapOf("Cache-Control" to "no-store", "Access-Control-Allow-Origin" to HOME), ByteArrayInputStream(bytes)
        )
    }

    companion object {
        private const val TAG = "Nuvigo"
        private const val HOME = "https://nuvigo.invalid" // no such server: every file of it comes from the app

        /** Whether something of ours is open over the video, so that Nuvio does not cover it. */
        @Volatile
        @JvmStatic
        var open = false
            private set

        private val TYPES = mapOf(
            "html" to "text/html", "js" to "text/javascript", "css" to "text/css", "json" to "application/json",
            "svg" to "image/svg+xml"
        )

        /** The numbers that keys have in a page, which are those of a Samsung remote. */
        private val CODES = mapOf(
            KeyEvent.KEYCODE_DPAD_LEFT to 37, KeyEvent.KEYCODE_DPAD_UP to 38,
            KeyEvent.KEYCODE_DPAD_RIGHT to 39, KeyEvent.KEYCODE_DPAD_DOWN to 40,
            KeyEvent.KEYCODE_DPAD_CENTER to 13, KeyEvent.KEYCODE_ENTER to 13,
            KeyEvent.KEYCODE_NUMPAD_ENTER to 13, KeyEvent.KEYCODE_BUTTON_A to 13,
            KeyEvent.KEYCODE_BACK to 10009, KeyEvent.KEYCODE_ESCAPE to 10009, KeyEvent.KEYCODE_BUTTON_B to 10009,
            KeyEvent.KEYCODE_MEDIA_PLAY to 415, KeyEvent.KEYCODE_MEDIA_PAUSE to 19,
            KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE to 10252
        )
        private val BUTTONS = mapOf("up" to 38, "down" to 40)
    }
}

private const val LARGEST = 10_000_000 // bytes of a subtitle, or of what a service answers

private fun InputStream.readAtMost(most: Int): ByteArray {
    val out = ByteArrayOutputStream()
    val piece = ByteArray(16 * 1024)
    while (true) {
        val count = read(piece)
        if (count < 0) return out.toByteArray()
        out.write(piece, 0, count)
        if (out.size() > most) error("this is too large")
    }
}

private val SERVICES = setOf("nihongotracker.app", "graphql.anilist.co", "arm.haglund.dev", "api.ani.zip", "api.jiten.moe")

/** Where Nuvigo's list of titles is (titles/build.py). GitHub sends whoever asks for it on to another address, and it takes no key along. */
private const val LISTS = "https://github.com/delfostdev/nuvigo/releases/download/"

/** How the addresses of the check begin, which plays all of these. */
internal var standIn: String? = null

/** The status and the text that one of the services answers. */
internal suspend fun askService(address: String, method: String, headers: Map<String, String>, body: String): Pair<Int, String> = withContext(Dispatchers.IO) {
    val url = URL(address)
    val list = address.startsWith(LISTS) && headers.keys.all { it == "Accept" }
    require(list || url.protocol == "https" && url.host in SERVICES || standIn?.let(address::startsWith) == true)
    val link = url.openConnection() as HttpURLConnection
    try {
        link.connectTimeout = 15_000
        link.readTimeout = 25_000
        link.instanceFollowRedirects = list // a key goes nowhere else
        link.requestMethod = method
        headers.forEach(link::setRequestProperty)
        if (method != "GET") {
            link.doOutput = true
            link.outputStream.use { it.write(body.toByteArray()) }
        }
        val status = link.responseCode
        val answer = (if (status < 400) link.inputStream else link.errorStream)?.use { it.readAtMost(LARGEST) } ?: ByteArray(0)
        status to String(answer)
    } finally {
        link.disconnect()
    }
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
