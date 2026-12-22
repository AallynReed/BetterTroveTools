package net.aallyn.btt.proof

import android.content.Context
import java.io.File
import java.io.IOException

object Core {
    private var ready = false

    private external fun init(resourceDir: String, dataDir: String)

    /** Runs one btt-core command. Throws RuntimeException with core's message when it fails. */
    external fun call(name: String, args: String): String

    @Synchronized
    fun start(context: Context) {
        if (ready) return
        System.loadLibrary("btt_android")
        init(unpackResources(context).path, File(context.filesDir, "data").path)
        ready = true
    }

    /** Core reads plain files, so the bundled ones are copied out once per install or update. */
    private fun unpackResources(context: Context): File {
        val installed = context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime
        val root = File(context.filesDir, "core")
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
            context.assets.open(path).use { from -> target.outputStream().use { from.copyTo(it) } }
            return
        }
        if (!target.mkdirs()) throw IOException("could not create $target")
        children.forEach { copyAsset(context, "$path/$it", File(target, it)) }
    }
}
