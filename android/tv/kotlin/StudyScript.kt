package com.nuvio.tv.nuvigo

import com.dokar.quickjs.binding.asyncFunction
import com.dokar.quickjs.binding.function
import com.dokar.quickjs.quickJs
import kotlinx.coroutines.Dispatchers

/**
 * Asks advice.js something, in Nuvio's engine for plugins. Each question has an engine of its own, which is gone after
 * that. Phones have this file, too (mobile/build.py).
 */
internal suspend fun studyScript(code: String, question: String, ask: suspend (String) -> String): String {
    var said = "{}"
    quickJs(Dispatchers.Default) {
        memoryLimit = 128L * 1024 * 1024
        // What gives nothing says null, as the engine has no word for Unit.
        function("question") { question }
        asyncFunction("ask") { all -> ask(all[0].toString()) }
        function("kept") { name -> adviceKept(name[0].toString()) }
        function("keep") { (name, text) ->
            adviceKeep(name.toString(), text.toString())
            StudyAdvice.kept(name.toString())
            null
        }
        function("said") { answer ->
            said = answer[0].toString()
            null
        }
        evaluate<Any?>(code)
        evaluate<Any?>(ASK)
    }
    return said
}

private const val ASK = """
(async () => {
  const host = { ask: async (all) => JSON.parse(await ask(JSON.stringify(all))), kept, keep };
  said(JSON.stringify(await NuvigoAdvice(host).answer(JSON.parse(question()))));
})()
"""
