package net.aallyn.btt.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.SystemClock
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import net.aallyn.btt.App
import net.aallyn.btt.Core
import net.aallyn.btt.t

private const val MEMORY = 32 * 1024 * 1024
private const val DISK = 48L * 1024 * 1024
private const val EDGE = 640
private const val RETRY_MS = 60_000L
private const val TRIES = 5

/** Pictures from the web, kept in memory and in the cache folder. Main thread only. */
private object RemotePictures {
    private val ready = object : LruCache<String, ImageBitmap>(MEMORY) {
        override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
    }
    private val loading = HashMap<String, Deferred<ImageBitmap?>>()
    private val failed = HashMap<String, Long>()
    private val slots = Semaphore(4)

    fun now(url: String): ImageBitmap? = ready.get(url)

    suspend fun get(context: Context, url: String): ImageBitmap? {
        ready.get(url)?.let { return it }
        failed[url]?.let { if (SystemClock.elapsedRealtime() - it < RETRY_MS) return null }
        val folder = File(context.cacheDir, "pictures")
        return loading.getOrPut(url) {
            App.scope.async {
                try {
                    slots.withPermit { load(folder, url) }.also {
                        ready.put(url, it)
                        failed.remove(url)
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    android.util.Log.w("btt", "picture $url: ${e.message}")
                    failed[url] = SystemClock.elapsedRealtime()
                    null
                } finally {
                    loading.remove(url)
                }
            }
        }.await()
    }

    private suspend fun load(folder: File, url: String): ImageBitmap = withContext(Dispatchers.IO) {
        val name = MessageDigest.getInstance("SHA-256").digest(url.toByteArray()).joinToString("") { "%02x".format(it) }
        val file = File(folder, name)
        if (file.isFile) {
            decode(file.readBytes())?.let {
                file.setLastModified(System.currentTimeMillis())
                return@withContext it.asImageBitmap()
            }
            file.delete()
        }
        val bytes = Core.fetch(t("native.loading_image"), url)
        val image = decode(bytes) ?: throw IOException("not a picture this device can read")
        keep(folder, file, bytes)
        image.asImageBitmap()
    }

    private fun decode(bytes: ByteArray): Bitmap? {
        val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
        var sample = 1
        while (maxOf(options.outWidth, options.outHeight) / (sample * 2) >= EDGE) sample *= 2
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })
    }

    /** A full disk only means the picture is fetched again next time. */
    @Synchronized
    private fun keep(folder: File, file: File, bytes: ByteArray) {
        try {
            folder.mkdirs()
            val part = File(folder, "${file.name}.part")
            part.writeBytes(bytes)
            if (!part.renameTo(file)) throw IOException("could not rename $part")
            val all = folder.listFiles().orEmpty().sortedBy { it.lastModified() }
            var size = all.sumOf { it.length() }
            for (old in all) {
                if (size <= DISK) break
                size -= old.length()
                old.delete()
            }
        } catch (e: IOException) {
            android.util.Log.w("btt", "could not keep a picture: ${e.message}")
        }
    }
}

/** A picture from the web, filling `modifier`. `failed` is drawn when it cannot be loaded. */
@Composable
fun RemotePicture(url: String, modifier: Modifier, scale: ContentScale = ContentScale.Fit, failed: @Composable () -> Unit = {}) {
    val context = LocalContext.current
    var image by remember(url) { mutableStateOf(RemotePictures.now(url)) }
    var gone by remember(url) { mutableStateOf(url.isEmpty()) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(url, lifecycle) {
        if (url.isEmpty()) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            var tries = 0
            while (image == null) {
                if (tries > 0) delay(RETRY_MS)
                image = RemotePictures.get(context, url)
                gone = image == null
                if (++tries == TRIES) break
            }
        }
    }
    Box(modifier, Alignment.Center) {
        image?.let { Image(it, null, Modifier.matchParentSize(), contentScale = scale, filterQuality = FilterQuality.Medium) }
        if (gone) failed()
    }
}
