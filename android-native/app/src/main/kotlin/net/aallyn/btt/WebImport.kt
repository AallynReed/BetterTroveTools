package net.aallyn.btt

import android.annotation.SuppressLint
import android.content.Context
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebView
import android.webkit.WebViewClient
import java.io.File
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

class ImportException(message: String, cause: Throwable? = null) : Exception(message, cause)

/**
 * Carries over what the web view version of the app saved. It kept everything in the local
 * storage of https://localhost, which this app can open because it has the same id and data folder.
 * That storage is only ever read, and a copy of it stays in `old-web-storage.json`.
 */
object WebImport {
    private const val SETTINGS = "btt.web.settings.v1"
    private const val GEMS = "btt.web.gem_storage.v1"
    private const val STAR_CHARTS = "btt.web.star_chart_templates.v1"

    /** Written last, so an import cut short runs again from the start. */
    private fun marker(context: Context) = File(context.filesDir, "web-import")

    suspend fun run(context: Context) {
        if (withContext(Dispatchers.IO) { marker(context).exists() }) return
        if (withContext(Dispatchers.IO) { !File(context.dataDir, "app_webview").exists() }) return finish(context, "nothing to import")
        try {
            val saved = withTimeout(20_000) { readStorage(context) }
            withContext(Dispatchers.IO) { File(context.filesDir, "old-web-storage.json").writeText(saved.toString()) }
            store(context, saved)
            finish(context, "imported")
        } catch (e: Exception) {
            throw ImportException(e.message ?: e.toString(), e)
        }
    }

    suspend fun skip(context: Context) = finish(context, "skipped")

    private suspend fun finish(context: Context, how: String) = withContext(Dispatchers.IO) { marker(context).writeText(how) }

    @SuppressLint("SetJavaScriptEnabled")
    private suspend fun readStorage(context: Context): JSONObject = withContext(Dispatchers.Main) {
        val web = WebView(context)
        try {
            web.settings.javaScriptEnabled = true
            web.settings.domStorageEnabled = true
            web.settings.blockNetworkLoads = true
            val reply = suspendCancellableCoroutine { waiting ->
                web.webViewClient = object : WebViewClient() {
                    override fun onPageFinished(view: WebView, url: String) =
                        view.evaluateJavascript("(() => { try { return JSON.stringify({ ok: { ...localStorage } }) } catch (e) { return JSON.stringify({ error: String(e) }) } })()") {
                            if (waiting.isActive) waiting.resume(it)
                        }

                    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                        if (waiting.isActive) waiting.resumeWithException(ImportException(context.getString(R.string.import_stopped)))
                        return true
                    }
                }
                web.loadDataWithBaseURL("https://localhost/", "<!doctype html><title></title>", "text/html", "utf-8", null)
            }
            val text = JSONTokener(reply).nextValue() as? String ?: throw ImportException(context.getString(R.string.import_no_answer))
            val answer = JSONObject(text)
            answer.optJSONObject("ok") ?: throw ImportException(answer.optString("error"))
        } finally {
            web.destroy()
        }
    }

    private suspend fun store(context: Context, saved: JSONObject) {
        fun check(what: String, old: Any?, new: Any?) {
            if (!same(old, new)) throw ImportException(context.getString(R.string.import_incomplete, what))
        }

        // The old app wrote its settings on its first start, so without them the storage was not read.
        if (!saved.has(SETTINGS)) throw ImportException(context.getString(R.string.import_no_settings))
        val settings = JSONObject(saved.getString(SETTINGS))
        Core.request("save_settings", settings)
        val gems = saved.optString(GEMS).takeIf { it.isNotEmpty() }?.let(::JSONObject)
        if (gems != null) Core.done("save_gem_storage", gems)
        val charts = saved.optString(STAR_CHARTS).takeIf { it.isNotEmpty() }?.let(::JSONObject) ?: JSONObject()
        for (name in charts.keys()) Core.done("save_star_chart_template", name, charts.get(name))

        val stored = Core.request("get_settings", false)
        for (key in settings.keys()) {
            if (key == "custom_directories" || key == "app_font" || key == "ui_scale") continue
            check(key, settings.get(key), stored.opt(key))
        }
        if (gems != null) check("gems", gems, Core.request("load_gem_storage"))
        check("star charts", charts, Core.request("get_star_chart_templates"))
    }

    private fun same(a: Any?, b: Any?): Boolean = when {
        a is JSONObject && b is JSONObject -> a.length() == b.length() && a.keys().asSequence().all { same(a.get(it), b.opt(it)) }
        a is JSONArray && b is JSONArray -> a.length() == b.length() && (0 until a.length()).all { same(a.get(it), b.get(it)) }
        a is Number && b is Number -> a.toDouble() == b.toDouble()
        else -> a == b
    }
}
