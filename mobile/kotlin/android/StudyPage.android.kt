package com.nuvio.app.nuvigo

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.media.MediaDataSource
import android.media.MediaPlayer
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import java.io.ByteArrayInputStream
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors
import java.util.zip.GZIPInputStream
import java.util.zip.GZIPOutputStream
import kotlinx.coroutines.runBlocking
import nuvio.composeapp.generated.resources.Res

private const val TAG = "Nuvigo"
private const val HOME = "https://nuvigo.invalid" // no such server: every file of it comes from the app

/** Set when the app starts, before anything of ours is needed. */
internal object StudyStore {
    var context: Context? = null
    val kept get() = context?.getSharedPreferences("nuvigo", Context.MODE_PRIVATE)
}

internal actual fun studyKept(name: String): String = StudyStore.kept?.getString(name, "").orEmpty()

internal actual fun studyKeep(name: String, value: String) {
    StudyStore.kept?.edit()?.putString(name, value)?.apply()
}

private fun file(name: String) = File(StudyStore.context?.filesDir, "nuvigo/$name.json")

internal actual fun adviceKept(name: String): String = runCatching { file(name).readText() }.getOrDefault("")

internal actual fun adviceKeep(name: String, text: String) = write(file(name)) { it.writeText(text) }

/** The app can end at any moment, and half a text is of no use. */
private fun write(file: File, how: (File) -> Unit) {
    runCatching {
        file.parentFile?.mkdirs()
        val new = File.createTempFile("new", null, file.parentFile)
        how(new)
        new.renameTo(file)
    }
}

/** What addons said. Nothing of it is a month old, so that no rows stay whose addon is gone. */
private val answers by lazy {
    File(StudyStore.context?.cacheDir, "nuvigo").also { folder -> folder.listFiles()?.filter { System.currentTimeMillis() - it.lastModified() > 30 * 86_400_000L }?.forEach { it.delete() } }
}

internal actual fun startKept(name: String): String? = runCatching {
    File(answers, name).takeIf { it.exists() }?.let { GZIPInputStream(it.inputStream()).use { file -> file.readBytes().decodeToString() } }
}.getOrNull()

internal actual fun startKeep(name: String, text: String) = write(File(answers, name)) { file -> GZIPOutputStream(file.outputStream()).use { it.write(text.encodeToByteArray()) } }

private var player: MediaPlayer? = null

internal actual fun studyHear(sound: ByteArray): Long = runCatching {
    player?.release()
    val own = MediaPlayer()
    player = own
    own.setDataSource(object : MediaDataSource() {
        override fun getSize() = sound.size.toLong()
        override fun readAt(position: Long, buffer: ByteArray, offset: Int, size: Int): Int {
            val from = position.toInt()
            if (from >= sound.size) return -1
            val to = minOf(from + size, sound.size)
            sound.copyInto(buffer, offset, from, to)
            return to - from
        }
        override fun close() = Unit
    })
    own.setOnCompletionListener { it.release() }
    own.prepare()
    own.start()
    own.duration.toLong().coerceAtLeast(1)
}.onFailure { Log.w(TAG, "no sound", it) }.getOrDefault(0)

internal actual fun studyShare(text: String, x: Float, y: Float) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    // The list lies over the video, so Nuvio does not have to make a small picture of it as when the user goes away.
    StudyStore.context?.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_USER_ACTION))
}

@Composable
internal actual fun StudyPage(study: Study, modifier: Modifier) {
    val context = LocalContext.current
    val answer = remember { arrayOfNulls<ValueCallback<Array<Uri>>>(1) }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { files ->
        answer[0]?.onReceiveValue(files.toTypedArray())
        answer[0] = null
    }
    // Some devices have no web view, or are just replacing it. Then there are no study tools.
    val view = remember(study) {
        runCatching {
            create(context, study) { callback ->
                answer[0]?.onReceiveValue(null)
                answer[0] = callback
                // Files that came through a messenger often have no type of their own.
                runCatching { picker.launch(arrayOf("application/zip", "application/x-zip-compressed", "application/octet-stream")) }
                    .onFailure { answer[0] = null }.isSuccess
            }
        }.onFailure { Log.w(TAG, "no web view", it) }.getOrNull()
    } ?: return
    DisposableEffect(view) {
        onDispose {
            study.page = null
            (view.parent as? ViewGroup)?.removeView(view)
            view.destroy()
        }
    }
    AndroidView(factory = { view }, modifier = modifier)
}

