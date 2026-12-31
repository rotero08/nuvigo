package com.nuvio.tv.nuvigo

import android.content.Context
import com.nuvio.tv.domain.model.Stream
import org.json.JSONObject

/**
 * The stream that played last is the first one in Nuvio's list, as "Last used": the same one for a video that was begun,
 * else one of the same kind for another episode. So a press on a card of Continue Watching shows what there is, and one
 * more goes on. It stands where Nuvio shows the stream of a watch party, which goes first. Phones and computers have a
 * StudyLast.kt of their own, as they know more about a video that was begun.
 */
object StudyLast {
    const val LABEL = "Last used"
    private const val MOST = 400

    private fun kept(context: Context) = context.applicationContext.getSharedPreferences("nuvigo_last", Context.MODE_PRIVATE)

    fun used(context: Context, video: String?, title: String?, stream: Stream) {
        if (video.isNullOrEmpty()) return
        val now = JSONObject().put("addon", stream.addonName).put("name", stream.name).put("text", text(stream))
            .put("kind", stream.behaviorHints?.bingeGroup).put("at", System.currentTimeMillis()).toString()
        val all = kept(context)
        val edit = all.edit().putString("video $video", now)
        if (!title.isNullOrEmpty()) edit.putString("title $title", now)
        if (all.all.size > MOST) {
            all.all.entries.sortedBy { runCatching { JSONObject(it.value.toString()).getLong("at") }.getOrDefault(0) }.take(MOST / 4).forEach { edit.remove(it.key) }
        }
        edit.apply()
    }

    fun find(context: Context, video: String, title: String?, streams: List<Stream>): Stream? {
        if (streams.isEmpty()) return null
        read(context, "video $video")?.let { last ->
            val same = streams.filter { it.addonName == last.optString("addon") && it.name.orEmpty() == last.optString("name") }
            (same.firstOrNull { text(it) == last.optString("text") } ?: same.singleOrNull())?.let { return it }
        }
        val last = read(context, "title $title") ?: return null
        val kind = last.optString("kind")
        return streams.firstOrNull { kind.isNotEmpty() && it.behaviorHints?.bingeGroup == kind }
            ?: streams.firstOrNull { it.addonName == last.optString("addon") && it.name.orEmpty() == last.optString("name") }
    }

    private fun read(context: Context, key: String) = kept(context).getString(key, null)?.let { runCatching { JSONObject(it) }.getOrNull() }

    private fun text(stream: Stream) = stream.description ?: stream.title.orEmpty()
}
