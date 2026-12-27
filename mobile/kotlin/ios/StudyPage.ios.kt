@file:OptIn(ExperimentalForeignApi::class, BetaInteropApi::class)

package com.nuvio.app.nuvigo

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.UIKitInteropInteractionMode
import androidx.compose.ui.viewinterop.UIKitInteropProperties
import androidx.compose.ui.viewinterop.UIKitView
import kotlinx.cinterop.BetaInteropApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.ObjCSignatureOverride
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.readValue
import kotlinx.cinterop.useContents
import kotlinx.cinterop.usePinned
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import nuvio.composeapp.generated.resources.Res
import platform.AVFAudio.AVAudioPlayer
import platform.CoreGraphics.CGRectMake
import platform.CoreGraphics.CGRectZero
import platform.Foundation.NSData
import platform.Foundation.NSDataCompressionAlgorithmLZ4
import platform.Foundation.NSFileManager
import platform.Foundation.NSHTTPURLResponse
import platform.Foundation.NSHomeDirectory
import platform.Foundation.NSNotificationCenter
import platform.Foundation.NSString
import platform.Foundation.NSURL
import platform.Foundation.NSURLRequest
import platform.Foundation.NSURLSession
import platform.Foundation.NSUTF8StringEncoding
import platform.Foundation.NSUserDefaults
import platform.Foundation.compressedDataUsingAlgorithm
import platform.Foundation.create
import platform.Foundation.dataTaskWithURL
import platform.Foundation.dataUsingEncoding
import platform.Foundation.dataWithContentsOfFile
import platform.Foundation.decompressedDataUsingAlgorithm
import platform.Foundation.stringByRemovingPercentEncoding
import platform.Foundation.stringWithContentsOfFile
import platform.Foundation.writeToFile
import platform.UIKit.UIActivityViewController
import platform.UIKit.UIApplication
import platform.UIKit.UIApplicationDidBecomeActiveNotification
import platform.UIKit.UIApplicationDidEnterBackgroundNotification
import platform.UIKit.UIApplicationState
import platform.UIKit.UIColor
import platform.UIKit.UIPasteboard
import platform.UIKit.UIScrollViewContentInsetAdjustmentBehavior
import platform.UIKit.UIWindow
import platform.UIKit.popoverPresentationController
import platform.WebKit.WKNavigation
import platform.WebKit.WKNavigationDelegateProtocol
import platform.WebKit.WKScriptMessage
import platform.WebKit.WKScriptMessageHandlerProtocol
import platform.WebKit.WKURLSchemeHandlerProtocol
import platform.WebKit.WKURLSchemeTaskProtocol
import platform.WebKit.WKUserContentController
import platform.WebKit.WKWebView
import platform.WebKit.WKWebViewConfiguration
import platform.darwin.DISPATCH_TIME_NOW
import platform.darwin.NSObject
import platform.darwin.dispatch_after
import platform.darwin.dispatch_async
import platform.darwin.dispatch_get_main_queue
import platform.darwin.dispatch_time

private const val SCHEME = "nuvigo-page" // every address with it is answered by the app itself
private const val HOME = "$SCHEME://study"
private const val ANKI = "net.ankimobile.json" // how AnkiMobile calls what it leaves on the clipboard for other apps
private val TYPES = mapOf("html" to "text/html; charset=utf-8", "js" to "text/javascript; charset=utf-8", "css" to "text/css; charset=utf-8", "json" to "application/json", "svg" to "image/svg+xml")

/** The last link that came with it, and that text. The page over the video and the one of the settings both hear of it. */
private var heard: Pair<String, String?>? = null

/** Where advice.js has its texts. */
private val ADVICE = "${NSHomeDirectory()}/Library/Application Support/Nuvigo"

internal actual fun adviceKept(name: String): String = NSString.stringWithContentsOfFile("$ADVICE/$name.json", NSUTF8StringEncoding, null).orEmpty()

internal actual fun adviceKeep(name: String, text: String) {
    NSFileManager.defaultManager.createDirectoryAtPath(ADVICE, true, null, null)
    NSString.create(string = text).writeToFile("$ADVICE/$name.json", true, NSUTF8StringEncoding, null)
}

/** iOS empties this folder by itself when it needs the room. */
private val ANSWERS = "${NSHomeDirectory()}/Library/Caches/Nuvigo"

internal actual fun startKept(name: String): String? =
    NSData.dataWithContentsOfFile("$ANSWERS/$name")?.decompressedDataUsingAlgorithm(NSDataCompressionAlgorithmLZ4, null)?.let { NSString.create(it, NSUTF8StringEncoding)?.toString() }

