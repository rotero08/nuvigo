package com.nuvio.tv.nuvigo

import android.content.Context
import com.nuvio.tv.core.server.DeviceIpAddress
import fi.iki.elonen.NanoHTTPD
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import org.json.JSONArray
import org.json.JSONObject

/**
 * Shows one page to a phone or a computer in the same network, and keeps what it sends until our page asks for it.
 * It answers the same requests as the service of Nuvio's Samsung app (services/phone-config.cjs), which `phone.js` knows.
 */
internal class StudyPhone(private val context: Context) {
    private class Request(val id: String, val path: String, val body: String)

    private inner class Session(val token: String, val html: String, val code: String, port: Int) : NanoHTTPD(port) {
        val pending = ArrayList<Request>()
        val waiting = ConcurrentHashMap<String, CompletableFuture<Pair<Int, String>>>()
        @Volatile var asked = System.currentTimeMillis()
        private var last = 0

        override fun serve(session: IHTTPSession): Response {
            // The page of a closed app must not answer for ever.
            if (System.currentTimeMillis() - asked > SILENT_MS) return answer(404, "{\"error\":\"Expired\"}")
            val path = session.uri
            if (session.method == Method.GET && code.isNotEmpty() && path.trimEnd('/').lowercase() == "/$code") {
                return answer(302, "").apply { addHeader("Location", "/$token/") }
            }
            if (path != "/$token" && !path.startsWith("/$token/")) return answer(404, "{\"error\":\"Not found\"}")
            val origin = session.headers["origin"]
            if (origin != null && origin != "http://${session.headers["host"]}") return answer(403, "{\"error\":\"Origin\"}")
            val route = path.removePrefix("/$token").ifEmpty { "/" }
            if (session.method == Method.GET && route == "/") return answer(200, page(), "text/html; charset=utf-8")
            if (session.method != Method.POST || !route.startsWith("/api/")) return answer(404, "{\"error\":\"Not found\"}")

            val size = session.headers["content-length"]?.toIntOrNull() ?: 0
            if (size > MAX_BODY) return answer(413, "{\"error\":\"Too large\"}")
            val bytes = ByteArray(size)
            var read = 0
            while (read < size) {
                val more = session.inputStream.read(bytes, read, size - read)
                if (more < 0) break
                read += more
            }
            val done = CompletableFuture<Pair<Int, String>>()
            val id = synchronized(pending) {
                last += 1
                waiting["$last"] = done
                pending += Request("$last", route, String(bytes, 0, read))
                "$last"
            }
            return try {
                val (status, body) = done.get(20, TimeUnit.SECONDS)
                answer(status, body)
            } catch (_: Exception) {
                answer(504, "{\"error\":\"The TV did not answer\"}")
            } finally {
                waiting.remove(id)
            }
        }

        private fun page(): String {
            val shim = "<script nonce=\"$token\">(function(){var f=window.fetch.bind(window);window.fetch=function(u,o){" +
                "if(typeof u===\"string\"&&u.charAt(0)===\"/\")u=\"/$token\"+u;return f(u,o)}})();</script>"
            return html.replace(Regex("<script(?![^>]*nonce=)"), "<script nonce=\"$token\"")
                .replaceFirst("<head>", "<head>$shim")
        }

        private fun answer(status: Int, body: String, type: String = "application/json; charset=utf-8"): Response {
            val named = Response.Status.entries.firstOrNull { it.requestStatus == status } ?: Response.Status.INTERNAL_ERROR
            return newFixedLengthResponse(named, type, body).apply {
                addHeader("Cache-Control", "no-store")
                addHeader("Referrer-Policy", "no-referrer")
                addHeader("X-Content-Type-Options", "nosniff")
                addHeader(
                    "Content-Security-Policy",
                    "default-src 'none'; img-src 'self' data:; style-src 'unsafe-inline'; script-src 'nonce-$token' 'wasm-unsafe-eval'; " +
                        "worker-src blob:; connect-src 'self'; form-action 'none'; frame-ancestors 'none'"
                )
            }
        }
    }

    private var session: Session? = null

    /** One request of `phone.js` and its answer. An `error` in it makes the request fail there. */
    @Synchronized
    fun ask(text: String): String = try {
        val ask = JSONObject(text)
        val own = session?.takeIf { it.token == ask.optString("token") }
        when (ask.optString("action")) {
            "start" -> start(ask)
            "stop" -> JSONObject().also { if (own != null) stop() }
            "read" -> read(own ?: error("no page is shown"))
            "respond" -> {
                own?.waiting?.get(ask.getString("id"))?.complete(ask.optInt("status", 200) to ask.optString("body"))
                JSONObject()
            }
            else -> error("unknown")
        }.toString()
    } catch (problem: Exception) {
        JSONObject().put("error", problem.message ?: "$problem").toString()
    }

    private fun start(ask: JSONObject): JSONObject {
        val token = ask.getString("token")
        require(Regex("[a-f0-9]{64}").matches(token)) { "Invalid token" }
        val code = ask.optString("code").takeIf { Regex("[a-z]{5,12}").matches(it) }.orEmpty()
        stop()
        var problem: Exception? = null
        for (port in 8122..8141) {
            val next = Session(token, ask.getString("html"), code, port)
            try {
                next.start(30_000, true)
                session = next
                return JSONObject().put("port", port).put("address", DeviceIpAddress.get(context).orEmpty())
            } catch (taken: java.io.IOException) {
                problem = taken
            }
        }
        throw problem ?: IllegalStateException("no port is free")
    }

    private fun read(own: Session): JSONObject {
        own.asked = System.currentTimeMillis()
        val list = JSONArray()
        synchronized(own.pending) {
            own.pending.forEach { list.put(JSONObject().put("id", it.id).put("path", it.path).put("body", it.body)) }
            own.pending.clear()
        }
        return JSONObject().put("requests", list)
    }

    @Synchronized
    fun stop() {
        session?.runCatching { stop() }
        session = null
    }

    private companion object {
        const val MAX_BODY = 1024 * 1024
        const val SILENT_MS = 30_000L
    }
}
