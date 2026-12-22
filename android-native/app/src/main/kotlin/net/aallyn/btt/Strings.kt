package net.aallyn.btt

import android.content.res.AssetManager
import android.os.LocaleList
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.math.abs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * The desktop shell's rules (native/src/i18n.rs) over the same locale files. A token is an id or
 * English text, and core hands back tokens for this side to resolve.
 */
object Strings {
    private class Table(val code: String, file: JSONObject, val native: JSONObject) {
        val strings: JSONObject = file.getJSONObject("strings")
        val content: JSONObject = file.getJSONObject("content")
        val label = label(code, file)
    }

    private val codePattern = Regex("[a-z]{2,3}_[A-Z]{2,4}")
    private lateinit var english: JSONObject
    private lateinit var byNorm: JSONObject
    private lateinit var native: JSONObject
    private var table by mutableStateOf<Table?>(null)

    private var shipped: List<Pair<String, String>>? = null

    val language: String get() = table?.code ?: "en_US"

    /** The language in use as `(code, "name (percent)")`. */
    val current: Pair<String, String> get() = language to table?.label.orEmpty()

    private fun read(assets: AssetManager, path: String) = JSONObject(assets.open(path).use { it.readBytes().decodeToString() })

    private fun localeFile(code: String) = "locale/$code.json"

    private fun nativeStrings(assets: AssetManager, code: String) = read(assets, "locale-native/$code.json").getJSONObject("strings")

    /** Reads what every language shares. Needs nothing from core, so it can run while core starts. */
    suspend fun prepare(assets: AssetManager) = withContext(Dispatchers.IO) {
        val ids = read(assets, localeFile("_ui_ids"))
        english = ids.getJSONObject("en")
        byNorm = ids.getJSONObject("byNorm")
        native = nativeStrings(assets, "en_US")
    }

    /** Switches the language. A code this app does not ship shows English. */
    suspend fun load(assets: AssetManager, code: String) {
        val loaded = withContext(Dispatchers.IO) {
            val known = if (code in codes(assets)) code else "en_US"
            Table(known, read(assets, localeFile(known)), nativeStrings(assets, known))
        }
        table = loaded
        applyLocale()
    }

    /** Hyphenation and the Chinese, Japanese and Korean glyph shapes follow the default locale. */
    fun applyLocale() {
        if (table != null) LocaleList.setDefault(LocaleList.forLanguageTags(language.replace('_', '-')))
    }

    /** The shipped languages as `(code, "name (percent)")`, English first. */
    suspend fun available(assets: AssetManager): List<Pair<String, String>> = shipped ?: withContext(Dispatchers.IO) {
        codes(assets).map { it to label(it, read(assets, localeFile(it))) }.sortedWith(compareBy({ it.first != "en_US" }, { it.second }))
    }.also { shipped = it }

    private fun codes(assets: AssetManager) = assets.list("locale").orEmpty().map { it.removeSuffix(".json") }.filter(codePattern::matches)

    private fun label(code: String, locale: JSONObject) =
        "${locale.getJSONObject("meta").getString("name")} (${if (code == "en_US") 100 else completion(locale)}%)"

    /** Percent of strings that carry a translation, as core's `completion`. */
    private fun completion(locale: JSONObject): Int {
        val all = listOf("strings", "content").flatMap { key -> locale.getJSONObject(key).let { o -> o.keys().asSequence().map(o::get).toList() } }
        return if (all.isEmpty()) 0 else all.count { it != JSONObject.NULL && it != "" } * 100 / all.size
    }

    private fun present(v: Any?) = when (v) {
        is String -> v.isNotEmpty()
        is JSONObject -> v.length() > 0
        else -> false
    }

    private fun resolve(token: String): Any {
        val table = table ?: return token
        (table.native.opt(token) ?: native.opt(token))?.let { return it }
        val id = if (english.has(token)) token else byNorm.opt(decodeEntities(token).trim()) as? String
        if (id != null) {
            table.strings.opt(id)?.takeIf(::present)?.let { return it }
            val source = english.opt(id) as? String ?: return id
            return table.content.opt(source)?.takeIf(::present) ?: source
        }
        return table.content.opt(token)?.takeIf(::present) ?: token
    }

    private fun flatten(v: Any): String = when (v) {
        is JSONObject -> (v.opt("other") ?: v.opt("one") ?: v.keys().asSequence().firstOrNull()?.let(v::opt)) as? String ?: ""
        else -> v.toString()
    }

    fun text(token: String): String = clean(flatten(resolve(token)))

    fun plural(token: String, count: Long): String {
        val value = resolve(token)
        val chosen = (value as? JSONObject)?.opt(pluralCategory(language, count)) as? String ?: flatten(value)
        return clean(chosen)
    }

    internal fun pluralCategory(code: String, count: Long): String {
        val n = abs(count)
        return when (code.substringBefore('_')) {
            "ja", "ko", "zh" -> "other"
            "fr", "pt" -> if (n <= 1) "one" else "other"
            "ru" -> when {
                n % 10 == 1L && n % 100 != 11L -> "one"
                n % 10 in 2..4 && n % 100 !in 12..14 -> "few"
                else -> "many"
            }
            else -> if (n == 1L) "one" else "other"
        }
    }

    private val tag = Regex("<([^>]*)>")
    private val entity = Regex("&(#[xX][0-9a-fA-F]+|#[0-9]+|[a-z]+);")
    private val named = mapOf("amp" to "&", "lt" to "<", "gt" to ">", "quot" to "\"", "apos" to "'", "nbsp" to "\u00a0")

    /** Keeps the text of a string that carries markup, with `<br>` as a line break. */
    private fun clean(s: String): String {
        if ('<' !in s && '&' !in s) return s
        return decodeEntities(tag.replace(s) { if (it.groupValues[1].trim().startsWith("br", ignoreCase = true)) "\n" else "" })
    }

    private fun decodeEntities(s: String): String {
        if ('&' !in s) return s
        return entity.replace(s) { match ->
            val name = match.groupValues[1]
            val code = when {
                name.startsWith("#x", ignoreCase = true) -> name.drop(2).toIntOrNull(16)
                name.startsWith("#") -> name.drop(1).toIntOrNull()
                else -> return@replace named[name] ?: match.value
            }
            if (code != null && Character.isValidCodePoint(code)) String(Character.toChars(code)) else match.value
        }
    }
}

private fun fill(s: String, params: Array<out Pair<String, String>>) = params.fold(s) { text, (key, value) -> text.replace("{$key}", value) }

/** `token` in the user's language, with `{name}` placeholders filled. */
fun t(token: String, vararg params: Pair<String, String>): String = fill(Strings.text(token), params)

/** The plural form for `count`, with `{count}` and `params` filled. */
fun tn(token: String, count: Long, vararg params: Pair<String, String>): String =
    fill(Strings.plural(token, count), arrayOf("count" to count.toString(), *params))
