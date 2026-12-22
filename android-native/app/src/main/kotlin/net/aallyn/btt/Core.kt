package net.aallyn.btt

import android.content.Context
import androidx.annotation.Keep
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

class CoreException(command: String, val detail: String) : Exception("$command: $detail")

/** What went wrong, for a message that already says what was being done. */
val Exception.reason: String get() = (this as? CoreException)?.detail ?: message ?: toString()

object Core {
    private var ready = false

    private external fun init(resourceDir: String, dataDir: String)

    /** Runs one btt-core command. Throws RuntimeException with core's message when it fails. */
    external fun call(name: String, args: String): String

    /** Keeps the live feed open while the app is on screen. */
    external fun live(on: Boolean)

    private external fun download(label: String, url: String): ByteArray

    /** Core calls this from any of its threads. The bridge finds it by name. */
    @Keep
    @Suppress("unused")
    private fun push(name: String, args: String, keep: String) = App.receive(name, JSONArray(args), keep)

    @Synchronized
    fun start(context: Context) {
        if (ready) return
        System.loadLibrary("btt_android")
        val resources = unpackResources(context)
        init(resources.path, File(context.filesDir, "data").path)
        ready = true
    }

    /** A command that answers with a bare value instead of an envelope. */
    suspend fun raw(name: String, vararg args: Any?): String = withContext(Dispatchers.IO) { call(name, JSONArray(args.toList()).toString()) }

    /** A command's `data`. Throws when core reports a failure. */
    suspend fun request(name: String, vararg args: Any?): JSONObject = reply(name, *args).getJSONObject("data")

    /** A command that answers only whether it worked. */
    suspend fun done(name: String, vararg args: Any?) {
        reply(name, *args)
    }

    /** GETs `url`, listed in the request log under `label`. */
    suspend fun fetch(label: String, url: String): ByteArray = withContext(Dispatchers.IO) { download(label, url) }

    /** A command's whole envelope, for one whose `data` is not an object. Throws when core reports a failure. */
    suspend fun reply(name: String, vararg args: Any?): JSONObject = withContext(Dispatchers.IO) {
        val reply = JSONObject(call(name, JSONArray(args.toList()).toString()))
        if (!reply.getBoolean("success")) throw CoreException(name, reply.optString("error").ifEmpty { reply.optString("code") })
        reply
    }

    /** Core reads plain files, so the bundled ones are copied out once per install or update. Synced, or a power cut leaves them empty for good. */
    private fun unpackResources(context: Context): File {
        val installed = context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime
        val root = File(context.noBackupFilesDir, "core")
        val target = File(root, installed.toString())
        if (target.isDirectory) return target

        if (root.exists() && !root.deleteRecursively()) throw IOException("could not clear $root")
        val partial = File(root, "partial")
        copyAsset(context, "core", partial)
        if (!partial.renameTo(target)) throw IOException("could not move $partial to $target")
        return target
    }

    private fun copyAsset(context: Context, path: String, target: File) {
        val children = context.assets.list(path).orEmpty()
        if (children.isEmpty()) {
            context.assets.open(path).use { from ->
                target.outputStream().use {
                    from.copyTo(it)
                    it.fd.sync()
                }
            }
            return
        }
        if (!target.mkdirs()) throw IOException("could not create $target")
        children.forEach { copyAsset(context, "$path/$it", File(target, it)) }
    }
}