@SuppressLint("SetJavaScriptEnabled")
private fun create(context: Context, study: Study, pick: (ValueCallback<Array<Uri>>) -> Boolean) = StudyWebView(context, study.settings).apply {
    layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
    setBackgroundColor(Color.TRANSPARENT)
    isFocusable = study.settings
    isFocusableInTouchMode = study.settings
    isVerticalScrollBarEnabled = false
    isHorizontalScrollBarEnabled = false
    settings.apply {
        javaScriptEnabled = true
        domStorageEnabled = true
        allowFileAccess = false
        allowContentAccess = true // the files of dictionaries that the user picks
        useWideViewPort = true
        loadWithOverviewMode = true
        textZoom = 100
    }
    webViewClient = Client(study)
    webChromeClient = object : WebChromeClient() {
        override fun onShowFileChooser(view: WebView, callback: ValueCallback<Array<Uri>>, params: FileChooserParams) = pick(callback)
    }
    addJavascriptInterface(Bridge(context, study) { code -> study.page?.invoke(code) }, "NuvigoApp")
    study.page = { code -> evaluateJavascript(code, null) }
    study.reloadPage = { reload() }
    loadUrl(if (study.settings) "$HOME/index.html?page=main" else "$HOME/index.html")
}

/** Over the video this takes no finger. */
private class StudyWebView(context: Context, private val touched: Boolean) : WebView(context) {
    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: android.view.MotionEvent) = touched && super.onTouchEvent(event)
}

/** What the page calls, on a thread of its own. */
private class Bridge(context: Context, private val study: Study, private val say: (String) -> Unit) {
    private val main = Handler(Looper.getMainLooper())
    private val anki = StudyAnki(context)

    @JavascriptInterface
    fun tell(name: String, json: String) {
        main.post { study.hear(name, json) }
    }

    @JavascriptInterface
    fun ask(id: Int, json: String) {
        main.post { study.ask(id.toLong(), json) }
    }

    @JavascriptInterface
    fun anki(id: Int, json: String) {
        slow.execute {
            val answer = anki.ask(json)
            main.post { say("Nuvigo.answer($id,$answer);0") }
        }
    }

    private companion object {
        val slow = Executors.newSingleThreadExecutor()
    }
}

/** The page's files, and the free dictionaries. */
private class Client(private val study: Study) : WebViewClient() {
    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
        val address = request.url
        if (address.scheme != "https") return null
        return if ("https://${address.host}" == HOME) own(address.path.orEmpty()) else away(address.toString(), request.method)
    }

    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

    /** The page's process can end when memory is short. Nuvio must not end with it. */
    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
        Log.w(TAG, "the page has ended")
        study.page = null
        study.reloadPage = null
        study.gone()
        (view.parent as? ViewGroup)?.removeView(view)
        return true
    }

    private fun own(path: String): WebResourceResponse {
        val file = path.trim('/')
        val bytes = runCatching { runBlocking { Res.readBytes("files/nuvigo/$file") } }.getOrNull()
            ?: return response(404, "text/plain", ByteArray(0))
        return response(200, TYPES[file.substringAfterLast('.')] ?: "application/octet-stream", bytes)
    }

    /** Their server does not let pages of others read them, so the app does it for ours. */
    private fun away(address: String, method: String): WebResourceResponse? {
        if (method != "GET") return null
        return runCatching {
            val link = URL(address).openConnection() as HttpURLConnection
            link.connectTimeout = 15_000
            link.readTimeout = 30_000
            link.setRequestProperty("User-Agent", "Nuvigo") // Android would tell what kind of phone this is
            val found = link.responseCode in 200..299
            val headers = buildMap {
                put("Access-Control-Allow-Origin", HOME)
                if (found && link.contentLengthLong > 0) put("Content-Length", link.contentLengthLong.toString())
            }
            WebResourceResponse("application/octet-stream", null, if (found) 200 else 502, "answer", headers, if (found) link.inputStream else ByteArrayInputStream(ByteArray(0)))
        }.getOrElse { response(502, "text/plain", ByteArray(0)) }
    }

    private fun response(status: Int, type: String, bytes: ByteArray) = WebResourceResponse(
        type, "utf-8", status, if (status == 200) "OK" else "Error",
        mapOf("Cache-Control" to "no-store", "Access-Control-Allow-Origin" to HOME), ByteArrayInputStream(bytes),
    )

    private companion object {
        val TYPES = mapOf("html" to "text/html", "js" to "text/javascript", "css" to "text/css", "json" to "application/json", "svg" to "image/svg+xml")
    }
}
