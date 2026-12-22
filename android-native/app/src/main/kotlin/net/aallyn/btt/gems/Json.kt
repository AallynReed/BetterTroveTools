package net.aallyn.btt.gems

import org.json.JSONArray
import org.json.JSONObject

/** Empty for a missing key and for null, which `optString` reads as "null". */
fun JSONObject.text(key: String): String = opt(key) as? String ?: ""

fun JSONArray?.objects(): List<JSONObject> = this?.let { a -> List(a.length()) { a.getJSONObject(it) } }.orEmpty()

fun JSONArray?.strings(): List<String> = this?.let { a -> List(a.length()) { a.get(it).toString() } }.orEmpty()