internal actual fun startKeep(name: String, text: String) {
    NSFileManager.defaultManager.createDirectoryAtPath(ANSWERS, true, null, null)
    NSString.create(string = text).dataUsingEncoding(NSUTF8StringEncoding)?.compressedDataUsingAlgorithm(NSDataCompressionAlgorithmLZ4, null)?.writeToFile("$ANSWERS/$name", true)
}

internal actual fun studyKept(name: String): String = NSUserDefaults.standardUserDefaults.stringForKey("nuvigo.$name").orEmpty()

internal actual fun studyKeep(name: String, value: String) = NSUserDefaults.standardUserDefaults.setObject(value, "nuvigo.$name")

private var player: AVAudioPlayer? = null // it stops when nobody has it any more

internal actual fun studyHear(sound: ByteArray): Long = runCatching {
    val own = AVAudioPlayer(data = sound.data(), error = null)
    player = own
    if (own.play()) (own.duration * 1000).toLong().coerceAtLeast(1) else 0
}.getOrDefault(0)

internal actual fun studyShare(text: String, x: Float, y: Float) {
    val window = UIApplication.sharedApplication.windows.filterIsInstance<UIWindow>().let { all -> all.firstOrNull { it.isKeyWindow() } ?: all.firstOrNull() }
    var top = window?.rootViewController ?: return
    while (true) top = top.presentedViewController ?: break
    val list = UIActivityViewController(activityItems = listOf(text), applicationActivities = null)
    // An iPad shows the list beside the button, and ends the app when it does not know where that is.
    list.popoverPresentationController?.let { place ->
        place.sourceView = top.view
        place.sourceRect = top.view.bounds.useContents { CGRectMake(size.width * x, size.height * y, 1.0, 1.0) }
    }
    top.presentViewController(list, animated = true, completion = null)
}

@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal actual fun StudyPage(study: Study, modifier: Modifier) {
    val owner = remember(study) { Owner(study) }
    DisposableEffect(owner) { onDispose { owner.end() } }
    UIKitView(
        factory = { owner.view },
        modifier = modifier,
        // Over the video no finger is for the view itself: studyTouches hands ours over.
        properties = UIKitInteropProperties(interactionMode = if (study.settings) UIKitInteropInteractionMode.NonCooperative else null),
    )
}

private class Owner(private val study: Study) {
    private val files = Files()
    private val ears = Ears(study)
    private val life = Life(study)
    private var link: String? = null // from AnkiMobile
    private var away = false // whether another app covers this one
    private val observers = listOf(
        NSNotificationCenter.defaultCenter.addObserverForName(name = UIApplicationDidEnterBackgroundNotification, `object` = null, queue = null) { _ -> away = true },
        NSNotificationCenter.defaultCenter.addObserverForName(name = UIApplicationDidBecomeActiveNotification, `object` = null, queue = null) { _ -> here() },
    )
    val view: WKWebView

    init {
        study.onLink = { url ->
            if (url.startsWith("nuvigo://anki?")) {
                link = url
                if (UIApplication.sharedApplication.applicationState == UIApplicationState.UIApplicationStateActive) here()
            }
        }
        val how = WKWebViewConfiguration()
        how.setURLSchemeHandler(files, SCHEME)
        how.userContentController.addScriptMessageHandler(ears, "nuvigo")
        view = WKWebView(CGRectZero.readValue(), how)
        view.opaque = false
        view.backgroundColor = UIColor.clearColor
        view.scrollView.backgroundColor = UIColor.clearColor
        view.scrollView.contentInsetAdjustmentBehavior = UIScrollViewContentInsetAdjustmentBehavior.UIScrollViewContentInsetAdjustmentNever
        view.scrollView.bounces = false
        view.userInteractionEnabled = study.settings
        view.navigationDelegate = life
        study.page = { code -> view.evaluateJavaScript(code, null) }
        study.reloadPage = { view.reload() }
        val address = if (study.settings) "$HOME/index.html?page=main" else "$HOME/index.html"
        view.loadRequest(NSURLRequest(NSURL(string = address)))
    }

    /** The app is in front. A link is here a moment before that, but only then can the clipboard be read. */
    private fun here() {
        if (away) study.run("Nuvigo.ankiMobile.here()")
        away = false
        val url = link ?: return
        link = null
        if ("info=" in url) read(url, 4) else study.run("Nuvigo.ankiMobile.back(${study.quoted(url)},null)")
    }

