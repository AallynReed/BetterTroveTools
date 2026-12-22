package net.aallyn.btt.home

import android.text.format.DateFormat
import java.text.NumberFormat
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale
import kotlin.math.abs
import net.aallyn.btt.Strings
import net.aallyn.btt.t

/** Dates and numbers as the chosen language writes them. */
object Dates {
    const val DATE = "MMMd"
    const val DATE_TIME = "MMMdjjmm"
    const val DAY_NAME = "EEEMMMd"
    const val CLOCK = "jjmm"
    const val MONTH = "MMMMy"

    private val known = HashMap<Pair<String, String>, DateTimeFormatter>()

    val locale: Locale get() = Locale.forLanguageTag(Strings.language.replace('_', '-'))

    fun of(skeleton: String): DateTimeFormatter = known.getOrPut(Strings.language to skeleton) {
        val locale = locale
        DateTimeFormatter.ofPattern(DateFormat.getBestDateTimePattern(locale, skeleton), locale)
    }

    fun format(ts: Long, skeleton: String, zone: ZoneId): String = Instant.ofEpochSecond(ts).atZone(zone).format(of(skeleton))

    fun range(from: Long, to: Long, skeleton: String, zone: ZoneId) = "${format(from, skeleton, zone)} - ${format(to, skeleton, zone)}"

    fun full(ts: Long): String = if (ts == 0L) "" else
        Instant.ofEpochSecond(ts).atZone(ZoneId.systemDefault()).format(DateTimeFormatter.ofLocalizedDateTime(FormatStyle.MEDIUM, FormatStyle.SHORT).withLocale(locale))

    fun number(n: Number): String = NumberFormat.getInstance(locale).format(n)

    fun ago(ts: Long, now: Long): String {
        val seconds = abs(now - ts)
        fun part(token: String, n: Long) = t(token, "count" to n.toString())
        return when {
            seconds >= 8 * DAY -> format(ts, DATE, ZoneId.systemDefault())
            seconds >= DAY -> part("home.count_days_ago", seconds / DAY)
            seconds >= HOUR -> part("home.count_hours_ago", seconds / HOUR)
            seconds >= 60 -> part("home.count_minutes_ago", seconds / 60)
            else -> t("common.just_now")
        }
    }
}
