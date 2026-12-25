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
import kotlinx.cinterop.usePinned
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import nuvio.composeapp.generated.resources.Res
import platform.CoreGraphics.CGRectZero
import platform.Foundation.NSData
import platform.Foundation.NSHTTPURLResponse
import platform.Foundation.NSString
import platform.Foundation.NSURL
import platform.Foundation.NSURLRequest
import platform.Foundation.NSURLSession
import platform.Foundation.NSUserDefaults
import platform.Foundation.create
import platform.Foundation.dataTaskWithURL
import platform.Foundation.stringByRemovingPercentEncoding
import platform.UIKit.UIColor
import platform.UIKit.UIScrollViewContentInsetAdjustmentBehavior
import platform.WebKit.WKNavigation
import platform.WebKit.WKNavigationDelegateProtocol
import platform.WebKit.WKScriptMessage
import platform.WebKit.WKScriptMessageHandlerProtocol
import platform.WebKit.WKURLSchemeHandlerProtocol
import platform.WebKit.WKURLSchemeTaskProtocol
import platform.WebKit.WKUserContentController
import platform.WebKit.WKWebView
import platform.WebKit.WKWebViewConfiguration
import platform.darwin.NSObject
import platform.darwin.dispatch_async
import platform.darwin.dispatch_get_main_queue

private const val SCHEME = "nuvigo-page" // every address with it is answered by the app itself
private const val HOME = "$SCHEME://study"

internal actual fun studyKept(name: String): String = NSUserDefaults.standardUserDefaults.stringForKey("nuvigo.$name").orEmpty()

internal actual fun studyKeep(name: String, value: String) = NSUserDefaults.standardUserDefaults.setObject(value, "nuvigo.$name")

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
    val view: WKWebView

    init {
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

    fun end() {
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
        }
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

    private companion object {
        val TYPES = mapOf("html" to "text/html; charset=utf-8", "js" to "text/javascript; charset=utf-8", "css" to "text/css; charset=utf-8", "json" to "application/json", "svg" to "image/svg+xml")
    }
}

private fun ByteArray.data(): NSData =
    if (isEmpty()) NSData() else usePinned { NSData.create(bytes = it.addressOf(0), length = size.toULong()) }
