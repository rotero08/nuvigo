// The lines of subtitles, without a device:
//
//     kotlinc android/tv/kotlin/StudyLines.kt tests/android/lines/Lines.kt -include-runtime -d lines.jar && java -jar lines.jar
package com.nuvio.tv.nuvigo

private var failed = 0
private fun same(what: String, seen: Any?, wanted: Any?) {
    if (seen != wanted) failed += 1
    println(if (seen == wanted) "ok    $what" else "WRONG $what: $seen")
}

fun main() {
    StudyLines.open("3")
    StudyLines.plain("3", 5000, "1\n00:00:00,000 --> 00:00:02,500\n<i>Hello</i>,\n{\\an8}you &amp; me\u0000")
    same("a plain line of a file", StudyLines.at("0:3", 5000), "Hello,\nyou & me")
    same("its duration", StudyLines.at("3", 7499) to StudyLines.at("3", 7500), "Hello,\nyou & me" to "")
    StudyLines.plain("4", 1000, "WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nVTT")
    same("a WebVTT line of a file", StudyLines.at("4", 1500), "VTT")
    StudyLines.add("5", 1000, 1000, "12,0,Default,,0,0,0,,{\\b1}one, two\\Nthree".toByteArray())
    same("a styled line", StudyLines.at("5", 1500), "one, two\nthree")
    StudyLines.add("5", 3000, 1000, "13,0,Default,,0,0,0,,{\\p1}m 0 0 l 1 1".toByteArray())
    same("a drawing is no text", StudyLines.at("5", 3500), "")
    StudyLines.dialogue("6", 61000, "Dialogue: 0:00:00:00,0:00:02:50,12,0,Default,,0,0,0,,{\\i1}A, b\\NC\u0000")
    same("a styled line on a phone", StudyLines.at("1:6", 63499) to StudyLines.at("6", 63500), "A, b\nC" to "")
    StudyLines.text("7", 1000, 500, " One \n two ")
    same("a plain line on a phone", StudyLines.at("7", 1200), "One\ntwo")
    StudyLines.open("3")
    same("another video forgets the lines", StudyLines.has("3") to StudyLines.at("3", 5000), true to "")
    same("a track that nobody reads", StudyLines.has("9"), false)

    same("lines of an SRT file", StudyLines.put("a", "\uFEFF1\r\n00:00:01,000 --> 00:00:02,000\r\nFirst\r\nline\r\n\r\n2\r\n01:00:03,5 --> 01:00:04,000 X1:0\r\nSecond\r\n"), 2)
    same("both of its lines", StudyLines.at("a", 1500) to StudyLines.at("a", 3603600), "First\nline" to "Second")
    same("lines of a WebVTT file", StudyLines.put("b", "WEBVTT\n\nNOTE x\n\nname\n00:01.000 --> 00:02.000 line:0\n<c.red>Red</c> <00:01.500>end\n\n00:03.000 --> 00:04.000\nTwo"), 2)
    same("without its marks", StudyLines.at("b", 1000) to StudyLines.at("b", 3000), "Red end" to "Two")
    same("lines of an ASS file", StudyLines.put("c", "[Script Info]\n[Events]\nFormat: Layer, Start\nDialogue: 0,0:00:01.50,0:00:02.00,Default,,0,0,0,,{\\i1}A, b\\NC\nComment: 0,0:00:01.50,0:00:02.00,Default,,0,0,0,,no"), 1)
    same("with its text", StudyLines.at("c", 1500), "A, b\nC")
    same("a page instead of a file", StudyLines.put("d", "<html>404</html>"), 0)
    println(if (failed > 0) "$failed are wrong." else "Everything passed.")
    kotlin.system.exitProcess(if (failed > 0) 1 else 0)
}
