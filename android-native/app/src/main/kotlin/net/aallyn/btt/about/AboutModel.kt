package net.aallyn.btt.about

import android.graphics.BitmapFactory
import android.os.Build
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.aallyn.btt.App
import net.aallyn.btt.Core
import net.aallyn.btt.CoreException
import net.aallyn.btt.Strings
import net.aallyn.btt.t
import org.json.JSONArray
import org.json.JSONObject

private const val CONTRIBUTORS = "https://api.github.com/repos/AallynReed/BetterTroveTools/contributors"

data class Contributor(val login: String, val avatar: String, val url: String, val contributions: Int)

/** `prefix` is a conventional-commit prefix such as `feat(ui):` and its type. */
data class Commit(val hash: String, val url: String, val prefix: Pair<String, String>?, val rest: String)

data class Release(val version: String, val commits: List<Commit>)

/** What a download came to. `Failed` is asked for again the next time it is needed. */
sealed interface Loaded<out T> {
    data object Waiting : Loaded<Nothing>
    data object Failed : Loaded<Nothing>
    data class Got<T>(val value: T) : Loaded<T>
}

class RateLimited : Exception("the changelog is rate limited")

class AboutModel(private val scope: CoroutineScope) {
    var contributors by mutableStateOf<Loaded<List<Contributor>>?>(null)
        private set
    var supporters by mutableStateOf<Loaded<List<String>>?>(null)
        private set
    var changelog by mutableStateOf<Loaded<List<Release>>?>(null)
        private set
    var rateLimited by mutableStateOf(false)
        private set
    var license by mutableStateOf<Loaded<String>?>(null)
        private set
    val faces = mutableStateMapOf<String, ImageBitmap>()

    val system = "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}) | ${device()}"

    fun open() {
        load(contributors, { contributors = it }) {
            parseContributors(JSONArray(Core.fetch(t("about.fetching_contributors"), CONTRIBUTORS).decodeToString())).also(::loadFaces)
        }
        load(supporters, { supporters = it }) { parseSupporters(kiwi("misc/supporters", "about.fetching_supporters")) }
    }

    fun openChangelog() {
        rateLimited = false
        load(changelog, { changelog = it }) {
            val reply = kiwi("btt/changelog", "about.fetching_changelog_commits")
            if (reply.optBoolean("rate_limited")) {
                rateLimited = true
                throw RateLimited()
            }
            withContext(Dispatchers.Default) { parseChangelog(reply) }
        }
    }

    fun openLicense() = load(license, { license = it }) { Core.request("get_app_license").getString("text") }

    fun debugInfo(): String = listOf(
        "App Name: ${App.name}",
        "App Version: ${App.version}",
        "Language: ${Strings.language}",
        "OS: Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}, ${Build.SUPPORTED_ABIS.first()})",
        "Device: ${device()}",
    ).joinToString("\n")

    private fun device() = if (Build.MODEL.startsWith(Build.MANUFACTURER, ignoreCase = true)) Build.MODEL else "${Build.MANUFACTURER} ${Build.MODEL}"

    private fun <T> load(now: Loaded<T>?, set: (Loaded<T>) -> Unit, get: suspend () -> T) {
        if (now is Loaded.Waiting || now is Loaded.Got) return
        set(Loaded.Waiting)
        scope.launch {
            set(
                try {
                    Loaded.Got(get())
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    android.util.Log.w("btt", "about: ${e.message}")
                    Loaded.Failed
                },
            )
        }
    }

    private suspend fun kiwi(path: String, label: String): JSONObject {
        val reply = JSONObject(Core.raw("kiwi_request", "GET", path, null, t(label)))
        val status = reply.getInt("status")
        if (status !in 200..299) throw CoreException("$path: HTTP $status")
        return JSONObject(reply.getString("body"))
    }

    private fun loadFaces(people: List<Contributor>) = people.filter { it.avatar.isNotEmpty() && it.login !in faces }.forEach { person ->
        scope.launch {
            try {
                val bytes = Core.fetch(t("native.loading_image"), person.avatar)
                val image = withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(bytes, 0, bytes.size) }
                if (image != null) faces[person.login] = image.asImageBitmap()
            } catch (e: RuntimeException) {
                if (e is CancellationException) throw e
                android.util.Log.w("btt", "avatar: ${e.message}")
            }
        }
    }
}

internal fun <T> JSONArray.mapObjects(f: (JSONObject) -> T): List<T> = (0 until length()).map { f(getJSONObject(it)) }

/** `optString` turns a JSON null into the text "null". */
internal fun JSONObject.text(key: String): String = opt(key) as? String ?: ""

internal fun parseContributors(all: JSONArray) =
    all.mapObjects { Contributor(it.text("login"), it.text("avatar_url"), it.text("html_url"), it.optInt("contributions")) }.filter { it.login.isNotEmpty() }

internal fun parseSupporters(reply: JSONObject): List<String> =
    reply.getJSONArray("supporters").let { all -> (0 until all.length()).mapNotNull { (all.get(it) as? String)?.trim()?.ifEmpty { null } } }

private val prefixPattern = Regex("^([A-Za-z]+)(\\([^)]+\\))?:")

internal fun parseChangelog(reply: JSONObject): List<Release> = reply.getJSONArray("groups").mapObjects { group ->
    Release(
        group.text("version"),
        group.getJSONArray("commits").mapObjects { c ->
            val first = c.text("message").lineSequence().first()
            val prefix = prefixPattern.find(first)
            Commit(
                c.text("short_sha").ifEmpty { c.text("sha").take(7) },
                c.text("url"),
                prefix?.let { it.value to c.text("type").ifEmpty { it.groupValues[1] }.lowercase() },
                first.removePrefix(prefix?.value.orEmpty()).trim(),
            )
        },
    )
}.filter { it.commits.isNotEmpty() }
