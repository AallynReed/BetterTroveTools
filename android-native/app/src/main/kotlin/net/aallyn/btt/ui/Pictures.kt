package net.aallyn.btt.ui

import android.content.res.AssetManager
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Dp
import java.io.FileNotFoundException
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private val pictures = ConcurrentHashMap<String, ImageBitmap>()

private fun read(assets: AssetManager, path: String): ImageBitmap = pictures.getOrPut(path) {
    val image = try {
        assets.open("images/$path").use(BitmapFactory::decodeStream)
    } catch (e: FileNotFoundException) {
        android.util.Log.w("btt", "no picture $path")
        assets.open("images/no_preview.png").use(BitmapFactory::decodeStream)
    }
    image.asImageBitmap()
}

/** A picture from the app's own files. One that is missing shows the web app's stand-in. */
@Composable
fun Picture(path: String, size: Dp, modifier: Modifier = Modifier, faded: Boolean = false, description: String? = null) {
    val assets = LocalContext.current.assets
    val image by produceState(pictures[path], path) { value = pictures[path] ?: withContext(Dispatchers.IO) { read(assets, path) } }
    val box = modifier.size(size).alpha(if (faded) 0.35f else 1f)
    val ready = image
    if (ready == null) androidx.compose.foundation.layout.Spacer(box) else Image(ready, description, box, contentScale = ContentScale.Fit, filterQuality = FilterQuality.Medium)
}
