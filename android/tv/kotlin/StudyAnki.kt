package com.nuvio.tv.nuvigo

import android.app.Activity
import android.content.ContentValues
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.util.Base64
import androidx.core.content.FileProvider
import java.io.File
import org.json.JSONArray
import org.json.JSONObject

/** Cards for AnkiDroid, through the door that it has for other apps (FlashCardsContract in its source). */
internal class StudyAnki(private val context: Context) {
    private val resolver = context.applicationContext.contentResolver

    /** What `anki.js` asks for, and the answer. It can take a while, so it never runs on the main thread. */
    fun ask(text: String): String = try {
        val ask = JSONObject(text)
        when (ask.optString("action")) {
            "state" -> state()
            "allow" -> allow()
            "have" -> have(ask)
            "add" -> add(ask)
            "show" -> show(ask.getString("search"))
            else -> error("unknown")
        }.toString()
    } catch (problem: Exception) {
        JSONObject().put("error", problem.message ?: "$problem").toString()
    }

    private fun installed() = context.packageManager.resolveContentProvider(HOME, 0) != null
    private fun allowed() = context.checkSelfPermission(PERMISSION) == PackageManager.PERMISSION_GRANTED

    private fun state(): JSONObject {
        val answer = JSONObject().put("installed", installed()).put("allowed", allowed())
        if (!installed() || !allowed()) return answer
        // It has no collection before its first steps are done, and no way to say so.
        val ready = runCatching { resolver.query(uri("decks"), arrayOf("deck_name"), null, null, null)?.use { it.count > 0 } }.getOrNull()
        if (ready != true) error("Open AnkiDroid and finish its first steps")
        val decks = JSONArray()
        rows("decks", "deck_name") { decks.put(it.getString(0)) }
        val notes = JSONArray()
        rows("models", "name", "field_names") {
            notes.put(JSONObject().put("name", it.getString(0)).put("fields", JSONArray(it.getString(1).split(BETWEEN))))
        }
        // Only a hint for the name of a show, so cards can be made without them.
        return answer.put("decks", decks).put("notes", notes).put("tags", runCatching { tags() }.getOrDefault(JSONArray()))
    }

    /** All tags that notes have. AnkiDroid has no list of them for other apps. */
    private fun tags(): JSONArray {
        val found = sortedSetOf<String>()
        resolver.query(uri("notes_v2"), arrayOf("tags"), "tags != ?", arrayOf(""), null)?.use {
            while (it.moveToNext()) it.getString(0).split(' ').filterTo(found, String::isNotEmpty)
        }
        return JSONArray(found)
    }

    /** Android asks the user. The page looks at the state again afterwards. */
    private fun allow(): JSONObject {
        var own: Context? = context
        while (own is ContextWrapper && own !is Activity) own = own.baseContext
        val activity = own as? Activity ?: error("there is no window to ask in")
        activity.runOnUiThread { activity.requestPermissions(arrayOf(PERMISSION), 1) }
        return JSONObject()
    }

    /** Which of these texts are the first field of a note already. */
    private fun have(ask: JSONObject): JSONObject {
        val note = ask.getString("note")
        val first = model(note)?.second?.first()
        val texts = ask.getJSONArray("texts")
        val found = JSONArray()
        for (at in 0 until texts.length()) texts.getString(at).let { found.put(first != null && it.isNotBlank() && known(note, first, it)) }
        return JSONObject().put("have", found)
    }

