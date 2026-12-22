package net.aallyn.btt.update

import android.os.SystemClock
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import net.aallyn.btt.App
import net.aallyn.btt.Core
import net.aallyn.btt.Notices
import net.aallyn.btt.Settings
import net.aallyn.btt.reason
import net.aallyn.btt.t
import org.json.JSONObject
import java.io.IOException
import java.net.URLEncoder

private const val BETA = "beta_builds"
private const val EVERY = 5 * 60_000L

class Update(val version: Version, val url: String)

/** Asks whether a newer APK is out. Android's browser downloads it and Android installs it. */
class Updates(private val scope: CoroutineScope) {
    var found by mutableStateOf<Update?>(null)
        private set
    var checking by mutableStateOf(false)
        private set

    private val turn = Mutex()
    private var checkedAt: Long? = null
    private var checkedBeta = false

    /** People already on a beta keep getting them. Someone who chose is left alone. */
    fun seed() {
        if (!Settings.has(BETA) && Version.of(App.version)?.beta == true) Settings.set(BETA, true)
    }

    /** Checks every five minutes, and at once when the beta choice changes. */
    suspend fun watch() = snapshotFlow { Settings.flag(BETA, false) }.collectLatest { beta ->
        while (true) {
            val last = checkedAt
            if (last != null && beta == checkedBeta) delay((last + EVERY - SystemClock.elapsedRealtime()).coerceAtLeast(0))
            try {
                check(beta)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.w("btt", "update check: ${e.reason}")
            }
        }
    }

    fun checkNow() {
        if (checking) return
        scope.launch {
            try {
                check(Settings.flag(BETA, false))
                if (found == null) Notices.show(t("app.you_re_on_the_latest_version"))
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.w("btt", "update check: ${e.reason}")
                Notices.show(t("app.failed_to_check_for_updates"), error = true)
            }
        }
    }

    private suspend fun check(beta: Boolean) = turn.withLock {
        checking = true
        try {
            val installed = Version.of(App.version) ?: throw IOException("${App.version} is not a version")
            val channels = if (beta) listOf("release", "beta") else listOf("release")
            val answers = coroutineScope { channels.map { async { runCatching { ask(installed, it) } } }.awaitAll() }
            val best = answers.mapNotNull { it.getOrNull() }.filter { it.version > installed }.maxByOrNull { it.version }
            if (best == null) answers.forEach { it.getOrThrow() }
            found = best
        } finally {
            checkedAt = SystemClock.elapsedRealtime()
            checkedBeta = beta
            checking = false
        }
    }

    private suspend fun ask(installed: Version, channel: String): Update? {
        val query = "installed=${URLEncoder.encode(installed.text, "UTF-8")}&platform=android&channel=$channel"
        val reply = JSONObject(Core.raw("kiwi_request", "GET", "btt/check?$query"))
        val status = reply.getInt("status")
        if (status !in 200..299) throw IOException("HTTP $status")
        return offered(JSONObject(reply.getString("body")))
    }
}

/** The API lists the assets that fit this platform, best first. */
internal fun offered(answer: JSONObject): Update? {
    if (!answer.getBoolean("update_available")) return null
    val latest = answer.getJSONObject("latest")
    val tag = latest.getJSONObject("release").getString("tag_name")
    val version = Version.of(tag) ?: throw IOException("$tag is not a version")
    val url = latest.getJSONArray("assets").getJSONObject(0).getString("url")
    if (!url.startsWith("https://")) throw IOException("the download is not on https")
    return Update(version, url)
}
