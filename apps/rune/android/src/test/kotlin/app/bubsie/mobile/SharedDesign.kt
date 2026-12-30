package app.bubsie.mobile

import org.json.JSONArray
import org.json.JSONObject
import java.io.File

internal val sharedDesign by lazy {
    val names = listOf("feed", "sleep", "diaper").flatMap { listOf("$it-100", "$it-500") } +
        listOf("surface", "surface-raised", "primary-500") + listOf(200, 300, 400, 600, 700, 800).map { "neutral-$it" }
    val colors = JSONObject().apply { names.forEach { put(it, -0x1000000) } }
    val icons = JSONObject().apply { listOf("feed", "sleep", "diaper", "lock", "check", "close", "undo").forEach { put(it, "M1 1L23 23") } }
    val blobs = JSONArray(File("../assets/blob-shapes.json").readText())
    val shapes = List(blobs.length()) { i ->
        val r = Regex("\\d+").findAll(blobs.getString(i)).map { it.value.toDouble() }.toList()
        val extent = maxOf(100.0, maxOf(r[0] + r[1], r[2] + r[3]), maxOf(r[4] + r[7], r[5] + r[6]))
        JSONArray(r.map { it / extent })
    }
    JSONObject().put("light", colors).put("dark", colors).put("icons", icons).put("shapes", JSONArray(shapes)).toString()
}