    /**
     * Opens AnkiDroid with the cards that this search finds. Its list keeps to one deck, which is the chosen one if it
     * was not opened just before, so the deck of the card is chosen first. Until 2.24 it looks into all decks when the
     * search names any.
     */
    private fun show(search: String): JSONObject {
        runCatching {
            val note = first(uri("notes"), "_id", search)
            val deck = first(uri("notes/$note/cards"), "deck_id")
            resolver.update(uri("selected_deck"), ContentValues().apply { put("deck_id", deck) }, null, null)
        }
        val link = Uri.parse("anki://x-callback-url/browser?search=${Uri.encode("$search deck:*")}")
        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, link).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.onFailure { error("this needs a newer AnkiDroid") }
        return JSONObject()
    }

    /** `fields` has a text for each field of the note type, by its name. `tag` can be empty, and `sound` missing. */
    private fun add(ask: JSONObject): JSONObject {
        if (!installed()) error("AnkiDroid is not installed")
        if (!allowed()) error("AnkiDroid does not let Nuvigo in yet")
        val fields = ask.getJSONObject("fields")
        val note = ask.getString("note")
        val (model, names) = model(note) ?: if (note == OWN) create() else error("Anki has no note type \"$note\"")
        val texts = names.map { fields.optString(it) }.toMutableList()
        if (texts.first().isBlank()) error("the first field of \"$note\" would be empty")
        if (known(note, names.first(), texts.first())) return JSONObject().put("known", true)
        ask.optJSONObject("sound")?.let { sound ->
            val at = names.indexOf(sound.getString("field"))
            if (at > 0) texts[at] = recording(sound)
        }

        val deck = deck(ask.getString("deck"))
        val made = resolver.insert(uri("notes"), ContentValues().apply {
            put("mid", model)
            put("flds", texts.joinToString(BETWEEN))
            put("tags", ask.getString("tag"))
        }) ?: error("AnkiDroid did not take the card")
        // A new card is in the deck of its note type, and has to be moved.
        val cards = Uri.withAppendedPath(made, "cards")
        val numbers = ArrayList<String>()
        resolver.query(cards, null, null, null, null)?.use {
            val at = it.getColumnIndex("ord")
            while (at >= 0 && it.moveToNext()) numbers += it.getString(at)
        }
        for (number in numbers) {
            resolver.update(Uri.withAppendedPath(cards, number), ContentValues().apply { put("deck_id", deck) }, null, null)
        }
        return JSONObject().put("added", true).put("id", made.lastPathSegment)
    }

    /**
     * Hands AnkiDroid the recording of a word, and returns how a card plays it. A card without it is better than none.
     * The folder is one that Nuvio shares files from.
     */
    private fun recording(sound: JSONObject): String = runCatching {
        val kind = sound.getString("address").substringAfterLast('.').takeIf { it == "wav" } ?: "mp3"
        val file = File(context.cacheDir, "subtitles/nuvigo/word.$kind")
        file.parentFile?.mkdirs()
        file.writeBytes(Base64.decode(sound.getString("data"), Base64.DEFAULT))
        val address = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
        context.grantUriPermission(ANKI, address, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        val made = resolver.insert(uri("media"), ContentValues().apply {
            put("file_uri", address.toString())
            put("preferred_name", "nuvigo")
        })
        file.delete()
        made?.lastPathSegment?.let { "[sound:$it]" }
    }.getOrNull().orEmpty()

    private fun known(note: String, field: String, text: String): Boolean {
        val plain = text.replace(Regex("""([\\"*_:])"""), """\\$1""")
        var found = false
        resolver.query(uri("notes"), arrayOf("_id", "flds"), "\"note:$note\" \"$field:$plain\"", null, null)?.use {
            while (it.moveToNext()) found = found || it.getString(1).substringBefore(BETWEEN) == text
        }
        return found
    }

    private fun model(name: String): Pair<Long, List<String>>? {
        var found: Pair<Long, List<String>>? = null
        rows("models", "name", "_id", "field_names") {
            if (it.getString(0) == name) found = it.getLong(1) to it.getString(2).split(BETWEEN)
        }
        return found
    }

    private fun deck(name: String): Long {
        var found: Long? = null
        rows("decks", "deck_name", "deck_id") { if (it.getString(0) == name) found = it.getLong(1) }
        found?.let { return it }
        val made = resolver.insert(uri("decks"), ContentValues().apply { put("deck_name", name) })
        return made?.lastPathSegment?.toLongOrNull() ?: error("Anki has no deck \"$name\"")
    }

    /** A note type of our own, for those who have none yet. */
    private fun create(): Pair<Long, List<String>> {
        val names = listOf("Word", "Reading", "Meaning", "Sentence", "Pitch", "Frequency", "Audio")
        val made = resolver.insert(uri("models"), ContentValues().apply {
            put("name", OWN)
            put("field_names", names.joinToString(BETWEEN))
            put("num_cards", 1)
            put("css", ".card { font-size: 24px; text-align: center; } .word { font-size: 52px; } .small { opacity: 0.6; font-size: 18px; } ul { display: inline-block; text-align: left; }")
        }) ?: error("AnkiDroid did not take the note type")
        resolver.update(Uri.withAppendedPath(made, "templates/0"), ContentValues().apply {
            put("card_template_name", "Card 1")
            put("question_format", "<div class=word>{{Word}}</div><p>{{Sentence}}</p>")
            put("answer_format", "{{FrontSide}}<hr id=answer><p>{{Reading}} {{Pitch}} {{Audio}}</p>{{Meaning}}<p class=small>{{Frequency}}</p>")
        }, null, null)
        return (made.lastPathSegment?.toLongOrNull() ?: error("AnkiDroid did not take the note type")) to names
    }

    private fun rows(path: String, vararg columns: String, use: (android.database.Cursor) -> Unit) {
        resolver.query(uri(path), columns, null, null, null)?.use { while (it.moveToNext()) use(it) }
            ?: error("AnkiDroid does not answer. Open it once.")
    }

    /** This number in the first line of the answer. */
    private fun first(place: Uri, column: String, search: String? = null): Long =
        resolver.query(place, arrayOf(column), search, null, null)?.use { if (it.moveToFirst()) it.getLong(0) else null } ?: error("nothing is there")

    private fun uri(path: String) = Uri.parse("content://$HOME/$path")

    private companion object {
        const val ANKI = "com.ichi2.anki"
        const val HOME = "$ANKI.flashcards"
        const val PERMISSION = "com.ichi2.anki.permission.READ_WRITE_DATABASE"
        const val BETWEEN = "\u001f"
        const val OWN = "Nuvigo"
    }
}
