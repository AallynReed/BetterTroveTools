package net.aallyn.btt

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.net.toUri

fun Context.openUrl(url: String) {
    try {
        startActivity(Intent(Intent.ACTION_VIEW, url.toUri()))
    } catch (e: ActivityNotFoundException) {
        Notices.show(getString(R.string.no_browser, url), error = true)
    }
}

/** Android 13 and later show their own message for a copy. */
fun Context.copyText(text: String, notice: String) {
    getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(App.name, text))
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) Notices.show(notice)
}