    /**
     * What AnkiMobile has left there can be there a little later than the link. An iPhone asks the user before it hands
     * that over, and a no is not asked again.
     */
    private fun read(url: String, times: Int) {
        if (heard?.first != url) {
            val board = UIPasteboard.generalPasteboard
            val there = board.containsPasteboardTypes(listOf(ANKI))
            val data = if (there) board.dataForPasteboardType(ANKI) else null
            val empty = data == null || data.length.toLong() == 0L
            if (empty && times > 1 && !(there && data == null)) {
                dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 700_000_000), dispatch_get_main_queue()) { read(url, times - 1) }
                return
            }
            if (data != null && !empty) board.setData(NSData(), forPasteboardType = ANKI)
            heard = url to data?.let { NSString.create(data = it, encoding = NSUTF8StringEncoding)?.toString() }
        }
        study.run("Nuvigo.ankiMobile.back(${study.quoted(url)},${heard?.second?.let(study::quoted)})")
    }

    fun end() {
        observers.forEach { NSNotificationCenter.defaultCenter.removeObserver(it) }
        study.onLink = {}
        study.page = null
        study.reloadPage = null
        view.configuration.userContentController.removeScriptMessageHandlerForName("nuvigo")
        view.stopLoading()
        files.end()
    }
}

/** What the page calls: a list of the name and what goes with it (kind.js). */
private class Ears(private val study: Study) : NSObject(), WKScriptMessageHandlerProtocol {
    override fun userContentController(userContentController: WKUserContentController, didReceiveScriptMessage: WKScriptMessage) {
        val said = (didReceiveScriptMessage.body as? List<*>)?.map { it.toString() }.orEmpty()
        if (said.size != 3) return
        val (what, name, json) = said
        when (what) {
            "tell" -> study.hear(name, json)
            "ask" -> name.toLongOrNull()?.let { study.ask(it, json) }
            "anki" -> name.toLongOrNull()?.let { open(it, json) }
        }
    }

    /** A link that AnkiMobile makes a card of (ankimobile.js). */
    private fun open(id: Long, link: String) {
        val address = link.takeIf { it.startsWith("anki://x-callback-url/") }?.let { NSURL.URLWithString(it) } ?: return
        UIApplication.sharedApplication.openURL(url = address, options = emptyMap<Any?, Any>(), completionHandler = { opened ->
            if (!opened) study.run("Nuvigo.ankiMobile.missing($id)")
        })
    }
}

/** The page's process can end when memory is short. Then it starts again. */
private class Life(private val study: Study) : NSObject(), WKNavigationDelegateProtocol {
    override fun webViewWebContentProcessDidTerminate(webView: WKWebView) {
        study.gone()
        webView.reload()
    }

    @ObjCSignatureOverride
    override fun webView(webView: WKWebView, didFinishNavigation: WKNavigation?) = Unit
}

/** The page's files, and the free dictionaries behind /away?ADDRESS, whose servers do not let pages of others read them. */
private class Files : NSObject(), WKURLSchemeHandlerProtocol {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val asked = mutableSetOf<WKURLSchemeTaskProtocol>() // a task that was stopped must not get an answer

    fun end() {
        asked.clear()
        scope.cancel()
    }

    @ObjCSignatureOverride
    override fun webView(webView: WKWebView, startURLSchemeTask: WKURLSchemeTaskProtocol) {
        val task = startURLSchemeTask
        val address = task.request.URL ?: return
        asked += task
        if (address.path == "/away") {
            val away = address.query?.let { NSString.create(string = it).stringByRemovingPercentEncoding }?.takeIf { it.startsWith("https://") }?.let { NSURL(string = it) }
                ?: return answer(task, address, 404, "text/plain", null)
            NSURLSession.sharedSession.dataTaskWithURL(away) { data, response, _ ->
                val found = (response as? NSHTTPURLResponse)?.statusCode in 200L..299L
                dispatch_async(dispatch_get_main_queue()) { answer(task, address, if (found) 200 else 502, "application/octet-stream", data.takeIf { found }) }
            }.resume()
            return
        }
        scope.launch {
            val file = address.path.orEmpty().trim('/')
            val bytes = try {
                Res.readBytes("files/nuvigo/$file")
            } catch (stopped: CancellationException) {
                throw stopped
            } catch (_: Exception) {
                null
            }
            answer(task, address, if (bytes == null) 404 else 200, TYPES[file.substringAfterLast('.')] ?: "application/octet-stream", bytes?.data())
        }
    }

    @ObjCSignatureOverride
    override fun webView(webView: WKWebView, stopURLSchemeTask: WKURLSchemeTaskProtocol) {
        asked -= stopURLSchemeTask
    }

    private fun answer(task: WKURLSchemeTaskProtocol, address: NSURL, status: Long, type: String, data: NSData?) {
        if (!asked.remove(task)) return
        val headers = mapOf<Any?, Any?>("Content-Type" to type, "Content-Length" to (data?.length ?: 0u).toString(), "Cache-Control" to "no-store")
        task.didReceiveResponse(NSHTTPURLResponse(address, status, "HTTP/1.1", headers))
        data?.let(task::didReceiveData)
        task.didFinish()
    }
}

private fun ByteArray.data(): NSData =
    if (isEmpty()) NSData() else usePinned { NSData.create(bytes = it.addressOf(0), length = size.toULong()) }
