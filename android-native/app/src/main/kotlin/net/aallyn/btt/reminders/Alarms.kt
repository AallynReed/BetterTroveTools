package net.aallyn.btt.reminders

import android.Manifest
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import android.util.AtomicFile
import android.util.Log
import java.io.File
import net.aallyn.btt.MainActivity
import net.aallyn.btt.R
import org.json.JSONArray
import org.json.JSONObject

/** The channel the web view version used, so what the user set for it in Android still counts. */
private const val CHANNEL = "default"

/** The alarms Android holds for this app, and a file of them for after a restart, which drops alarms. */
class Alarms(private val context: Context) {
    private val manager = context.getSystemService(AlarmManager::class.java)
    private val notifications = context.getSystemService(NotificationManager::class.java)

    /** Not backed up: another phone has no alarms to go with it. */
    private val file = AtomicFile(File(context.noBackupFilesDir, "reminders.json"))

    val exact: Boolean get() = Build.VERSION.SDK_INT < Build.VERSION_CODES.S || manager.canScheduleExactAlarms()
    val allowed: Boolean get() = notifications.areNotificationsEnabled()

    private fun saved(): JSONObject = if (file.baseFile.exists()) JSONObject(file.readFully().decodeToString()) else JSONObject()

    fun lastSynced(): Long? = saved().optLong("synced").takeIf { it > 0 }

    private fun armed(): List<Reminder> = saved().optJSONArray("armed").let { list ->
        if (list == null) emptyList()
        else (0 until list.length()).map(list::getJSONObject).map { Reminder(it.getInt("id"), it.getLong("at"), it.getString("title"), it.getString("body")) }
    }

    fun channel(name: String) = notifications.createNotificationChannel(NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_DEFAULT))

    /** Holds exactly `reminders` from now on. `synced` is null when nothing was planned. */
    fun replace(reminders: List<Reminder>, tint: Int, synced: Long?) {
        val kept = reminders.mapTo(HashSet()) { it.id }
        val before = saved()
        armed().filter { it.id !in kept }.forEach { manager.cancel(intent(it, tint)) }
        val list = JSONArray(reminders.map { JSONObject().put("id", it.id).put("at", it.at).put("title", it.title).put("body", it.body) })
        val out = file.startWrite()
        try {
            out.write(JSONObject().put("synced", synced ?: before.optLong("synced")).put("tint", tint).put("armed", list).toString().toByteArray())
            file.finishWrite(out)
        } catch (e: Exception) {
            file.failWrite(out)
            throw e
        }
        reminders.forEach { arm(it, tint) }
    }

    fun rearm() {
        val tint = saved().optInt("tint")
        val now = System.currentTimeMillis() / 1000
        armed().filter { it.at > now }.forEach { arm(it, tint) }
    }

    /** Without the permission for exact alarms Android may deliver late. */
    fun arm(reminder: Reminder, tint: Int) {
        val at = reminder.at * 1000
        if (exact) manager.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent(reminder, tint)) else manager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent(reminder, tint))
    }

    private fun intent(reminder: Reminder, tint: Int) = PendingIntent.getBroadcast(
        context,
        reminder.id,
        Intent(context, ReminderReceiver::class.java).putExtra("id", reminder.id).putExtra("title", reminder.title).putExtra("body", reminder.body).putExtra("tint", tint),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )

    fun show(alarm: Intent) {
        val open = PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val body = alarm.getStringExtra("body")
        notifications.notify(
            alarm.getIntExtra("id", 0),
            Notification.Builder(context, CHANNEL).setSmallIcon(R.drawable.ic_stat_btt).setColor(alarm.getIntExtra("tint", 0)).setContentTitle(alarm.getStringExtra("title")).setContentText(body)
                .setStyle(Notification.BigTextStyle().bigText(body)).setContentIntent(open).setAutoCancel(true).build(),
        )
    }

    companion object {
        const val PERMISSION = Manifest.permission.POST_NOTIFICATIONS
    }
}

class ReminderReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = Alarms(context).show(intent)
}

/** Android drops alarms on a restart, and may on an update. */
class RearmReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        try {
            Alarms(context).rearm()
        } catch (e: Exception) {
            Log.e("btt", "could not set the reminders again", e)
        }
    }
}
