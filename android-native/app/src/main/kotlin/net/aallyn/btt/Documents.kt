package net.aallyn.btt

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Writes to a file the user picked and gives back its name. */
suspend fun Context.writeDocument(uri: Uri, text: String): String = withContext(Dispatchers.IO) {
    val out = contentResolver.openOutputStream(uri, "wt") ?: throw IOException("could not open $uri")
    out.use { it.write(text.toByteArray()) }
    contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null } ?: uri.toString()
}

suspend fun Context.readDocument(uri: Uri): String = withContext(Dispatchers.IO) {
    val from = contentResolver.openInputStream(uri) ?: throw IOException("could not open $uri")
    from.use { it.readBytes().decodeToString() }
}
